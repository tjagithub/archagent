use std::fs::OpenOptions;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use archagent_snapshot::{Repo, SnapshotError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::protocol::{Message, Notice, Overview, Response, Status, WatchParams};
use crate::{build_id, socket_path};

const START_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("no daemon is running for {0}")]
    NotRunning(PathBuf),
    #[error("memory is low ({0}% free); not starting the daemon")]
    LowMemory(u8),
    #[error("the daemon did not start or stop (waited up to {0:?}); see {1}")]
    StartTimeout(Duration, PathBuf),
    #[error(transparent)]
    Repo(#[from] SnapshotError),
    #[error("daemon connection: {0}")]
    Io(io::Error),
    #[error("daemon protocol: {0}")]
    Protocol(String),
    /// The daemon answered with an error. Running in-process gives the same error.
    #[error("{message}")]
    Rpc { code: i64, message: String },
}

// Not `#[from]`: the message has the cause, and a source would print it twice.
impl From<io::Error> for ClientError {
    fn from(e: io::Error) -> Self {
        ClientError::Io(e)
    }
}

impl From<serde_json::Error> for ClientError {
    fn from(e: serde_json::Error) -> Self {
        ClientError::Protocol(e.to_string())
    }
}

pub struct Client {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    next_id: u64,
}

/// The socket of the repository that contains `dir`.
pub fn locate(dir: &Path) -> Result<(PathBuf, PathBuf), ClientError> {
    let repo = Repo::discover(dir, "main")?;
    let common = std::fs::canonicalize(repo.common_dir()?).map_err(SnapshotError::from)?;
    Ok((socket_path(&common), common))
}

impl Client {
    pub fn connect(socket: &Path) -> Result<Self, ClientError> {
        let writer = UnixStream::connect(socket).map_err(|_| ClientError::NotRunning(socket.into()))?;
        Ok(Self { reader: BufReader::new(writer.try_clone()?), writer, next_id: 1 })
    }

    /// Connects to the daemon of `dir`, if one runs.
    pub fn for_dir(dir: &Path) -> Result<Self, ClientError> {
        Self::connect(&locate(dir)?.0)
    }

    /// Connects to the daemon of `dir`. Starts `exe daemon run` first when none runs or it is another build.
    pub fn ensure(dir: &Path, exe: &Path) -> Result<Self, ClientError> {
        let (socket, common) = locate(dir)?;
        if let Some(client) = Self::current(&socket)? {
            return Ok(client);
        }
        // One client starts the daemon; the others wait here and then find it running.
        let start = crate::open_lock(&crate::start_lock_path(&common))?;
        start.lock()?;
        if let Some(client) = Self::current(&socket)? {
            return Ok(client);
        }
        let log = common.join("archagent").join("daemon.log");
        if let Ok(mut old) = Self::connect(&socket) {
            let _ = old.call::<_, Value>("daemon.stop", &json!({}));
        }
        if !unlocked(&crate::lock_path(&common))? {
            return Err(ClientError::StartTimeout(START_TIMEOUT, log));
        }
        let h = crate::headroom::sample();
        if h.critical() {
            return Err(ClientError::LowMemory(h.mem_free_pct.unwrap_or(0)));
        }
        std::fs::create_dir_all(common.join("archagent"))?;
        let out = OpenOptions::new().create(true).append(true).open(&log)?;
        let root = Repo::discover(dir, "main")?.root;
        let (mut ready, theirs) = UnixStream::pair()?;
        ready.set_read_timeout(Some(START_TIMEOUT))?;
        Command::new(exe)
            .args(["daemon", "run", "-C"])
            .arg(&root)
            .stdin(Stdio::null())
            .stdout(OwnedFd::from(theirs))
            .stderr(out)
            .process_group(0)
            .spawn()?;
        // A byte when the socket is open, the end of the stream if the daemon exits first, or the timeout.
        let _ = ready.read_exact(&mut [0]);
        Self::connect(&socket).map_err(|_| ClientError::StartTimeout(START_TIMEOUT, log))
    }

