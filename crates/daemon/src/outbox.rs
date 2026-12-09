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
use archagent_store::{Store, StoreError};

use crate::lock;
use crate::protocol::{Event, Message};

/// Events held for one subscriber.
pub(crate) const OUTBOX: usize = 32;
/// A reader that takes no bytes for this long is dropped.
const STALLED: Duration = Duration::from_secs(10);

/// What one subscriber receives: events of one worktree or all, cut to a budget.
pub(crate) struct Filter {
    pub root: Option<PathBuf>,
    pub budget: Option<usize>,
}

impl Filter {
    fn cut(&self, event: &Event, default_budget: usize) -> Option<Event> {
        if self.root.as_ref().is_some_and(|r| *r != event.worktree) {
            return None;
        }
        let budget = self.budget.unwrap_or(default_budget);
        let take = if budget == 0 { event.appeared.len() } else { budget.min(event.appeared.len()) };
        let mut e = event.clone();
        e.more += e.appeared.len() - take;
        e.appeared.truncate(take);
        Some(e)
    }
}

struct Subscriber {
    id: u64,
    filter: Filter,
    outbox: Arc<Mailbox<Event>>,
}

#[derive(Default)]
pub(crate) struct Subscribers {
    list: Mutex<Vec<Subscriber>>,
    next: AtomicU64,
}

impl Subscribers {
    /// Replays the logged events after `since`, then adds the subscriber, under the lock `publish` takes:
    /// no event is sent twice or lost between the two.
    pub fn add(&self, stream: UnixStream, filter: Filter, since: Option<u64>, store: &Store) -> u64 {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let outbox = Arc::new(Mailbox::new(OUTBOX, Full::DropOldest));
        let mut list = lock(&self.list);
        if let Some(since) = since {
            replay(&outbox, &filter, since, store);
        }
        let o = outbox.clone();
        let _ = thread::Builder::new().name(format!("archagent-outbox-{id}")).spawn(move || write_all(stream, &o));
        list.push(Subscriber { id, filter, outbox });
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

    /// Logs the event, cut to the config budget, then queues it for every matching subscriber, cut to its budget.
    /// Never blocks on a reader.
    pub fn publish(&self, store: &Store, mut event: Event, default_budget: usize) {
        let mut list = lock(&self.list);
        let logged = Filter { root: None, budget: None }.cut(&event, default_budget);
        match serde_json::to_vec(&logged).map_err(StoreError::from).and_then(|json| store.append_event(&json)) {
            Ok(seq) => event.seq = seq,
            Err(e) => eprintln!("archagent: event not logged: {e}"),
        }
        list.retain(|s| !s.outbox.is_closed());
        for s in list.iter() {
            if let Some(e) = s.filter.cut(&event, default_budget) {
                let _ = s.outbox.send(e);
            }
        }
    }

    pub fn close_all(&self) {
        lock(&self.list).iter().for_each(|s| s.outbox.close());
    }
}

/// Queues the logged events after `since`. Events trimmed from the log count as missed on the first one sent.
fn replay(outbox: &Mailbox<Event>, filter: &Filter, since: u64, store: &Store) {
    let logged = store.events_after(since).unwrap_or_else(|e| {
        eprintln!("archagent: no replay: {e}");
        Vec::new()
    });
    let mut gap = logged.first().map_or(0, |(seq, _)| seq.saturating_sub(since + 1));
    for (seq, json) in logged {
        let Ok(event) = serde_json::from_slice::<Event>(&json) else { continue };
        if let Some(mut e) = filter.cut(&Event { seq, ..event }, 0) {
            e.missed = std::mem::take(&mut gap);
            let _ = outbox.send(e);
        }
    }
}

fn write_all(mut stream: UnixStream, outbox: &Mailbox<Event>) {
    let _ = stream.set_write_timeout(Some(STALLED));
    while let Some(mut e) = outbox.recv() {
        e.missed += outbox.take_dropped();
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
