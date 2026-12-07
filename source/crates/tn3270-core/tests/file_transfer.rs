//! Transferência IND$FILE (DFT) de ponta a ponta contra um host simulado em loopback.
//! As sequências de campos estruturados seguem um traço real de um host z/OS (TSO).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tn3270_core::consts::{aid, commands, orders, wcc};
use tn3270_core::ebcdic::{self, CodePage};
use tn3270_core::ft::{Direction, TransferOutcome, TransferPhase, TransferRequest, ASC2FT, FT2ASC};
use tn3270_core::session::{Session, SessionOptions, SessionState, TransferStartError};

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

struct Host {
    stream: TcpStream,
    pending: Vec<u8>,
}

impl Host {
    fn send_record(&mut self, rec: &[u8]) {
        let mut out = Vec::with_capacity(rec.len() + 2);
        for &b in rec {
            out.push(b);
            if b == IAC {
                out.push(IAC);
            }
        }
        out.extend_from_slice(&[IAC, EOR]);
        self.stream.write_all(&out).unwrap();
    }

    fn send(&mut self, data: &[u8]) {
        self.stream.write_all(data).unwrap();
    }

    fn fill(&mut self) {
        let mut buf = [0u8; 65536];
        let n = self.stream.read(&mut buf).expect("read from client");
        assert!(n > 0, "client closed");
        self.pending.extend_from_slice(&buf[..n]);
    }

    fn expect(&mut self, needle: &[u8]) {
        loop {
            if let Some(i) = self.pending.windows(needle.len()).position(|w| w == needle) {
                self.pending.drain(..i + needle.len());
                return;
            }
            self.fill();
        }
    }

    fn read_record(&mut self) -> Vec<u8> {
        loop {
            // Procura IAC EOR que não seja um IAC duplicado
            let mut i = 0;
            while i + 1 < self.pending.len() {
                if self.pending[i] == IAC {
                    if self.pending[i + 1] == EOR {
                        let raw: Vec<u8> = self.pending[..i].to_vec();
                        self.pending.drain(..i + 2);
                        let mut rec = Vec::with_capacity(raw.len());
                        let mut j = 0;
                        while j < raw.len() {
                            rec.push(raw[j]);
                            j += if raw[j] == IAC { 2 } else { 1 };
                        }
                        return rec;
                    }
                    i += 2;
                } else {
                    i += 1;
                }
            }
            self.fill();
        }
    }

    /// WSF com um ou mais campos estruturados.
    fn wsf(&mut self, sfs: &[&[u8]]) {
        let mut rec = vec![commands::WRITE_STRUCTURED_FIELD];
        for sf in sfs {
            rec.extend_from_slice(sf);
        }
        self.send_record(&rec);
    }
}

fn sf(id_and_body: &[u8]) -> Vec<u8> {
    let len = (id_and_body.len() + 2) as u16;
    [&len.to_be_bytes()[..], id_and_body].concat()
}

/// Pedido Open como num host real (o nome ocupa os últimos 7 bytes).
fn open_request(name: &[u8; 7]) -> Vec<u8> {
    let mut body = vec![0xD0, 0x00, 0x12, 0x01, 0x06, 0x01, 0x01, 0x04, 0x03, 0x0a, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x11, 0x01, 0x01, 0x00];
    body.extend_from_slice(&[0x50, 0x05, 0x52, 0x03, 0xf0, 0x03, 0x09]);
    body.extend_from_slice(name);
    sf(&body)
}

fn data_insert(data: &[u8]) -> Vec<u8> {
    let mut body = vec![0xD0, 0x47, 0x04, 0xC0, 0x80, 0x61];
    body.extend_from_slice(&((data.len() + 5) as u16).to_be_bytes());
    body.extend_from_slice(data);
    sf(&body)
}

