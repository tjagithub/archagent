//! One child and its requests, each under a deadline and the memory limit.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::error::{Limits, ServerError};
use super::{frame, memory};

/// How long a wait for an answer goes on before the child's memory is read.
const MEMORY_LOOK: Duration = Duration::from_millis(100);

pub(super) struct Rpc {
    child: Child,
    to: Sender<Value>,
    from: Receiver<Value>,
    /// The first line the child wrote to stderr, which names a crash.
    complaint: Receiver<String>,
    next: u64,
    limits: Limits,
}

impl Rpc {
    pub(super) fn spawn(binary: &Path, args: &[&str], cwd: &Path, limits: Limits) -> Result<Self, ServerError> {
        let start = |cause| ServerError::Start { path: binary.into(), cause };
        let mut command = Command::new(binary);
        command.args(args).current_dir(cwd).env("GOMEMLIMIT", limits.memory.to_string());
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(start)?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(mut stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(start(std::io::Error::other("no pipes")));
        };
        // Its own threads, so that a child that neither reads nor writes cannot block a request.
        let (to, outbox) = mpsc::channel::<Value>();
        std::thread::spawn(move || outbox.iter().try_for_each(|m| frame::write(&mut stdin, &m)));
        let (inbox, from) = mpsc::channel();
        std::thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            while let Ok(Some(message)) = frame::read(&mut stdout) {
                if inbox.send(message).is_err() {
                    break;
                }
            }
        });
        let (first, complaint) = mpsc::channel();
        std::thread::spawn(move || {
            let mut lines = BufReader::new(stderr).lines().map_while(Result::ok);
            if let Some(line) = lines.by_ref().find(|l| !l.trim().is_empty()) {
                let _ = first.send(line);
            }
            lines.for_each(drop);
        });
        Ok(Self { child, to, from, complaint, next: 0, limits })
    }

    /// The result of one request. After a failure the child is gone.
    pub(super) fn call(&mut self, method: &'static str, params: Value) -> Result<Value, ServerError> {
        self.next += 1;
        let request = json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params });
        let answer = self.to.send(request).map_err(|_| self.exited(method)).and_then(|()| self.answer(method));
        if answer.is_err() {
            self.stop();
        }
        let mut answer = answer?;
        match answer.get("error") {
            Some(e) => {
                let cause = e.get("message").and_then(Value::as_str).unwrap_or("no reason given").to_string();
                Err(ServerError::Refused { method, cause })
            }
            None => Ok(answer.get_mut("result").map(Value::take).unwrap_or(Value::Null)),
        }
    }

    fn answer(&mut self, method: &'static str) -> Result<Value, ServerError> {
        let deadline = Instant::now() + self.limits.time;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let got = self.from.recv_timeout(left.min(MEMORY_LOOK));
            if memory::resident(self.child.id()).is_some_and(|bytes| bytes > self.limits.memory) {
                return Err(ServerError::Memory { method, limit: self.limits.memory });
            }
            match got {
                Ok(message) if message.get("id").and_then(Value::as_u64) == Some(self.next) => return Ok(message),
                Err(RecvTimeoutError::Disconnected) => return Err(self.exited(method)),
                _ if Instant::now() >= deadline => {
                    return Err(ServerError::Time { method, limit: self.limits.time });
                }
                _ => {}
            }
        }
    }

    fn exited(&self, method: &'static str) -> ServerError {
        let cause = self.complaint.recv_timeout(MEMORY_LOOK).unwrap_or_else(|_| "it said nothing".into());
        ServerError::Exited { method, cause }
    }

    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Rpc {
    fn drop(&mut self) {
        self.stop();
    }
}
