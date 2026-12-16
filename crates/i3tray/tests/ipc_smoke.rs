use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use i3tray_ipc::{decode_response, encode_request, Request, Response};

fn wait_socket(path: &Path, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if path.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn daemon_null_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("test.sock");
    let bin = env!("CARGO_BIN_EXE_i3tray");

    let mut child = Command::new(bin)
        .args([
            "daemon",
            "--null",
            "--socket",
            sock.to_str().unwrap(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn daemon");

    assert!(wait_socket(&sock, Duration::from_secs(2)), "socket not created");

    let ping = send(&sock, &Request::Ping);
    assert!(ping.is_ok());

    let _ = send(&sock, &Request::Show { anchor: None });
    let q = send(&sock, &Request::Query);
    match q {
        Response::Ok {
            query: Some(query), ..
        } => assert!(query.visible),
        other => panic!("unexpected {other:?}"),
    }

    let _ = send(&sock, &Request::Hide);
    let q = send(&sock, &Request::Query);
    match q {
        Response::Ok {
            query: Some(query), ..
        } => {
            assert!(!query.visible);
            assert!(query.icons.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }

    // Events subscribe: first line is ok ack; null backend emits no further lines until kill.
    {
        let mut stream = UnixStream::connect(&sock).unwrap();
        let line = encode_request(&Request::Events).unwrap();
        stream.write_all(line.as_bytes()).unwrap();
        stream.write_all(b"\n").unwrap();
        let mut reader = BufReader::new(stream);
        let mut resp = String::new();
        reader.read_line(&mut resp).unwrap();
        let decoded = decode_response(&resp).unwrap();
        assert!(decoded.is_ok());
    }

    let _ = child.kill();
    let _ = child.wait();
}

fn send(sock: &Path, req: &Request) -> Response {
    let mut stream = UnixStream::connect(sock).unwrap();
    let line = encode_request(req).unwrap();
    stream.write_all(line.as_bytes()).unwrap();
    stream.write_all(b"\n").unwrap();
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    reader.read_line(&mut resp).unwrap();
    decode_response(&resp).unwrap()
}
