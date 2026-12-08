//! One outbox per subscriber: a bounded mailbox and its own writer thread, so a slow reader
//! delays only itself. When the outbox is full the oldest event goes; the next one counts it.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use archagent_broker::{Full, Mailbox};

use crate::protocol::{Event, Message};
use crate::state::lock;

/// Events held for one subscriber.
pub(crate) const OUTBOX: usize = 32;
/// A reader that takes no bytes for this long is dropped.
const STALLED: Duration = Duration::from_secs(10);

struct Subscriber {
    id: u64,
    root: Option<PathBuf>,
    budget: Option<usize>,
    outbox: Arc<Mailbox<Event>>,
}

#[derive(Default)]
pub(crate) struct Subscribers {
    list: Mutex<Vec<Subscriber>>,
    next: AtomicU64,
}

impl Subscribers {
    pub fn add(&self, stream: UnixStream, root: Option<PathBuf>, budget: Option<usize>) -> u64 {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let outbox = Arc::new(Mailbox::new(OUTBOX, Full::DropOldest));
        let o = outbox.clone();
        let _ = thread::Builder::new().name(format!("archagent-outbox-{id}")).spawn(move || write_all(stream, &o));
        lock(&self.list).push(Subscriber { id, root, budget, outbox });
        id
    }

    pub fn remove(&self, id: u64) {
        lock(&self.list).retain(|s| {
            if s.id == id {
                s.outbox.close();
            }
            s.id != id
        });
    }

    pub fn count(&self) -> usize {
        lock(&self.list).iter().filter(|s| !s.outbox.is_closed()).count()
    }

    /// Queues the event for every matching subscriber, cut to its budget. Never blocks on a reader.
    pub fn broadcast(&self, event: &Event, default_budget: usize) {
        let mut list = lock(&self.list);
        list.retain(|s| !s.outbox.is_closed());
        for s in list.iter().filter(|s| s.root.as_ref().is_none_or(|r| *r == event.worktree)) {
            let budget = s.budget.unwrap_or(default_budget);
            let take = if budget == 0 { event.appeared.len() } else { budget.min(event.appeared.len()) };
            let mut e = event.clone();
            e.more = e.appeared.len() - take;
            e.appeared.truncate(take);
            let _ = s.outbox.send(e);
        }
    }

    pub fn close_all(&self) {
        lock(&self.list).iter().for_each(|s| s.outbox.close());
    }
}

fn write_all(mut stream: UnixStream, outbox: &Mailbox<Event>) {
    let _ = stream.set_write_timeout(Some(STALLED));
    while let Some(mut e) = outbox.recv() {
        e.missed = outbox.take_dropped();
        let Ok(params) = serde_json::to_value(&e) else { continue };
        let msg = Message { jsonrpc: "2.0".into(), id: None, method: "event".into(), params };
        let Ok(mut line) = serde_json::to_string(&msg) else { continue };
        line.push('\n');
        if stream.write_all(line.as_bytes()).is_err() {
            break;
        }
    }
    outbox.close();
}
