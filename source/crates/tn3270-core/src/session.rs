//! Sessão TN3270/TN3270E: Telnet (RFC 854/1091/885), TN3270 (RFC 1576/1646), TN3270E (RFC 2355) e TLS.
//!
//! Uma thread de I/O por sessão trata da ligação, da negociação e da receção; a UI interage através
//! de [`Session`] (clonável) e recebe notificações por um `listener` chamado em threads de fundo.

use crate::consts::aid;
use crate::datastream::DataStreamProcessor;
use crate::ebcdic::CodePage;
use crate::ft::{Transfer, TransferHandle, TransferOutcome, TransferRequest};
use crate::screen::{InputResult, KeyboardLock, ScreenBuffer, ScreenModel};
use crate::snapshot::ScreenSnapshot;
use crate::trace_log::TrafficLogger;
use crate::tracer;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme, StreamOwned};
use std::collections::HashSet;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

// Telnet
const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const IP: u8 = 244;
const NOP: u8 = 241;
const SE: u8 = 240;
const EOR: u8 = 239;
const OPT_BINARY: u8 = 0;
const OPT_SGA: u8 = 3;
const OPT_TM: u8 = 6;
const OPT_TTYPE: u8 = 24;
const OPT_EOR: u8 = 25;
const OPT_TN3270E: u8 = 40;
const TTYPE_IS: u8 = 0;
const TTYPE_SEND: u8 = 1;

// TN3270E (RFC 2355)
const E_CONNECT: u8 = 1;
const E_DEVICE_TYPE: u8 = 2;
const E_FUNCTIONS: u8 = 3;
const E_IS: u8 = 4;
const E_REASON: u8 = 5;
const E_REJECT: u8 = 6;
const E_REQUEST: u8 = 7;
const E_SEND: u8 = 8;
const EF_RESPONSES: u8 = 2;
const DT_3270_DATA: u8 = 0;
const DT_RESPONSE: u8 = 2;
const DT_UNBIND: u8 = 4;
const DT_SSCP_LU: u8 = 7;
const RSF_ERROR_RESPONSE: u8 = 1;
const RSF_ALWAYS_RESPONSE: u8 = 2;
const RESPONSE_POSITIVE: u8 = 0;
const RESPONSE_NEGATIVE: u8 = 1;

const SUPPORTED_FUNCTIONS: [u8; 1] = [EF_RESPONSES];
const MAX_RECORD: usize = 1 << 20;
const POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Disconnected,
    Connecting,
    Negotiating,
    Connected3270,
    ConnectedTn3270E,
}

impl SessionState {
    pub fn is_connected(self) -> bool {
        matches!(self, SessionState::Connected3270 | SessionState::ConnectedTn3270E)
    }
}

#[derive(Clone, Debug)]
pub struct SessionOptions {
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    /// Aceitar certificados não confiáveis (apenas testes/homologação).
    pub allow_untrusted: bool,
    pub lu_name: Option<String>,
    pub model: ScreenModel,
    pub code_page: CodePage,
    /// true = 3279 (cores, atributos estendidos); false = 3278 monocromático.
    pub extended_color: bool,
    /// Negociar TN3270E; se o host recusar, recua para TN3270.
    pub enable_tn3270e: bool,
    /// true = erro de operador bloqueia o teclado até Reset.
    pub strict_keyboard_lock: bool,
    pub connect_timeout: Duration,
    /// Keep-alive Telnet NOP (zero desativa).
    pub keepalive: Duration,
    /// Tamanho do bloco DFT anunciado ao host para transferências IND$FILE.
    pub dft_buffer_size: u16,
}

impl Default for SessionOptions {
    fn default() -> Self {
        SessionOptions {
            host: String::new(),
            port: 23,
            use_tls: false,
            allow_untrusted: false,
            lu_name: None,
            model: ScreenModel::Model2,
            code_page: CodePage::Cp037,
            extended_color: true,
            enable_tn3270e: true,
            strict_keyboard_lock: false,
            connect_timeout: Duration::from_secs(15),
            keepalive: Duration::from_secs(60),
            dft_buffer_size: crate::ft::DEFAULT_BUFFER_SIZE,
        }
    }
}