    /// A connection to a running daemon of this build.
    fn current(socket: &Path) -> Result<Option<Self>, ClientError> {
        let Ok(mut client) = Self::connect(socket) else { return Ok(None) };
        // An older build may not parse as this build's status; it is replaced too.
        Ok(client.status().is_ok_and(|s| s.build == build_id()).then_some(client))
    }

    fn send(&mut self, method: &str, params: Value) -> Result<u64, ClientError> {
        let id = self.next_id;
        self.next_id += 1;
        let msg = Message { jsonrpc: "2.0".into(), id: Some(id.into()), method: method.into(), params };
        let mut line = serde_json::to_string(&msg)?;
        line.push('\n');
        self.writer.write_all(line.as_bytes())?;
        Ok(id)
    }

    fn read_line(&mut self) -> Result<String, ClientError> {
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err(ClientError::Protocol("the daemon closed the connection".into()));
        }
        Ok(line)
    }

    fn response(&mut self, id: u64) -> Result<Value, ClientError> {
        loop {
            let line = self.read_line()?;
            let Ok(resp) = serde_json::from_str::<Response>(&line) else { continue };
            if resp.id != id {
                continue;
            }
            if let Some(e) = resp.error {
                return Err(ClientError::Rpc { code: e.code, message: e.message });
            }
            return Ok(resp.result.unwrap_or(Value::Null));
        }
    }

    pub fn call<P: Serialize, T: DeserializeOwned>(&mut self, method: &str, params: &P) -> Result<T, ClientError> {
        let id = self.send(method, serde_json::to_value(params)?)?;
        Ok(serde_json::from_value(self.response(id)?)?)
    }

    pub fn status(&mut self) -> Result<Status, ClientError> {
        self.call("daemon.status", &json!({}))
    }

    /// Streams notices until `on` returns false or the daemon goes away. Unknown methods are skipped.
    pub fn watch(self, params: &WatchParams, mut on: impl FnMut(Notice) -> bool) -> Result<(), ClientError> {
        self.stream("events.watch", serde_json::to_value(params)?, |msg| {
            let tagged = json!({ "method": msg.method, "params": msg.params });
            serde_json::from_value::<Notice>(tagged).map_or(true, &mut on)
        })
    }

    /// Streams the state of a session, whole each time, until `on` returns false, it ends or the daemon goes away.
    pub fn watch_session(self, id: &str, mut on: impl FnMut(Overview) -> bool) -> Result<(), ClientError> {
        self.stream("session.watch", json!({ "id": id }), |msg| {
            serde_json::from_value(msg.params).map_or(true, &mut on)
        })
    }

    fn stream(mut self, method: &str, params: Value, mut on: impl FnMut(Message) -> bool) -> Result<(), ClientError> {
        let id = self.send(method, params)?;
        self.response(id)?;
        loop {
            let line = match self.read_line() {
                Ok(line) => line,
                Err(ClientError::Protocol(_)) => return Ok(()),
                Err(e) => return Err(e),
            };
            let Ok(msg) = serde_json::from_str::<Message>(&line) else { continue };
            if !on(msg) {
                return Ok(());
            }
        }
    }
}

/// Waits until a daemon that stops has released its lock. False when it still holds it at the timeout.
fn unlocked(path: &Path) -> io::Result<bool> {
    let lock = crate::open_lock(path)?;
    let (done, free) = mpsc::channel();
    // The kernel wakes a blocked lock, but has no timeout for it.
    std::thread::spawn(move || {
        let locked = lock.lock();
        drop(lock);
        let _ = done.send(locked);
    });
    free.recv_timeout(START_TIMEOUT).map_or(Ok(false), |locked| locked.map(|()| true))
}

#[cfg(test)]
mod tests;