/// Liga em TN3270 clássico, responde à Query e mostra um ecrã "READY" com uma linha de comandos.
fn connect(dir: &std::path::Path) -> (Session, Host) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let session = Session::start(
        SessionOptions {
            host: "127.0.0.1".into(),
            port,
            keepalive: Duration::ZERO,
            enable_tn3270e: false,
            code_page: CodePage::Cp1140,
            ..Default::default()
        },
        Arc::new(|_| {}),
    );
    let (stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut host = Host { stream, pending: Vec::new() };
    host.send(&[IAC, DO, TN3270E]);
    host.expect(&[IAC, WONT, TN3270E]);
    host.send(&[IAC, DO, TTYPE, IAC, SB, TTYPE, 1, IAC, SE]);
    host.expect(&[IAC, SE]);
    host.send(&[IAC, DO, OPT_EOR, IAC, WILL, OPT_EOR, IAC, DO, BINARY, IAC, WILL, BINARY]);
    host.expect(&[IAC, WILL, OPT_EOR]);
    host.expect(&[IAC, DO, OPT_EOR]);
    host.expect(&[IAC, WILL, BINARY]);
    host.expect(&[IAC, DO, BINARY]);
    let deadline = Instant::now() + TIMEOUT;
    while session.state() != SessionState::Connected3270 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    // Antes da Query o host não pode usar DFT
    let early = session.start_transfer(TransferRequest { local_file: dir.join("x"), host_file: "X".into(), ..Default::default() });
    assert_eq!(early.err(), Some(TransferStartError::NoDft));

    host.wsf(&[&sf(&[0x01, 0xFF, 0x02])]);
    let qr = host.read_record();
    assert_eq!(qr[0], aid::STRUCTURED_FIELD);
    assert!(qr.windows(2).any(|w| w == [0x81, 0x95]), "Query Reply must announce DDM (0x95)");

    // READY + campo de entrada (linha de comandos)
    let mut ew = vec![commands::ERASE_WRITE, wcc::KEYBOARD_RESTORE, orders::START_FIELD, 0x60];
    ew.extend(ebcdic::encode("READY", CodePage::Cp1140));
    ew.extend_from_slice(&[orders::SET_BUFFER_ADDRESS, 0x40, 0xD0, orders::START_FIELD, 0x40, orders::INSERT_CURSOR]);
    host.send_record(&ew);
    let deadline = Instant::now() + TIMEOUT;
    while !session.transfer_available() || session.keyboard_lock() != tn3270_core::KeyboardLock::Unlocked {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    (session, host)
}

fn host_text_to_bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| FT2ASC[ebcdic::from_unicode(c, CodePage::Cp1140).unwrap_or(0x6F) as usize]).collect()
}