impl SessionOptions {
    /// Ex.: `IBM-3279-2-E` (o sufixo -E anuncia atributos estendidos e Query).
    pub fn terminal_type(&self) -> String {
        format!("IBM-{}-{}-E", if self.extended_color { "3279" } else { "3278" }, self.model.number())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    ScreenChanged,
    StateChanged(SessionState),
    Alarm,
    /// Aviso de protocolo/fluxo de dados (texto técnico em inglês).
    Message(String),
}

pub type Listener = Arc<dyn Fn(SessionEvent) + Send + Sync>;

/// O cursor está numa linha de comandos do ISPF (`Option ===>`, `Command ===>`)?
fn is_ispf_command_line(screen: &crate::screen::ScreenBuffer) -> bool {
    let cols = screen.cols();
    let (row, col) = (screen.cursor() / cols, screen.cursor() % cols);
    let text = screen.dump_text();
    let Some(line) = text.lines().nth(row) else { return false };
    let label: String = line.chars().take(col).collect::<String>().to_ascii_uppercase();
    let label = label.trim_end();
    label.ends_with("===>") && (label.contains("OPTION") || label.contains("COMMAND"))
}

/// Motivo pelo qual uma transferência de ficheiros não pôde começar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferStartError {
    NotConnected,
    /// Já há uma transferência em curso.
    Busy,
    /// O host não pediu a Query Reply: não usará DFT (o modo CUT não é suportado).
    NoDft,
    KeyboardLocked,
    /// O cursor não está numa linha de comandos (campo de entrada).
    NoInputField,
    FieldTooSmall {
        needed: usize,
        available: usize,
    },
    /// Erro no ficheiro local.
    Local(String),
}

impl std::fmt::Display for TransferStartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransferStartError::NotConnected => write!(f, "not connected"),
            TransferStartError::Busy => write!(f, "a file transfer is already running"),
            TransferStartError::NoDft => write!(f, "the host did not query the terminal: DFT file transfer is not available"),
            TransferStartError::KeyboardLocked => write!(f, "keyboard locked"),
            TransferStartError::NoInputField => write!(f, "the cursor is not on a command line"),
            TransferStartError::FieldTooSmall { needed, available } => {
                write!(f, "the command line is too short ({available} characters, {needed} needed)")
            }
            TransferStartError::Local(e) => write!(f, "{e}"),
        }
    }
}

struct Terminal {
    screen: ScreenBuffer,
    ds: DataStreamProcessor,
}

struct Shared {
    options: SessionOptions,
    term: Mutex<Terminal>,
    state: Mutex<SessionState>,
    assigned_lu: Mutex<Option<String>>,
    disconnect_reason: Mutex<Option<String>>,
    tn3270e: AtomicBool,
    trace: Mutex<Option<Arc<TrafficLogger>>>,
    listener: Listener,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn notify(&self, e: SessionEvent) {
        (self.listener)(e);
    }

    fn state(&self) -> SessionState {
        *lock(&self.state)
    }

    fn set_state(&self, s: SessionState) {
        let changed = {
            let mut st = lock(&self.state);
            let changed = *st != s;
            *st = s;
            changed
        };
        if changed {
            self.notify(SessionEvent::StateChanged(s));
        }
    }

    fn trace(&self) -> Option<Arc<TrafficLogger>> {
        lock(&self.trace).clone()
    }

    fn log_record(&self, direction: &str, record: &[u8], host_to_terminal: bool) {
        let Some(log) = self.trace() else { return };
        let cols = lock(&self.term).screen.cols();
        let cp = self.options.code_page;
        let e = self.tn3270e.load(Ordering::Relaxed);
        let (header, payload) = if e && record.len() >= 5 {
            (
                format!(
                    "    TN3270E header: type={:02X} req={:02X} rsp={:02X} seq={:02X}{:02X}\n",
                    record[0], record[1], record[2], record[3], record[4]
                ),
                &record[5..],
            )
        } else {
            (String::new(), record)
        };
        let description = if e && record.len() >= 5 && record[0] == DT_RESPONSE {
            "    TN3270E RESPONSE".to_string()
        } else if host_to_terminal {
            tracer::describe_host_to_terminal(payload, cols, cp)
        } else {
            tracer::describe_terminal_to_host(payload, cols, cp)
        };
        log.record(direction, record.len(), &tracer::hex_dump(record, cp), &(header + &description));
    }
}

enum Command {
    Send(Vec<u8>),
    Close,
}

/// Identificador de sessão (clonável e partilhável entre threads).
#[derive(Clone)]
pub struct Session {
    shared: Arc<Shared>,
    tx: Sender<Command>,
}

