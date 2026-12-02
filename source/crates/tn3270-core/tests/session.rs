//! Testes de ponta a ponta contra um "host" TN3270 simulado em loopback.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tn3270_core::address;
use tn3270_core::consts::{aid, commands, orders, wcc};
use tn3270_core::ebcdic::{self, CodePage};
use tn3270_core::screen::{InputResult, KeyboardLock, ScreenModel};
use tn3270_core::session::{Session, SessionEvent, SessionOptions, SessionState};

const IAC: u8 = 255;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const EOR: u8 = 239;
const BINARY: u8 = 0;
const TTYPE: u8 = 24;
const OPT_EOR: u8 = 25;
const TN3270E: u8 = 40;
const TIMEOUT: Duration = Duration::from_secs(10);

struct FakeHost {
    stream: TcpStream,
    pending: Vec<u8>,
}

impl FakeHost {
    fn accept(listener: &TcpListener) -> FakeHost {
        let (stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        FakeHost { stream, pending: Vec::new() }
    }

    /// Byte a byte, para exercitar fronteiras de leitura.
    fn send(&mut self, data: &[u8]) {
        for b in data {
            self.stream.write_all(&[*b]).unwrap();
        }
    }

    fn fill(&mut self) {
        let mut buf = [0u8; 1024];
        let n = self.stream.read(&mut buf).expect("read from client");
        assert!(n > 0, "client closed");
        self.pending.extend_from_slice(&buf[..n]);
    }

    fn find(&self, needle: &[u8]) -> Option<usize> {
        self.pending.windows(needle.len()).position(|w| w == needle)
    }

    fn expect(&mut self, needle: &[u8]) {
        loop {
            if let Some(i) = self.find(needle) {
                self.pending.drain(..i + needle.len());
                return;
            }
            self.fill();
        }
    }

    fn read_record(&mut self) -> Vec<u8> {
        loop {
            if let Some(i) = self.find(&[IAC, EOR]) {
                let rec = self.pending[..i].to_vec();
                self.pending.drain(..i + 2);
                return rec;
            }
            self.fill();
        }
    }
}

fn start(options: SessionOptions) -> (TcpListener, Session, Arc<Mutex<Vec<SessionEvent>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let session = Session::start(
        SessionOptions { host: "127.0.0.1".into(), port, keepalive: Duration::ZERO, ..options },
        Arc::new(move |e| ev.lock().unwrap().push(e)),
    );
    (listener, session, events)
}

fn wait_for(cond: impl Fn() -> bool) {
    let deadline = Instant::now() + TIMEOUT;
    while !cond() {
        assert!(Instant::now() < deadline, "condition not met");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn tn3270e_negotiation_lu_and_aid_round_trip() {
    let (listener, session, _) = start(SessionOptions { lu_name: Some("lu01".into()), ..Default::default() });
    let mut host = FakeHost::accept(&listener);

    host.send(&[IAC, DO, TN3270E]);
    host.expect(&[IAC, WILL, TN3270E]);
    host.send(&[IAC, SB, TN3270E, 8, 2, IAC, SE]);
    host.expect(&[&[IAC, SB, TN3270E, 2, 7][..], b"IBM-3279-2-E", &[1], b"LU01", &[IAC, SE]].concat());
    host.send(&[&[IAC, SB, TN3270E, 2, 4][..], b"IBM-3279-2-E", &[1], b"LU01", &[IAC, SE]].concat());
    host.expect(&[IAC, SB, TN3270E, 3, 7, 2, IAC, SE]);
    host.send(&[IAC, SB, TN3270E, 3, 4, 2, IAC, SE]);
    wait_for(|| session.state() == SessionState::ConnectedTn3270E);
    assert_eq!(session.assigned_lu().as_deref(), Some("LU01"));

    host.send(&[
        0x00,
        0x00,
        0x02,
        0x00,
        0x07,
        commands::ERASE_WRITE,
        wcc::KEYBOARD_RESTORE,
        orders::START_FIELD,
        0x40,
        orders::INSERT_CURSOR,
        IAC,
        EOR,
    ]);
    assert_eq!(host.read_record(), vec![0x02, 0x00, 0x00, 0x00, 0x07, 0x00]);

    wait_for(|| session.keyboard_lock() == KeyboardLock::Unlocked && session.snapshot().cursor == 1);
    assert_eq!(session.type_text("ABC"), InputResult::Accepted);
    assert!(session.send_aid(aid::ENTER));
    assert_eq!(session.keyboard_lock(), KeyboardLock::SystemWait);

    let (c1, c2) = address::encode(4, 1920);
    let (f1, f2) = address::encode(1, 1920);
    let expected =
        [&[0, 0, 0, 0, 0, aid::ENTER, c1, c2, orders::SET_BUFFER_ADDRESS, f1, f2][..], &ebcdic::encode("ABC", CodePage::Cp037)].concat();
    assert_eq!(host.read_record(), expected);
    session.disconnect();
}

#[test]
fn tn3270_fallback_and_query_reply() {
    let (listener, session, _) = start(SessionOptions { model: ScreenModel::Model5, enable_tn3270e: false, ..Default::default() });
    let mut host = FakeHost::accept(&listener);

    host.send(&[IAC, DO, TN3270E]);
    host.expect(&[IAC, WONT, TN3270E]);
    host.send(&[IAC, DO, TTYPE]);
    host.expect(&[IAC, WILL, TTYPE]);
    host.send(&[IAC, SB, TTYPE, 1, IAC, SE]);
    host.expect(&[&[IAC, SB, TTYPE, 0][..], b"IBM-3279-5-E", &[IAC, SE]].concat());
    host.send(&[IAC, DO, OPT_EOR, IAC, WILL, OPT_EOR, IAC, DO, BINARY, IAC, WILL, BINARY]);
    host.expect(&[IAC, WILL, OPT_EOR]);
    host.expect(&[IAC, DO, OPT_EOR]);
    host.expect(&[IAC, WILL, BINARY]);
    host.expect(&[IAC, DO, BINARY]);
    wait_for(|| session.state() == SessionState::Connected3270);

    host.send(&[IAC, DO, BINARY]); // não deve gerar resposta
    host.send(&[commands::WRITE_STRUCTURED_FIELD, 0x00, 0x05, 0x01, IAC, IAC, 0x02, IAC, EOR]);
    let reply = host.read_record();
    assert_eq!(reply[0], aid::STRUCTURED_FIELD);
    assert_eq!(&reply[3..5], &[0x81, 0x80]);

    host.send(&[commands::ERASE_WRITE_ALTERNATE, wcc::KEYBOARD_RESTORE, IAC, EOR]);
    wait_for(|| session.snapshot().cols == 132);
    assert_eq!(session.snapshot().rows, 27);
    session.disconnect();
}

#[test]
fn device_type_reject_falls_back() {
    let (listener, session, events) = start(SessionOptions { lu_name: Some("BADLU".into()), ..Default::default() });
    let mut host = FakeHost::accept(&listener);
    host.send(&[IAC, DO, TN3270E]);
    host.expect(&[IAC, WILL, TN3270E]);
    host.send(&[IAC, SB, TN3270E, 2, 6, 5, 3, IAC, SE]);
    host.expect(&[IAC, WONT, TN3270E]);
    wait_for(|| events.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Message(m) if m.contains("INV-NAME"))));
    session.disconnect();
}

#[test]
fn host_close_is_reported() {
    let (listener, session, _) = start(SessionOptions::default());
    let host = FakeHost::accept(&listener);
    drop(host);
    wait_for(|| session.state() == SessionState::Disconnected);
    assert_eq!(session.keyboard_lock(), KeyboardLock::NotConnected);
}

#[test]
fn connection_refused_is_reported() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let session = Session::start(SessionOptions { host: "127.0.0.1".into(), port, ..Default::default() }, Arc::new(|_| {}));
    wait_for(|| session.state() == SessionState::Disconnected);
    assert!(session.disconnect_reason().is_some());
}