fn wait_finished(h: &tn3270_core::ft::TransferHandle) -> TransferOutcome {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let TransferPhase::Finished(o) = h.status().phase {
            return o;
        }
        assert!(Instant::now() < deadline, "transfer did not finish");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn send_file_to_host_text_mode() {
    let dir = tempdir();
    let local = dir.join("programa.cbl");
    let text = "       IDENTIFICATION DIVISION.\n      * Olá João, ação!\n".repeat(200);
    std::fs::write(&local, &text).unwrap();
    let (session, mut host) = connect(&dir);

    let handle = session
        .start_transfer(TransferRequest {
            direction: Direction::Send,
            local_file: local.clone(),
            host_file: "'IBMUSER.COBOL(PROG1)'".into(),
            ..Default::default()
        })
        .unwrap();

    // O ENTER leva o comando IND$FILE escrito na linha de comandos
    let enter = host.read_record();
    assert_eq!(enter[0], aid::ENTER);
    let typed = ebcdic::decode(&enter[3..], CodePage::Cp1140);
    assert!(typed.contains("IND$FILE PUT 'IBMUSER.COBOL(PROG1)' ASCII CRLF"), "{typed}");
    assert!(enter.contains(&0x5B), "'$' must be EBCDIC X'5B'");

    host.wsf(&[&sf(&[0x40, 0x00, 0xF1, 0xC2]), &open_request(b"FT:DATA")]);
    assert_eq!(host.read_record(), vec![0x88, 0x00, 0x05, 0xD0, 0x00, 0x09]);

    let mut received = Vec::new();
    let mut recnum = 1u32;
    loop {
        host.wsf(&[
            &sf(&[0x40, 0x00, 0xF1, 0xC2]),
            &sf(&[0xD0, 0x45, 0x11, 0x01, 0x05, 0x00, 0x06, 0x00, 0x09, 0x05, 0x01, 0x03, 0x00]),
            &sf(&[0xD0, 0x46, 0x11, 0x01, 0x04, 0x00, 0x80]),
        ]);
        let mut r = host.read_record();
        if recnum == 1 {
            // Um host real pede de novo o bloco com Read Modified: tem de vir igual
            host.send_record(&[commands::READ_MODIFIED]);
            assert_eq!(host.read_record(), r);
        }
        assert_eq!(&r[..4], &[0x88, r[1], r[2], 0xD0]);
        if r[4..6] == [0x46, 0x08] {
            assert_eq!(&r[6..10], &[0x69, 0x04, 0x22, 0x00], "EOF");
            break;
        }
        assert_eq!(&r[4..8], &[0x46, 0x05, 0x63, 0x06]);
        assert_eq!(u32::from_be_bytes([r[8], r[9], r[10], r[11]]), recnum);
        assert_eq!(&r[12..15], &[0xC0, 0x80, 0x61]);
        let n = u16::from_be_bytes([r[15], r[16]]) as usize - 5;
        assert!(n <= 4096 - 27);
        received.extend(r.drain(17..17 + n));
        recnum += 1;
    }
    assert!(recnum > 2, "several blocks");
    host.wsf(&[&sf(&[0xD0, 0x41, 0x12])]);
    assert_eq!(host.read_record(), vec![0x88, 0x00, 0x05, 0xD0, 0x41, 0x09]);
    host.wsf(&[&open_request(b"FT:MSG ")]);
    host.read_record();
    host.wsf(&[&sf(&[0xD0, 0x47, 0x11, 0x01, 0x05, 0x00, 0x80, 0x00]), &data_insert(b"TRANS03   File transfer complete$   ")]);
    assert_eq!(host.read_record(), vec![0x88, 0x00, 0x0B, 0xD0, 0x47, 0x05, 0x63, 0x06, 0, 0, 0, 1]);

    assert_eq!(wait_finished(&handle), TransferOutcome::Success("TRANS03   File transfer complete".into()));
    // O host recebe "ASCII" com CR/LF; desfazendo a tabela do IND$FILE volta-se ao texto original
    let back: String =
        received.iter().map(|&b| if b < 0x20 { b as char } else { ebcdic::to_unicode(ASC2FT[b as usize], CodePage::Cp1140) }).collect();
    assert!(back == text.replace('\n', "\r\n"), "round trip: {:?}", &back[..80.min(back.len())]);
    assert_eq!(handle.status().bytes, received.len() as u64);
}

#[test]
fn receive_file_from_host_text_mode() {
    let dir = tempdir();
    let local = dir.join("recebido.txt");
    let (session, mut host) = connect(&dir);
    let handle = session
        .start_transfer(TransferRequest {
            direction: Direction::Receive,
            local_file: local.clone(),
            host_file: "'IBMUSER.DADOS'".into(),
            ..Default::default()
        })
        .unwrap();
    let enter = host.read_record();
    assert!(ebcdic::decode(&enter[3..], CodePage::Cp1140).contains("IND$FILE GET 'IBMUSER.DADOS' ASCII CRLF"));

    host.wsf(&[&open_request(b"FT:DATA")]);
    host.read_record();
    let lines = ["LINHA UM", "Ação São Tomé €", "FIM"];
    let mut payload = Vec::new();
    for l in lines {
        payload.extend(host_text_to_bytes(l));
        payload.extend_from_slice(b"\r\n");
    }
    payload.push(0x1A);
    for (i, chunk) in payload.chunks(10).enumerate() {
        host.wsf(&[&sf(&[0xD0, 0x47, 0x11, 0x01, 0x05, 0x00, 0x80, 0x00]), &data_insert(chunk)]);
        let ack = host.read_record();
        assert_eq!(&ack[4..8], &[0x47, 0x05, 0x63, 0x06]);
        assert_eq!(u32::from_be_bytes([ack[8], ack[9], ack[10], ack[11]]), i as u32 + 1);
    }
    host.wsf(&[&sf(&[0xD0, 0x41, 0x12])]);
    host.read_record();
    host.wsf(&[&open_request(b"FT:MSG ")]);
    host.read_record();
    host.wsf(&[&data_insert(b"TRANS03 File transfer complete$")]);
    host.read_record();
    assert!(matches!(wait_finished(&handle), TransferOutcome::Success(_)));

    let nl = if cfg!(windows) { "\r\n" } else { "\n" };
    let expected: String = lines.iter().map(|l| format!("{l}{nl}")).collect();
    assert_eq!(std::fs::read_to_string(&local).unwrap(), expected);
}

#[test]
fn host_error_and_cancel() {
    let dir = tempdir();
    let local = dir.join("nao-existe.txt");
    let (session, mut host) = connect(&dir);

    // Erro do IND$FILE (p.ex. data set inexistente): só chega a mensagem; o ficheiro novo é apagado
    let handle = session
        .start_transfer(TransferRequest {
            direction: Direction::Receive,
            local_file: local.clone(),
            host_file: "'NADA'".into(),
            ..Default::default()
        })
        .unwrap();
    host.read_record();
    host.wsf(&[&open_request(b"FT:MSG ")]);
    host.read_record();
    host.wsf(&[&data_insert(b"TRANS34 Host data set not found; file transfer canceled$")]);
    host.read_record();
    assert_eq!(wait_finished(&handle), TransferOutcome::HostError("TRANS34 Host data set not found; file transfer canceled".into()));
    assert!(!local.exists());

    // Cancelamento a meio de um envio: o terminal responde com erro ao próximo Get
    let up = dir.join("grande.bin");
    std::fs::write(&up, vec![0x55u8; 20000]).unwrap();
    host.send_record(&[commands::WRITE, wcc::KEYBOARD_RESTORE]);
    std::thread::sleep(Duration::from_millis(100));
    let handle = session
        .start_transfer(TransferRequest {
            direction: Direction::Send,
            local_file: up,
            host_file: "'BIN'".into(),
            ascii: false,
            ..Default::default()
        })
        .unwrap();
    host.read_record();
    host.wsf(&[&open_request(b"FT:DATA")]);
    host.read_record();
    host.wsf(&[&sf(&[0xD0, 0x46, 0x11, 0x01, 0x04, 0x00, 0x80])]);
    let first = host.read_record();
    assert_eq!(&first[4..6], &[0x46, 0x05]);
    assert_eq!(&first[17..20], &[0x55, 0x55, 0x55], "binary data is sent unchanged");
    handle.cancel();
    host.wsf(&[&sf(&[0xD0, 0x46, 0x11, 0x01, 0x04, 0x00, 0x80])]);
    assert_eq!(host.read_record(), vec![0x88, 0x00, 0x09, 0xD0, 0x46, 0x08, 0x69, 0x04, 0x01, 0x00]);
    host.wsf(&[&open_request(b"FT:MSG ")]);
    host.read_record();
    host.wsf(&[&data_insert(b"TRANS13 Error writing file to host: file transfer canceled$")]);
    host.read_record();
    assert_eq!(wait_finished(&handle), TransferOutcome::Cancelled);
    session.disconnect();
}

#[test]
fn ispf_command_line_gets_tso_prefix() {
    let dir = tempdir();
    let (session, mut host) = connect(&dir);
    // Ecrã ISPF: "Option ===>" seguido do campo de entrada
    let mut ew = vec![commands::ERASE_WRITE, wcc::KEYBOARD_RESTORE, orders::START_FIELD, 0x60];
    ew.extend(ebcdic::encode("Option ===>", CodePage::Cp1140));
    ew.extend_from_slice(&[orders::START_FIELD, 0x40, orders::INSERT_CURSOR]);
    ew.extend(std::iter::repeat_n(0x00, 60));
    ew.extend_from_slice(&[orders::START_FIELD, 0x60]);
    host.send_record(&ew);
    std::thread::sleep(Duration::from_millis(200));
    let handle = session
        .start_transfer(TransferRequest {
            direction: Direction::Receive,
            local_file: dir.join("pgm.txt"),
            host_file: "'INEFE07.FONTES(PGM107)'".into(),
            ..Default::default()
        })
        .unwrap();
    let enter = host.read_record();
    let typed = ebcdic::decode(&enter[3..], CodePage::Cp1140);
    assert!(typed.contains("TSO IND$FILE GET 'INEFE07.FONTES(PGM107)' ASCII CRLF"), "{typed}");
    assert!(handle.status().command.starts_with("TSO IND$FILE"));
    handle.cancel();
    session.disconnect();
}

fn tempdir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("tn3270-ft-{}-{:?}", std::process::id(), std::thread::current().id()));
    let d = std::path::PathBuf::from(d.to_string_lossy().replace(['(', ')'], ""));
    std::fs::create_dir_all(&d).unwrap();
    d
}