impl Session {
    /// Inicia a ligação em segundo plano. O progresso é comunicado ao `listener`.
    pub fn start(options: SessionOptions, listener: Listener) -> Session {
        let mut screen = ScreenBuffer::new(options.model, options.code_page);
        screen.keyboard_lock = KeyboardLock::NotConnected;
        screen.lock_on_operator_error = options.strict_keyboard_lock;
        let mut ds = DataStreamProcessor::new(options.extended_color);
        ds.dft_buffer_size = options.dft_buffer_size.clamp(crate::ft::MIN_BUFFER_SIZE, crate::ft::MAX_BUFFER_SIZE);
        let shared = Arc::new(Shared {
            options,
            term: Mutex::new(Terminal { screen, ds }),
            state: Mutex::new(SessionState::Connecting),
            assigned_lu: Mutex::new(None),
            disconnect_reason: Mutex::new(None),
            tn3270e: AtomicBool::new(false),
            trace: Mutex::new(None),
            listener,
        });
        let (tx, rx) = mpsc::channel();
        let io_shared = shared.clone();
        thread::Builder::new().name("tn3270-io".into()).spawn(move || io_main(io_shared, rx)).expect("spawn I/O thread");
        Session { shared, tx }
    }

    pub fn options(&self) -> &SessionOptions {
        &self.shared.options
    }

    pub fn state(&self) -> SessionState {
        self.shared.state()
    }

    pub fn is_connected(&self) -> bool {
        self.state().is_connected()
    }

    pub fn assigned_lu(&self) -> Option<String> {
        lock(&self.shared.assigned_lu).clone()
    }

    /// Motivo da desconexão (`None` = fecho normal).
    pub fn disconnect_reason(&self) -> Option<String> {
        lock(&self.shared.disconnect_reason).clone()
    }

    pub fn keyboard_lock(&self) -> KeyboardLock {
        lock(&self.shared.term).screen.keyboard_lock
    }

    pub fn set_trace(&self, logger: Option<Arc<TrafficLogger>>) {
        *lock(&self.shared.trace) = logger;
    }

    /// Operação local sobre o ecrã (com o lock adquirido); notifica a UI.
    pub fn with_screen<R>(&self, f: impl FnOnce(&mut ScreenBuffer) -> R) -> R {
        let r = f(&mut lock(&self.shared.term).screen);
        self.shared.notify(SessionEvent::ScreenChanged);
        r
    }

    pub fn snapshot(&self) -> ScreenSnapshot {
        lock(&self.shared.term).screen.snapshot()
    }

    pub fn screen_text(&self) -> String {
        lock(&self.shared.term).screen.dump_text()
    }

    /// Escreve texto como se fosse digitado ('\n' = New Line, '\t' = Tab). Pára no primeiro erro.
    pub fn type_text(&self, text: &str) -> InputResult {
        self.with_screen(|s| {
            for ch in text.chars() {
                match ch {
                    '\r' => {}
                    '\n' => s.new_line(),
                    '\t' => s.tab(),
                    _ => {
                        let r = s.type_character(ch);
                        if r != InputResult::Accepted {
                            return r;
                        }
                    }
                }
            }
            InputResult::Accepted
        })
    }

    /// Envia uma tecla AID. Devolve false se não houver ligação ou o teclado estiver bloqueado.
    pub fn send_aid(&self, aid_code: u8) -> bool {
        if !self.is_connected() {
            return false;
        }
        let (payload, log_copy) = {
            let mut t = lock(&self.shared.term);
            let Terminal { screen, ds } = &mut *t;
            if screen.keyboard_lock != KeyboardLock::Unlocked {
                return false;
            }
            if aid_code == aid::CLEAR {
                screen.erase_all(false);
            }
            let payload = ds.build_read_modified(screen, aid_code, false, false);
            let log_copy = self.shared.trace().is_some().then(|| ds.build_read_modified(screen, aid_code, false, true));
            screen.last_aid = aid_code;
            screen.keyboard_lock = KeyboardLock::SystemWait;
            screen.insert_mode = false;
            (payload, log_copy)
        };
        self.shared.notify(SessionEvent::ScreenChanged);
        let framed = frame_3270(&self.shared, &payload);
        let log_framed = log_copy.map(|c| frame_3270(&self.shared, &c)).unwrap_or_else(|| framed.clone());
        self.shared.log_record("TERM->HOST", &log_framed, false);
        self.tx.send(Command::Send(escape_record(&framed))).is_ok()
    }

