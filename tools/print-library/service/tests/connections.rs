//! Several requests opened at once are all answered, each on its own
//! kept-open connection, as a browser loading the page sends them.
//!
//! `tiny_http` before 0.12.2 gave one idle worker to two connections, so
//! with more connections than idle workers some waited until the browser
//! closed another: the page stood without its queue for tens of seconds.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// How long the server may take to listen, or a request to be answered.
const WAIT: Duration = Duration::from_secs(10);
/// What Chrome opens to one host.
const CONNECTIONS: usize = 6;

/// The service in a process of its own, so that it can be paused.
struct Server(Child);

impl Server {
    fn signal(&self, name: &str) {
        let done = Command::new("kill").args([name, &self.0.id().to_string()]).status().unwrap();
        assert!(done.success(), "kill {name}");
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // A paused process is killed too.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn connect(port: u16) -> TcpStream {
    let deadline = Instant::now() + WAIT;
    loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => return s,
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the server never listened: {e}"),
        }
    }
}

fn ask(socket: &mut TcpStream, port: u16) {
    write!(socket, "GET /api/queue HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
}

fn answered(socket: &mut TcpStream) -> bool {
    socket.set_read_timeout(Some(WAIT)).unwrap();
    let mut head = [0; 15];
    socket.read_exact(&mut head).is_ok() && &head == b"HTTP/1.1 200 OK"
}

#[test]
fn requests_opened_at_once_are_all_answered_while_every_connection_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    let folder = |name: &str| {
        let path = dir.path().join(name);
        fs::create_dir(&path).unwrap();
        path
    };
    let config = dir.path().join("config.toml");
    let (main_clone, checkouts, models) = (folder("notebook"), folder("checkouts"), folder("models"));
    fs::write(&config, format!("main_clone = {main_clone:?}\ncheckouts = {checkouts:?}\nmodels = {models:?}\n")).unwrap();
    // A fixed high port, apart from `tests/watch.rs`'s.
    let port = 48_000 + (std::process::id() % 1000) as u16;
    let server = Server(
        Command::new(env!("CARGO_BIN_EXE_print-library"))
            .args(["serve", "--port", &port.to_string(), "--config"])
            .arg(&config)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut first = connect(port);
    ask(&mut first, port);
    assert!(answered(&mut first));
    drop(first);

    // Paused, the server finds every connection waiting when it goes on, and
    // takes them all before a worker has woken.
    server.signal("-STOP");
    let mut open: Vec<TcpStream> = (0..CONNECTIONS).map(|_| connect(port)).collect();
    open.iter_mut().for_each(|s| ask(s, port));
    server.signal("-CONT");

    let waiting = open.iter_mut().filter_map(|s| (!answered(s)).then_some(())).count();
    assert_eq!(waiting, 0, "of {CONNECTIONS} requests, this many were never answered");
}
