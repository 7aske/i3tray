use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use i3tray_ipc::{decode_response, encode_request, Request, Response};

pub fn send(socket: &Path, req: &Request) -> Result<Response> {
    let stream = UnixStream::connect(socket)
        .with_context(|| format!("connect to {}", socket.display()))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let mut stream = stream;
    let line = encode_request(req)?;
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .context("read daemon response")?;
    if resp_line.trim().is_empty() {
        bail!("empty response from daemon");
    }
    Ok(decode_response(&resp_line)?)
}

/// Subscribe to tray events; prints each NDJSON event line until EOF or error.
pub fn stream_events(socket: &Path) -> Result<()> {
    let stream = UnixStream::connect(socket)
        .with_context(|| format!("connect to {}", socket.display()))?;
    stream.set_read_timeout(None)?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let mut stream = stream;
    let line = encode_request(&Request::Events)?;
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .context("read daemon response")?;
    let resp = decode_response(&resp_line)?;
    if !resp.is_ok() {
        bail!("events subscribe failed");
    }

    let mut event_line = String::new();
    loop {
        event_line.clear();
        let n = reader.read_line(&mut event_line)?;
        if n == 0 {
            break;
        }
        print!("{event_line}");
        let _ = std::io::stdout().flush();
    }
    Ok(())
}