    /// Inicia uma transferência IND$FILE: escreve o comando na linha de comandos atual e prime ENTER.
    /// O progresso lê-se no [`TransferHandle`] devolvido.
    pub fn start_transfer(&self, req: TransferRequest) -> Result<TransferHandle, TransferStartError> {
        if !self.is_connected() {
            return Err(TransferStartError::NotConnected);
        }
        let mut command = req.command();
        let handle = {
            let mut t = lock(&self.shared.term);
            let Terminal { screen, ds } = &mut *t;
            if ds.transfer.as_ref().is_some_and(|t| !t.is_finished()) {
                return Err(TransferStartError::Busy);
            }
            if !ds.queried {
                return Err(TransferStartError::NoDft);
            }
            if screen.keyboard_lock != KeyboardLock::Unlocked {
                return Err(TransferStartError::KeyboardLocked);
            }
            // Primeiro a linha de comandos (sem efeitos no ficheiro local), depois o ficheiro
            let Some(field_len) = screen.prime_input_field() else {
                return Err(TransferStartError::NoInputField);
            };
            // Numa linha "Option ===>" / "Command ===>" do ISPF os comandos TSO levam o prefixo "TSO "
            if req.host_type == crate::ft::HostType::Tso && is_ispf_command_line(screen) {
                command.insert_str(0, "TSO ");
            }
            if field_len < command.chars().count() {
                return Err(TransferStartError::FieldTooSmall { needed: command.chars().count(), available: field_len });
            }
            let before = screen.dump_text();
            let (mut transfer, handle) =
                Transfer::new(req, screen.code_page, ds.dft_buffer_size, command.clone()).map_err(TransferStartError::Local)?;
            transfer.set_screen_before(&before);
            // O "$" de IND$FILE tem de ser o EBCDIC X'5B' em qualquer página de código
            let dollar = crate::ebcdic::to_unicode(0x5B, screen.code_page);
            for ch in command.chars() {
                let ch = if ch == '$' { dollar } else { ch };
                if screen.type_character(ch) != InputResult::Accepted {
                    return Err(TransferStartError::NoInputField);
                }
            }
            ds.transfer = Some(transfer);
            handle
        };
        if let Some(log) = self.shared.trace() {
            log.note(&format!("FILE TRANSFER: {command}"));
        }
        self.shared.notify(SessionEvent::ScreenChanged);
        if !self.send_aid(aid::ENTER) {
            if let Some(t) = lock(&self.shared.term).ds.transfer.as_mut() {
                t.finish(TransferOutcome::LocalError("ENTER not sent".into()));
            }
        }
        Ok(handle)
    }

    /// O host suporta transferências DFT nesta sessão (pediu a Query Reply)?
    pub fn transfer_available(&self) -> bool {
        self.is_connected() && lock(&self.shared.term).ds.queried
    }

    /// ATTN: Telnet Interrupt Process (RFC 1576/2355).
    pub fn send_attention(&self) {
        if self.is_connected() {
            if let Some(t) = self.shared.trace() {
                t.telnet("SENT", "IAC IP (ATTN)");
            }
            let _ = self.tx.send(Command::Send(vec![IAC, IP]));
        }
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(Command::Close);
    }
}

fn frame_3270(shared: &Shared, payload: &[u8]) -> Vec<u8> {
    if shared.tn3270e.load(Ordering::Relaxed) {
        let mut v = vec![DT_3270_DATA, 0, 0, 0, 0];
        v.extend_from_slice(payload);
        v
    } else {
        payload.to_vec()
    }
}

/// Duplica IAC e termina com IAC EOR.
fn escape_record(data: &[u8]) -> Vec<u8> {
    let mut wire = Vec::with_capacity(data.len() + 8);
    for &b in data {
        wire.push(b);
        if b == IAC {
            wire.push(IAC);
        }
    }
    wire.extend_from_slice(&[IAC, EOR]);
    wire
}

// ---------------------------------------------------------------------- transporte

enum Conn {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Conn {
    fn socket(&self) -> &TcpStream {
        match self {
            Conn::Plain(s) => s,
            Conn::Tls(s) => &s.sock,
        }
    }
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Conn::Plain(s) => s.read(buf),
            Conn::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Conn::Plain(s) => s.write(buf),
            Conn::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Conn::Plain(s) => s.flush(),
            Conn::Tls(s) => s.flush(),
        }
    }
}

#[derive(Debug)]
struct AcceptAnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for AcceptAnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn tls_config(allow_untrusted: bool) -> Result<ClientConfig, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = ClientConfig::builder_with_provider(provider.clone()).with_safe_default_protocol_versions().map_err(|e| e.to_string())?;
    if allow_untrusted {
        return Ok(builder.dangerous().with_custom_certificate_verifier(Arc::new(AcceptAnyCertificate(provider))).with_no_client_auth());
    }
    // Certificados do sistema (CAs empresariais) + raízes Mozilla
    let mut roots = RootCertStore::empty();
    for cert in rustls_native_certs::load_native_certs().certs {
        let _ = roots.add(cert);
    }
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Ok(builder.with_root_certificates(roots).with_no_client_auth())
}

