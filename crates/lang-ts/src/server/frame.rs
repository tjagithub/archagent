//! `Content-Length` framing of JSON-RPC messages.

use std::io::{self, BufRead, Write};

use serde_json::Value;

const MAX_BYTES: usize = 256 << 20;

pub(super) fn write(to: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = message.to_string();
    write!(to, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    to.flush()
}

/// The next message; `None` when the stream ends between messages.
pub(super) fn read(from: &mut impl BufRead) -> io::Result<Option<Value>> {
    let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_string());
    let (mut length, mut started) = (None, false);
    loop {
        let mut line = String::new();
        if io::Read::take(&mut *from, 1024).read_line(&mut line)? == 0 {
            return if started { Err(bad("the stream ends in a header")) } else { Ok(None) };
        }
        started = true;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.strip_prefix("Content-Length:") {
            length = Some(n.trim().parse::<usize>().map_err(|_| bad("a length that is no number"))?);
        }
    }
    let length = length.filter(|n| *n <= MAX_BYTES).ok_or_else(|| bad("no usable Content-Length"))?;
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}