fn connect(options: &SessionOptions) -> Result<Conn, String> {
    let addrs: Vec<_> = (options.host.as_str(), options.port).to_socket_addrs().map_err(|e| format!("{}: {e}", options.host))?.collect();
    let mut last_err = format!("{}: no address", options.host);
    let mut sock = None;
    for a in addrs {
        match TcpStream::connect_timeout(&a, options.connect_timeout) {
            Ok(s) => {
                sock = Some(s);
                break;
            }
            Err(e) => last_err = format!("{a}: {e}"),
        }
    }
    let sock = sock.ok_or(last_err)?;
    let _ = sock.set_nodelay(true);

    if !options.use_tls {
        return Ok(Conn::Plain(sock));
    }
    let config = tls_config(options.allow_untrusted)?;
    let name = ServerName::try_from(options.host.clone()).map_err(|e| e.to_string())?;
    let conn = ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
    let mut tls = StreamOwned::new(conn, sock);
    let _ = tls.sock.set_read_timeout(Some(options.connect_timeout));
    while tls.conn.is_handshaking() {
        tls.conn.complete_io(&mut tls.sock).map_err(|e| format!("TLS: {e}"))?;
    }
    Ok(Conn::Tls(Box::new(tls)))
}

// ---------------------------------------------------------------------- protocolo (thread de I/O)

#[derive(Clone, Copy, PartialEq, Eq)]
enum TelnetState {
    Data,
    Iac,
    Will,
    Wont,
    Do,
    Dont,
    Sb,
    SbIac,
}

fn option_name(o: u8) -> String {
    match o {
        OPT_BINARY => "BINARY".into(),
        OPT_SGA => "SGA".into(),
        OPT_TM => "TIMING-MARK".into(),
        OPT_TTYPE => "TERMINAL-TYPE".into(),
        OPT_EOR => "EOR".into(),
        OPT_TN3270E => "TN3270E".into(),
        other => other.to_string(),
    }
}

fn verb_name(v: u8) -> &'static str {
    match v {
        DO => "DO",
        DONT => "DONT",
        WILL => "WILL",
        WONT => "WONT",
        _ => "?",
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

struct Protocol {
    shared: Arc<Shared>,
    conn: Conn,
    local_on: HashSet<u8>,
    remote_on: HashSet<u8>,
    functions: Vec<u8>,
    e_ready: bool,
    e_rejected: bool,
}

impl Protocol {
    fn send_raw(&mut self, data: &[u8]) -> io::Result<()> {
        if let Some(log) = self.shared.trace() {
            if data.len() >= 3 && data[0] == IAC && matches!(data[1], DO | DONT | WILL | WONT) {
                log.telnet("SENT", &format!("{} {}", verb_name(data[1]), option_name(data[2])));
            } else if data.len() >= 5 && data[0] == IAC && data[1] == SB {
                log.telnet("SENT", &format!("SB {} {}", option_name(data[2]), hex(&data[3..data.len() - 2])));
            }
        }
        self.conn.write_all(data)?;
        self.conn.flush()
    }

    fn sb(&mut self, body: &[u8]) -> io::Result<()> {
        let mut v = vec![IAC, SB];
        v.extend_from_slice(body);
        v.extend_from_slice(&[IAC, SE]);
        self.send_raw(&v)
    }

    fn local_supported(&self, o: u8) -> bool {
        match o {
            OPT_BINARY | OPT_EOR | OPT_TTYPE => true,
            OPT_TN3270E => self.shared.options.enable_tn3270e && !self.e_rejected,
            _ => false,
        }
    }

    fn reset_tn3270e(&mut self) {
        self.e_ready = false;
        self.functions.clear();
    }

    fn sync_e_flag(&self) {
        self.shared.tn3270e.store(self.local_on.contains(&OPT_TN3270E), Ordering::Relaxed);
    }

    fn handle_negotiation(&mut self, verb: TelnetState, o: u8) -> io::Result<()> {
        if let Some(log) = self.shared.trace() {
            let v = match verb {
                TelnetState::Do => "DO",
                TelnetState::Dont => "DONT",
                TelnetState::Will => "WILL",
                _ => "WONT",
            };
            log.telnet("RCVD", &format!("{v} {}", option_name(o)));
        }
        match verb {
            TelnetState::Do => {
                if o == OPT_TM {
                    self.send_raw(&[IAC, WILL, OPT_TM])?; // keep-alive do servidor
                } else if self.local_supported(o) {
                    if self.local_on.insert(o) {
                        self.send_raw(&[IAC, WILL, o])?;
                    }
                } else {
                    self.send_raw(&[IAC, WONT, o])?;
                }
            }
            TelnetState::Dont => {
                if self.local_on.remove(&o) {
                    self.send_raw(&[IAC, WONT, o])?;
                    if o == OPT_TN3270E {
                        self.reset_tn3270e();
                    }
                }
            }
            TelnetState::Will => {
                if matches!(o, OPT_BINARY | OPT_EOR | OPT_SGA) {
                    if self.remote_on.insert(o) {
                        self.send_raw(&[IAC, DO, o])?;
                    }
                } else {
                    self.send_raw(&[IAC, DONT, o])?;
                }
            }
            _ => {
                if self.remote_on.remove(&o) {
                    self.send_raw(&[IAC, DONT, o])?;
                }
            }
        }
        self.sync_e_flag();
        self.update_mode();
        Ok(())
    }

    fn handle_subnegotiation(&mut self, sub: &[u8]) -> io::Result<()> {
        if let Some(log) = self.shared.trace() {
            log.telnet(
                "RCVD",
                &format!("SB {} {}", sub.first().map(|&o| option_name(o)).unwrap_or_default(), hex(sub.get(1..).unwrap_or(&[]))),
            );
        }
        if sub.len() < 2 {
            return Ok(());
        }
        let opts = self.shared.options.clone();
        let lu = opts.lu_name.as_ref().map(|l| l.trim().to_ascii_uppercase()).filter(|l| !l.is_empty());

        if sub[0] == OPT_TTYPE && sub[1] == TTYPE_SEND {
            // RFC 1646: LU pedido como "TIPO@LUNAME"
            let mut t = opts.terminal_type();
            if let Some(lu) = &lu {
                t = format!("{t}@{lu}");
            }
            let mut body = vec![OPT_TTYPE, TTYPE_IS];
            body.extend_from_slice(t.as_bytes());
            self.sb(&body)?;
        } else if sub[0] == OPT_TN3270E {
            let d = &sub[1..];
            match (d[0], d.get(1).copied()) {
                (E_SEND, Some(E_DEVICE_TYPE)) => {
                    let mut body = vec![OPT_TN3270E, E_DEVICE_TYPE, E_REQUEST];
                    body.extend_from_slice(opts.terminal_type().as_bytes());
                    if let Some(lu) = &lu {
                        body.push(E_CONNECT);
                        body.extend_from_slice(lu.as_bytes());
                    }
                    self.sb(&body)?;
                }
                (E_DEVICE_TYPE, Some(E_IS)) => {
                    if let Some(p) = d.iter().skip(2).position(|&b| b == E_CONNECT) {
                        let start = p + 3;
                        if start < d.len() {
                            *lock(&self.shared.assigned_lu) = Some(String::from_utf8_lossy(&d[start..]).into_owned());
                        }
                    }
                    let mut body = vec![OPT_TN3270E, E_FUNCTIONS, E_REQUEST];
                    body.extend_from_slice(&SUPPORTED_FUNCTIONS);
                    self.sb(&body)?;
                }
                (E_DEVICE_TYPE, Some(E_REJECT)) => {
                    let reason = if d.len() >= 4 && d[2] == E_REASON { d[3] } else { 0xFF };
                    self.shared.notify(SessionEvent::Message(format!("TN3270E DEVICE-TYPE REJECT: {}", reject_reason(reason))));
                    self.e_rejected = true;
                    self.local_on.remove(&OPT_TN3270E);
                    self.reset_tn3270e();
                    self.send_raw(&[IAC, WONT, OPT_TN3270E])?;
                }
                (E_FUNCTIONS, Some(E_REQUEST)) => {
                    let mut requested: Vec<u8> = Vec::new();
                    for &f in &d[2..] {
                        if !requested.contains(&f) {
                            requested.push(f);
                        }
                    }
                    let agreed: Vec<u8> = requested.iter().copied().filter(|f| SUPPORTED_FUNCTIONS.contains(f)).collect();
                    let accept = agreed.len() == requested.len();
                    let mut body = vec![OPT_TN3270E, E_FUNCTIONS, if accept { E_IS } else { E_REQUEST }];
                    body.extend_from_slice(&agreed);
                    if accept {
                        self.functions = agreed;
                        self.e_ready = true;
                    }
                    self.sb(&body)?;
                }
                (E_FUNCTIONS, Some(E_IS)) => {
                    self.functions = d[2..].iter().copied().filter(|f| SUPPORTED_FUNCTIONS.contains(f)).collect();
                    self.e_ready = true;
                }
                _ => {}
            }
        }
        self.sync_e_flag();
        self.update_mode();
        Ok(())
    }

    fn update_mode(&mut self) {
        let next = if self.local_on.contains(&OPT_TN3270E) {
            if self.e_ready {
                SessionState::ConnectedTn3270E
            } else {
                SessionState::Negotiating
            }
        } else if [OPT_BINARY, OPT_EOR].iter().all(|o| self.local_on.contains(o) && self.remote_on.contains(o)) {
            SessionState::Connected3270
        } else {
            SessionState::Negotiating
        };
        if next == self.shared.state() {
            return;
        }
        {
            let mut t = lock(&self.shared.term);
            if next.is_connected() {
                if t.screen.keyboard_lock == KeyboardLock::NotConnected {
                    t.screen.keyboard_lock = KeyboardLock::Unlocked;
                }
            } else {
                t.screen.keyboard_lock = KeyboardLock::NotConnected;
            }
        }
        self.shared.set_state(next);
        self.shared.notify(SessionEvent::ScreenChanged);
    }

    fn handle_record(&mut self, record: &[u8]) -> io::Result<()> {
        if record.is_empty() {
            return Ok(());
        }
        self.shared.log_record("HOST->TERM", record, true);
        let e_mode = self.local_on.contains(&OPT_TN3270E);
        let responses = self.functions.contains(&EF_RESPONSES);
        let mut reply = None;
        let mut response = None;
        let (alarm, warnings) = {
            let mut guard = lock(&self.shared.term);
            let Terminal { screen, ds } = &mut *guard;
            if e_mode {
                if record.len() < 5 {
                    return Ok(());
                }
                let (dtype, rsf, seq) = (record[0], record[2], [record[3], record[4]]);
                let payload = &record[5..];
                match dtype {
                    DT_3270_DATA | DT_SSCP_LU => reply = ds.process_record(screen, payload),
                    DT_UNBIND => screen.erase_all(false),
                    _ => {}
                }
                if responses && rsf == RSF_ALWAYS_RESPONSE {
                    response = Some(vec![DT_RESPONSE, 0, RESPONSE_POSITIVE, seq[0], seq[1], 0x00]);
                } else if responses && rsf == RSF_ERROR_RESPONSE && !ds.warnings.is_empty() {
                    response = Some(vec![DT_RESPONSE, 0, RESPONSE_NEGATIVE, seq[0], seq[1], 0x00]);
                }
            } else {
                reply = ds.process_record(screen, record);
            }
            let alarm = std::mem::take(&mut ds.alarm_pending);
            (alarm, std::mem::take(&mut ds.warnings))
        };

        self.shared.notify(SessionEvent::ScreenChanged);
        if alarm {
            self.shared.notify(SessionEvent::Alarm);
        }
        for w in warnings {
            if let Some(log) = self.shared.trace() {
                log.note(&format!("WARNING {w}"));
            }
            self.shared.notify(SessionEvent::Message(w));
        }
        if let Some(r) = response {
            self.shared.log_record("TERM->HOST", &r, false);
            self.send_raw(&escape_record(&r))?;
        }
        if let Some(r) = reply {
            let framed = frame_3270(&self.shared, &r);
            self.shared.log_record("TERM->HOST", &framed, false);
            self.send_raw(&escape_record(&framed))?;
        }
        Ok(())
    }
}

fn reject_reason(r: u8) -> String {
    match r {
        0 => "CONN-PARTNER".into(),
        1 => "DEVICE-IN-USE".into(),
        2 => "INV-ASSOCIATE".into(),
        3 => "INV-NAME (LU name)".into(),
        4 => "INV-DEVICE-TYPE".into(),
        5 => "TYPE-NAME-ERROR".into(),
        6 => "UNKNOWN-ERROR".into(),
        7 => "UNSUPPORTED-REQ".into(),
        other => format!("0x{other:02X}"),
    }
}

fn finish(shared: &Shared, reason: Option<String>) {
    if let Some(log) = shared.trace() {
        log.note(&match &reason {
            Some(r) => format!("Connection closed: {r}"),
            None => "Connection closed".into(),
        });
    }
    *lock(&shared.disconnect_reason) = reason;
    lock(&shared.term).screen.keyboard_lock = KeyboardLock::NotConnected;
    shared.tn3270e.store(false, Ordering::Relaxed);
    shared.set_state(SessionState::Disconnected);
    shared.notify(SessionEvent::ScreenChanged);
}

fn io_main(shared: Arc<Shared>, rx: Receiver<Command>) {
    shared.notify(SessionEvent::StateChanged(SessionState::Connecting));
    let conn = match connect(&shared.options) {
        Ok(c) => c,
        Err(e) => {
            finish(&shared, Some(e));
            return;
        }
    };
    let _ = conn.socket().set_read_timeout(Some(POLL_INTERVAL));
    shared.set_state(SessionState::Negotiating);

    let mut p = Protocol {
        shared: shared.clone(),
        conn,
        local_on: HashSet::new(),
        remote_on: HashSet::new(),
        functions: Vec::new(),
        e_ready: false,
        e_rejected: false,
    };
    let reason = run(&mut p, &rx);
    let _ = p.conn.socket().shutdown(std::net::Shutdown::Both);
    finish(&shared, reason);
}

/// Ciclo principal: comandos da UI, receção com máquina de estados Telnet e keep-alive.
fn run(p: &mut Protocol, rx: &Receiver<Command>) -> Option<String> {
    let mut buf = [0u8; 16384];
    let mut record: Vec<u8> = Vec::with_capacity(4096);
    let mut sub: Vec<u8> = Vec::with_capacity(64);
    let mut state = TelnetState::Data;
    let keepalive = p.shared.options.keepalive;
    let mut last_keepalive = Instant::now();

    loop {
        loop {
            match rx.try_recv() {
                Ok(Command::Send(bytes)) => {
                    if let Err(e) = p.send_raw(&bytes) {
                        return Some(e.to_string());
                    }
                }
                Ok(Command::Close) | Err(TryRecvError::Disconnected) => return None,
                Err(TryRecvError::Empty) => break,
            }
        }

        // Transferência IND$FILE: tempo esgotado no arranque / cancelamento antes de começar
        let finished_now = {
            let mut t = lock(&p.shared.term);
            let Terminal { screen, ds } = &mut *t;
            match ds.transfer.as_mut() {
                Some(tr) if !tr.is_finished() => {
                    tr.poll(|| screen.dump_text());
                    tr.is_finished()
                }
                _ => false,
            }
        };
        if finished_now {
            p.shared.notify(SessionEvent::ScreenChanged);
        }

        if !keepalive.is_zero() && last_keepalive.elapsed() >= keepalive {
            last_keepalive = Instant::now();
            if let Err(e) = p.send_raw(&[IAC, NOP]) {
                return Some(e.to_string());
            }
        }

        let n = match p.conn.read(&mut buf) {
            Ok(0) => return None, // fechado pelo host
            Ok(n) => n,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => continue,
            Err(e) => return Some(e.to_string()),
        };

        for &b in &buf[..n] {
            let result = match state {
                TelnetState::Data => {
                    if b == IAC {
                        state = TelnetState::Iac;
                    } else if record.len() < MAX_RECORD {
                        record.push(b);
                    }
                    Ok(())
                }
                TelnetState::Iac => {
                    state = TelnetState::Data;
                    match b {
                        IAC => {
                            if record.len() < MAX_RECORD {
                                record.push(IAC);
                            }
                            Ok(())
                        }
                        EOR => {
                            let r = std::mem::take(&mut record);
                            p.handle_record(&r)
                        }
                        WILL => {
                            state = TelnetState::Will;
                            Ok(())
                        }
                        WONT => {
                            state = TelnetState::Wont;
                            Ok(())
                        }
                        DO => {
                            state = TelnetState::Do;
                            Ok(())
                        }
                        DONT => {
                            state = TelnetState::Dont;
                            Ok(())
                        }
                        SB => {
                            sub.clear();
                            state = TelnetState::Sb;
                            Ok(())
                        }
                        _ => Ok(()), // NOP, GA, DM, AYT…
                    }
                }
                TelnetState::Will | TelnetState::Wont | TelnetState::Do | TelnetState::Dont => {
                    let verb = state;
                    state = TelnetState::Data;
                    p.handle_negotiation(verb, b)
                }
                TelnetState::Sb => {
                    if b == IAC {
                        state = TelnetState::SbIac;
                    } else if sub.len() < 4096 {
                        sub.push(b);
                    }
                    Ok(())
                }
                TelnetState::SbIac => {
                    if b == SE {
                        state = TelnetState::Data;
                        let s = std::mem::take(&mut sub);
                        p.handle_subnegotiation(&s)
                    } else {
                        if b == IAC {
                            sub.push(IAC);
                        }
                        state = TelnetState::Sb;
                        Ok(())
                    }
                }
            };
            if let Err(e) = result {
                return Some(e.to_string());
            }
        }
    }
}
