//! Transferência de ficheiros IND$FILE em modo DFT (Distributed Function Terminal).
//!
//! Funcionamento (o mesmo dos emuladores IBM PCOMM, x3270, Extra!, Reflection):
//!
//! 1. O emulador escreve na linha de comandos do host (TSO READY, ISPF 6, CMS Ready, CICS)
//!    `IND$FILE PUT|GET ficheiro [opções]` e prime ENTER.
//! 2. Como o terminal anunciou na Query Reply o suporte DDM (0x95), o IND$FILE usa
//!    *Write Structured Field* com o campo estruturado 0xD0 (File Transfer Data):
//!    - `Open` (`FT:DATA`) → o terminal confirma;
//!    - receção (GET): `Insert` + `Data Insert` com blocos do ficheiro → o terminal confirma cada registo;
//!    - envio (PUT): `Set Cursor` + `Get` → o terminal responde com um bloco do ficheiro local
//!      (ou com "fim de ficheiro");
//!    - `Close` → confirmação;
//!    - `Open` (`FT:MSG`) + `Data Insert` com a mensagem final (`TRANS03 … complete` = sucesso).
//! 3. As respostas do terminal vão com AID 0x88 (Structured Field).
//!
//! No modo texto (`ASCII`) é o host que converte EBCDIC↔ASCII com uma tabela fixa; com
//! `remap` o emulador desfaz essa tabela e usa a página de código da sessão, para que os
//! caracteres acentuados fiquem corretos (o ficheiro local é UTF-8).

use crate::ebcdic::{self, CodePage};
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// Pedidos do host
const TR_OPEN_REQ: u16 = 0x0012;
const TR_CLOSE_REQ: u16 = 0x4112;
const TR_SET_CUR_REQ: u16 = 0x4511;
const TR_GET_REQ: u16 = 0x4611;
const TR_INSERT_REQ: u16 = 0x4711;
const TR_DATA_INSERT: u16 = 0x4704;
// Respostas do terminal
const TR_GET_REPLY: u16 = 0x4605;
const TR_NORMAL_REPLY: u16 = 0x4705;
const TR_ERROR_REPLY: u8 = 0x08;
const TR_CLOSE_REPLY: u16 = 0x4109;
const TR_OPEN_ACK: u16 = 0x0009;
const TR_RECNUM_HDR: u16 = 0x6306;
const TR_ERROR_HDR: u16 = 0x6904;
const TR_NOT_COMPRESSED: u16 = 0xC080;
const TR_BEGIN_DATA: u8 = 0x61;
const TR_ERR_EOF: u16 = 0x2200;
const TR_ERR_CMDFAIL: u16 = 0x0100;

const SF_TRANSFER_DATA: u8 = 0xD0;
const AID_SF: u8 = 0x88;
const END_TRANSFER: &[u8] = b"TRANS03";

/// Tamanho do bloco DFT anunciado ao host (Query Reply DDM).
pub const DEFAULT_BUFFER_SIZE: u16 = 4096;
pub const MIN_BUFFER_SIZE: u16 = 256;
pub const MAX_BUFFER_SIZE: u16 = 32767;

/// Tempo sem resposta do IND$FILE (teclado já livre) até desistir. Generoso: num Hercules
/// lento o TSO pode demorar a carregar o IND$FILE depois de escrever no ecrã.
const START_TIMEOUT: Duration = Duration::from_secs(12);

/// "ASCII" → EBCDIC, tal como o IND$FILE converte (tabela fixa do host).
pub const ASC2FT: [u8; 256] = [
    0x00, 0x01, 0x02, 0x03, 0x37, 0x2d, 0x2e, 0x2f, 0x16, 0x05, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, //
    0x10, 0x11, 0x12, 0x13, 0x3c, 0x3d, 0x32, 0x26, 0x18, 0x19, 0x3f, 0x27, 0x1c, 0x1d, 0x1e, 0x1f, //
    0x40, 0x5a, 0x7f, 0x7b, 0x5b, 0x6c, 0x50, 0x7d, 0x4d, 0x5d, 0x5c, 0x4e, 0x6b, 0x60, 0x4b, 0x61, //
    0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0x7a, 0x5e, 0x4c, 0x7e, 0x6e, 0x6f, //
    0x7c, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, //
    0xd7, 0xd8, 0xd9, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0x4a, 0xe0, 0x4f, 0x5f, 0x6d, //
    0x79, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, //
    0x97, 0x98, 0x99, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xc0, 0x6a, 0xd0, 0xa1, 0x07, //
    0x20, 0x21, 0x22, 0x23, 0x24, 0x15, 0x06, 0x17, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x09, 0x0a, 0x1b, //
    0x30, 0x31, 0x1a, 0x33, 0x34, 0x35, 0x36, 0x08, 0x38, 0x39, 0x3a, 0x3b, 0x04, 0x14, 0x3e, 0xe1, //
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, //
    0x58, 0x59, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, //
    0x76, 0x77, 0x78, 0x80, 0x8a, 0x8b, 0x8c, 0x8d, 0x8e, 0x8f, 0x90, 0x9a, 0x9b, 0x9c, 0x9d, 0x9e, //
    0x9f, 0xa0, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf, 0xb0, 0xb1, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, //
    0xb8, 0xb9, 0xba, 0xbb, 0xbc, 0xbd, 0xbe, 0xbf, 0xca, 0xcb, 0xcc, 0xcd, 0xce, 0xcf, 0xda, 0xdb, //
    0xdc, 0xdd, 0xde, 0xdf, 0xea, 0xeb, 0xec, 0xed, 0xee, 0xef, 0xfa, 0xfb, 0xfc, 0xfd, 0xfe, 0xff, //
];

/// EBCDIC → "ASCII", tal como o IND$FILE converte (inversa de [`ASC2FT`]).
pub const FT2ASC: [u8; 256] = [
    0x00, 0x01, 0x02, 0x03, 0x9c, 0x09, 0x86, 0x7f, 0x97, 0x8d, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, //
    0x10, 0x11, 0x12, 0x13, 0x9d, 0x85, 0x08, 0x87, 0x18, 0x19, 0x92, 0x8f, 0x1c, 0x1d, 0x1e, 0x1f, //
    0x80, 0x81, 0x82, 0x83, 0x84, 0x00, 0x17, 0x1b, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x05, 0x06, 0x07, //
    0x90, 0x91, 0x16, 0x93, 0x94, 0x95, 0x96, 0x04, 0x98, 0x99, 0x9a, 0x9b, 0x14, 0x15, 0x9e, 0x1a, //
    0x20, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0x5b, 0x2e, 0x3c, 0x28, 0x2b, 0x5d, //
    0x26, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf, 0xb0, 0xb1, 0x21, 0x24, 0x2a, 0x29, 0x3b, 0x5e, //
    0x2d, 0x2f, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0x7c, 0x2c, 0x25, 0x5f, 0x3e, 0x3f, //
    0xba, 0xbb, 0xbc, 0xbd, 0xbe, 0xbf, 0xc0, 0xc1, 0xc2, 0x60, 0x3a, 0x23, 0x40, 0x27, 0x3d, 0x22, //
    0xc3, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, //
    0xca, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f, 0x70, 0x71, 0x72, 0xcb, 0xcc, 0xcd, 0xce, 0xcf, 0xd0, //
    0xd1, 0x7e, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, //
    0xd8, 0xd9, 0xda, 0xdb, 0xdc, 0xdd, 0xde, 0xdf, 0xe0, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, //
    0x7b, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0xe8, 0xe9, 0xea, 0xeb, 0xec, 0xed, //
    0x7d, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x4f, 0x50, 0x51, 0x52, 0xee, 0xef, 0xf0, 0xf1, 0xf2, 0xf3, //
    0x5c, 0x9f, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, //
    0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0xfa, 0xfb, 0xfc, 0xfd, 0xfe, 0xff, //
];

// ---------------------------------------------------------------------- pedido

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Direction {
    /// PC → mainframe (`IND$FILE PUT`).
    #[default]
    Send,
    /// Mainframe → PC (`IND$FILE GET`).
    Receive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum HostType {
    #[default]
    Tso,
    Vm,
    Cics,
}

impl HostType {
    pub const ALL: [HostType; 3] = [HostType::Tso, HostType::Vm, HostType::Cics];

    pub fn label(self) -> &'static str {
        match self {
            HostType::Tso => "TSO",
            HostType::Vm => "VM/CMS",
            HostType::Cics => "CICS",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum RecordFormat {
    /// Deixa o host decidir.
    #[default]
    Default,
    Fixed,
    Variable,
    Undefined,
}

impl RecordFormat {
    pub const ALL: [RecordFormat; 4] = [RecordFormat::Default, RecordFormat::Fixed, RecordFormat::Variable, RecordFormat::Undefined];

    pub fn code(self) -> &'static str {
        match self {
            RecordFormat::Default => "",
            RecordFormat::Fixed => "F",
            RecordFormat::Variable => "V",
            RecordFormat::Undefined => "U",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum SpaceUnits {
    #[default]
    Default,
    Tracks,
    Cylinders,
    /// Blocos médios (o tamanho vai em `avblock`).
    Avblock,
}

impl SpaceUnits {
    pub const ALL: [SpaceUnits; 4] = [SpaceUnits::Default, SpaceUnits::Tracks, SpaceUnits::Cylinders, SpaceUnits::Avblock];

    pub fn code(self) -> &'static str {
        match self {
            SpaceUnits::Default => "",
            SpaceUnits::Tracks => "TRACKS",
            SpaceUnits::Cylinders => "CYLINDERS",
            SpaceUnits::Avblock => "AVBLOCK",
        }
    }
}

/// Parâmetros de uma transferência (também guardados como últimos usados).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TransferRequest {
    pub direction: Direction,
    pub local_file: PathBuf,
    /// TSO: `'USER.DADOS'`, `JCL(MEMBRO)`; CMS: `NOME TIPO A`; CICS: `NOME`.
    pub host_file: String,
    pub host_type: HostType,
    /// Modo texto (`ASCII`): o host converte EBCDIC↔ASCII. false = binário.
    pub ascii: bool,
    /// Texto: fins de linha CR/LF ↔ registos.
    pub crlf: bool,
    /// Texto: converter com a página de código da sessão (acentos corretos; ficheiro local UTF-8).
    pub remap: bool,
    /// Envio: acrescentar ao ficheiro do host. Receção: acrescentar ao ficheiro local.
    pub append: bool,
    /// Receção: substituir o ficheiro local se existir.
    pub overwrite: bool,
    pub recfm: RecordFormat,
    pub lrecl: u32,
    pub blksize: u32,
    pub units: SpaceUnits,
    pub primary_space: u32,
    pub secondary_space: u32,
    pub avblock: u32,
    /// Opções extra acrescentadas ao comando.
    pub extra: String,
}

impl Default for TransferRequest {
    fn default() -> Self {
        TransferRequest {
            direction: Direction::Send,
            local_file: PathBuf::new(),
            host_file: String::new(),
            host_type: HostType::Tso,
            ascii: true,
            crlf: true,
            remap: true,
            append: false,
            overwrite: false,
            recfm: RecordFormat::Default,
            lrecl: 0,
            blksize: 0,
            units: SpaceUnits::Default,
            primary_space: 0,
            secondary_space: 0,
            avblock: 0,
            extra: String::new(),
        }
    }
}

impl TransferRequest {
    /// Comando IND$FILE, tal como é escrito no host (o `$` é sempre o EBCDIC X'5B').
    pub fn command(&self) -> String {
        let send = self.direction == Direction::Send;
        let mut c = format!("IND$FILE {} {}", if send { "PUT" } else { "GET" }, self.host_file.trim());
        let mut opts: Vec<String> = Vec::new();
        if self.ascii {
            opts.push("ASCII".into());
        } else if self.host_type == HostType::Cics {
            opts.push("BINARY".into());
        }
        if self.ascii && self.crlf {
            opts.push("CRLF".into());
        } else if self.host_type == HostType::Cics {
            opts.push("NOCRLF".into());
        }
        if self.append && send {
            opts.push("APPEND".into());
        }
        if send {
            match self.host_type {
                HostType::Tso => {
                    if self.recfm != RecordFormat::Default {
                        opts.push(format!("RECFM({})", self.recfm.code()));
                        if self.lrecl > 0 {
                            opts.push(format!("LRECL({})", self.lrecl));
                        }
                        if self.blksize > 0 {
                            opts.push(format!("BLKSIZE({})", self.blksize));
                        }
                    }
                    if self.units != SpaceUnits::Default {
                        let mut space = format!("SPACE({}", self.primary_space.max(1));
                        if self.secondary_space > 0 {
                            space += &format!(",{}", self.secondary_space);
                        }
                        space.push(')');
                        opts.push(space);
                        opts.push(match self.units {
                            SpaceUnits::Avblock => format!("AVBLOCK({})", self.avblock.max(1)),
                            u => u.code().to_string(),
                        });
                    }
                }
                HostType::Vm => {
                    if matches!(self.recfm, RecordFormat::Fixed | RecordFormat::Variable) {
                        opts.push(format!("RECFM {}", self.recfm.code()));
                        if self.lrecl > 0 {
                            opts.push(format!("LRECL {}", self.lrecl));
                        }
                    }
                }
                HostType::Cics => {}
            }
        }
        let extra = self.extra.trim();
        if !extra.is_empty() {
            opts.push(extra.to_string());
        }
        if !opts.is_empty() {
            // TSO: opções separadas por espaço; CMS e CICS: depois de "("
            c.push(' ');
            if self.host_type != HostType::Tso {
                c.push('(');
            }
            c.push_str(&opts.join(" "));
        }
        c
    }
}

/// TSO: um nome sem plicas com pontos recebe o prefixo do utilizador (`INEFE07.X` → `INEFE07.INEFE07.X`).
/// Devolve as sugestões (nome completo, nome com membro) para avisar o utilizador.
pub fn tso_quote_suggestion(host_file: &str, member_word: &str) -> Option<(String, String)> {
    let h = host_file.trim();
    if h.is_empty() || h.starts_with('\'') || !h.contains('.') || h.contains(' ') {
        return None;
    }
    let up = h.to_uppercase();
    let full = format!("'{up}'");
    let member = if up.contains('(') { full.clone() } else { format!("'{up}({member_word})'") };
    Some((full, member))
}

// ---------------------------------------------------------------------- estado partilhado com a UI

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferPhase {
    /// Comando enviado; à espera que o IND$FILE abra a transferência.
    Starting,
    Running,
    /// Cancelamento pedido; à espera do próximo pedido do host para o enviar.
    Cancelling,
    Finished(TransferOutcome),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferOutcome {
    /// Mensagem final do host (`TRANS03 … complete`).
    Success(String),
    /// Mensagem de erro do IND$FILE (`TRANSnn …`).
    HostError(String),
    /// Erro local (ficheiro, protocolo).
    LocalError(String),
    Cancelled,
    /// O host respondeu sem iniciar a transferência (IND$FILE inexistente, opção inválida no ISPF,
    /// cursor fora da linha de comandos…). Contém as linhas do ecrã que o host alterou.
    NoResponse(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct TransferStatus {
    pub direction: Direction,
    pub local_file: PathBuf,
    pub host_file: String,
    pub command: String,
    pub phase: TransferPhase,
    /// Bytes transferidos (do lado do host).
    pub bytes: u64,
    /// Tamanho do ficheiro local (envio), para a barra de progresso.
    pub total: Option<u64>,
    pub started: Instant,
}

impl TransferStatus {
    pub fn is_finished(&self) -> bool {
        matches!(self.phase, TransferPhase::Finished(_))
    }
}

/// Controlo partilhado entre a UI e a sessão.
#[derive(Clone)]
pub struct TransferHandle {
    status: Arc<Mutex<TransferStatus>>,
    cancel: Arc<AtomicBool>,
}

impl TransferHandle {
    pub fn status(&self) -> TransferStatus {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------- máquina de estados

enum Local {
    Writer(BufWriter<File>),
    /// Dados a enviar, já convertidos (fins de linha, página de código).
    Reader(VecDeque<u8>),
    Closed,
}

pub struct Transfer {
    req: TransferRequest,
    code_page: CodePage,
    buffer_size: usize,
    local: Local,
    created_file: bool,
    status: Arc<Mutex<TransferStatus>>,
    cancel: Arc<AtomicBool>,
    message_mode: bool,
    data_opened: bool,
    recnum: u32,
    eof: bool,
    abort_sent: bool,
    /// Última resposta a um Get (repetida se o host fizer Read Modified).
    pub saved_reply: Option<Vec<u8>>,
    /// Momento em que o teclado ficou livre sem a transferência ter começado.
    idle_since: Option<Instant>,
    /// Ecrã antes do ENTER, para mostrar o que o host respondeu se não iniciar a transferência.
    screen_before: Vec<String>,
}

fn put16(o: &mut Vec<u8>, v: u16) {
    o.extend_from_slice(&v.to_be_bytes());
}

fn get16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]))
}

/// Resposta com AID 0x88 e um campo estruturado 0xD0.
fn reply(body: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(body.len() + 4);
    o.push(AID_SF);
    put16(&mut o, (body.len() + 3) as u16);
    o.push(SF_TRANSFER_DATA);
    o.extend_from_slice(body);
    o
}

/// Converte o ficheiro local no fluxo de bytes que o IND$FILE espera.
fn prepare_upload(data: &[u8], req: &TransferRequest, cp: CodePage) -> Vec<u8> {
    if !req.ascii {
        return data.to_vec();
    }
    let mut out = Vec::with_capacity(data.len() + data.len() / 32);
    let mut last_cr = false;
    let push = |out: &mut Vec<u8>, b: u8, last_cr: &mut bool| {
        if req.crlf && b == b'\n' && !*last_cr {
            out.push(b'\r');
        }
        *last_cr = b == b'\r';
        out.push(b);
    };
    if req.remap {
        // Texto UTF-8 (ou Latin-1, se não for UTF-8 válido) → EBCDIC da sessão → "ASCII" do IND$FILE
        let text: String = match std::str::from_utf8(data) {
            Ok(s) => s.to_string(),
            Err(_) => data.iter().map(|&b| b as char).collect(),
        };
        for ch in text.trim_start_matches('\u{feff}').chars() {
            let u = ch as u32;
            let b = if u < 0x20 || (0x80..0x9f).contains(&u) {
                FT2ASC[ASC2FT[u as usize] as usize]
            } else if u == 0x9f {
                FT2ASC[0xff]
            } else {
                FT2ASC[ebcdic::from_unicode(ch, cp).unwrap_or(0x6f) as usize]
            };
            push(&mut out, b, &mut last_cr);
        }
    } else {
        for &b in data {
            push(&mut out, b, &mut last_cr);
        }
    }
    out
}

/// Converte um bloco recebido em modo texto para o ficheiro local.
fn convert_download(data: &[u8], req: &TransferRequest, cp: CodePage) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 8);
    for &c in data {
        if req.crlf && (c == b'\r' || c == 0x1a) {
            continue;
        }
        if c == b'\n' && req.crlf && cfg!(windows) {
            out.extend_from_slice(b"\r\n");
            continue;
        }
        if !req.remap {
            out.push(c);
            continue;
        }
        let ch = if c < 0x20 || ((0x80..0xa0).contains(&c) && c != 0x9f) {
            char::from(c)
        } else if c == 0xff {
            '\u{9f}'
        } else {
            ebcdic::to_unicode(ASC2FT[c as usize], cp)
        };
        let mut buf = [0u8; 4];
        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
    }
    out
}

impl Transfer {
    /// Prepara a transferência: abre/lê o ficheiro local. Devolve o controlo para a UI.
    /// `command` é o comando realmente escrito no host (p.ex. com o prefixo `TSO ` no ISPF).
    pub fn new(req: TransferRequest, code_page: CodePage, buffer_size: u16, command: String) -> Result<(Transfer, TransferHandle), String> {
        let mut created_file = false;
        let mut total = None;
        let local = match req.direction {
            Direction::Receive => {
                let exists = req.local_file.exists();
                if exists && !req.append && !req.overwrite {
                    return Err(format!("{}: file exists", req.local_file.display()));
                }
                created_file = !exists;
                let f = OpenOptions::new()
                    .create(true)
                    .write(true)
                    .append(req.append)
                    .truncate(!req.append)
                    .open(&req.local_file)
                    .map_err(|e| format!("{}: {e}", req.local_file.display()))?;
                Local::Writer(BufWriter::new(f))
            }
            Direction::Send => {
                let mut data = Vec::new();
                File::open(&req.local_file)
                    .and_then(|mut f| f.read_to_end(&mut data))
                    .map_err(|e| format!("{}: {e}", req.local_file.display()))?;
                let prepared = prepare_upload(&data, &req, code_page);
                total = Some(prepared.len() as u64);
                Local::Reader(prepared.into())
            }
        };
        let status = Arc::new(Mutex::new(TransferStatus {
            direction: req.direction,
            local_file: req.local_file.clone(),
            host_file: req.host_file.clone(),
            command,
            phase: TransferPhase::Starting,
            bytes: 0,
            total,
            started: Instant::now(),
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let handle = TransferHandle { status: status.clone(), cancel: cancel.clone() };
        let t = Transfer {
            req,
            code_page,
            buffer_size: buffer_size.clamp(MIN_BUFFER_SIZE, MAX_BUFFER_SIZE) as usize,
            local,
            created_file,
            status,
            cancel,
            message_mode: false,
            data_opened: false,
            recnum: 1,
            eof: false,
            abort_sent: false,
            saved_reply: None,
            idle_since: None,
            screen_before: Vec::new(),
        };
        Ok((t, handle))
    }

    fn st(&self) -> std::sync::MutexGuard<'_, TransferStatus> {
        self.status.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_finished(&self) -> bool {
        self.st().is_finished()
    }

    fn set_phase(&self, p: TransferPhase) {
        let mut s = self.st();
        if !s.is_finished() {
            s.phase = p;
        }
    }

    /// Termina a transferência (fecha o ficheiro; apaga um ficheiro novo incompleto se falhou).
    pub fn finish(&mut self, outcome: TransferOutcome) {
        if self.is_finished() {
            return;
        }
        let ok = matches!(outcome, TransferOutcome::Success(_));
        let mut outcome = outcome;
        if let Local::Writer(w) = &mut self.local {
            if let Err(e) = w.flush() {
                if ok {
                    outcome = TransferOutcome::LocalError(format!("{}: {e}", self.req.local_file.display()));
                }
            }
        }
        self.local = Local::Closed;
        let ok = matches!(outcome, TransferOutcome::Success(_));
        if !ok && self.created_file && self.req.direction == Direction::Receive {
            let _ = std::fs::remove_file(&self.req.local_file);
        }
        self.saved_reply = None;
        self.st().phase = TransferPhase::Finished(outcome);
    }

    /// Chamado quando o host liberta o teclado: se o IND$FILE nunca respondeu, desiste ao fim de algum tempo.
    pub fn note_keyboard(&mut self, unlocked: bool) {
        if self.data_opened || self.message_mode {
            self.idle_since = None;
        } else if unlocked {
            self.idle_since.get_or_insert_with(Instant::now);
        } else {
            self.idle_since = None;
        }
    }

    /// Guarda o ecrã antes do comando (para comparar com a resposta do host).
    pub fn set_screen_before(&mut self, text: &str) {
        self.screen_before = text.lines().map(str::to_string).collect();
    }

    /// Verificações periódicas: tempo esgotado no arranque, cancelamento antes de começar.
    /// `screen` dá o texto atual do ecrã (só é pedido quando é preciso).
    pub fn poll(&mut self, screen: impl FnOnce() -> String) {
        if self.is_finished() || self.data_opened || self.message_mode {
            return;
        }
        if self.cancel.load(Ordering::Relaxed) {
            self.finish(TransferOutcome::Cancelled);
        } else if self.idle_since.is_some_and(|t| t.elapsed() >= START_TIMEOUT) {
            let now = screen();
            let changed: Vec<String> = now
                .lines()
                .enumerate()
                .filter(|(i, l)| self.screen_before.get(*i).map(String::as_str) != Some(*l))
                .map(|(_, l)| l.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|l| !l.is_empty() && !l.to_ascii_uppercase().contains("FILE GET") && !l.to_ascii_uppercase().contains("FILE PUT"))
                .take(4)
                .collect();
            self.finish(TransferOutcome::NoResponse(changed));
        }
    }

    /// Processa um campo estruturado 0xD0 completo (com o comprimento). Devolve a resposta (AID 0x88).
    pub fn handle_sf(&mut self, sf: &[u8]) -> Option<Vec<u8>> {
        if self.is_finished() {
            return None;
        }
        let len = get16(sf, 0)? as usize;
        let kind = get16(sf, 3)?;
        match kind {
            TR_OPEN_REQ => Some(self.open(sf, len)),
            TR_INSERT_REQ | TR_SET_CUR_REQ => None,
            TR_DATA_INSERT => self.data_insert(sf),
            TR_GET_REQ => Some(self.get()),
            TR_CLOSE_REQ => {
                if let Local::Writer(w) = &mut self.local {
                    let _ = w.flush();
                }
                Some(reply(&TR_CLOSE_REPLY.to_be_bytes()))
            }
            _ => None,
        }
    }

    fn open(&mut self, sf: &[u8], len: usize) -> Vec<u8> {
        // O nome ("FT:DATA" ou "FT:MSG ") ocupa os últimos 7 bytes do pedido
        let end = len.min(sf.len());
        let name = &sf[end.saturating_sub(7)..end];
        self.message_mode = name.starts_with(b"FT:MSG");
        if !self.message_mode {
            self.data_opened = true;
            if self.cancel.load(Ordering::Relaxed) {
                self.set_phase(TransferPhase::Cancelling);
            } else {
                self.set_phase(TransferPhase::Running);
            }
        }
        self.recnum = 1;
        self.eof = false;
        reply(&TR_OPEN_ACK.to_be_bytes())
    }

    fn data_ack(&mut self) -> Vec<u8> {
        let mut b = Vec::with_capacity(8);
        put16(&mut b, TR_NORMAL_REPLY);
        put16(&mut b, TR_RECNUM_HDR);
        b.extend_from_slice(&self.recnum.to_be_bytes());
        self.recnum += 1;
        reply(&b)
    }

    fn abort(&mut self, request: u16) -> Vec<u8> {
        self.abort_sent = true;
        self.set_phase(TransferPhase::Cancelling);
        let mut b = vec![(request >> 8) as u8, TR_ERROR_REPLY];
        put16(&mut b, TR_ERROR_HDR);
        put16(&mut b, TR_ERR_CMDFAIL);
        reply(&b)
    }

    fn data_insert(&mut self, sf: &[u8]) -> Option<Vec<u8>> {
        // len(2) D0 4704 C080 61 tamanho+5(2) dados
        let n = (get16(sf, 8)? as usize).saturating_sub(5);
        let data = sf.get(10..(10 + n).min(sf.len()))?;
        if self.message_mode {
            let ack = self.data_ack();
            let end = data.iter().position(|&b| b == b'$').unwrap_or(data.len());
            let text: String = data[..end].iter().map(|&b| b as char).collect::<String>().trim().to_string();
            let outcome = if self.abort_sent || self.cancel.load(Ordering::Relaxed) {
                TransferOutcome::Cancelled
            } else if data.starts_with(END_TRANSFER) {
                TransferOutcome::Success(text)
            } else {
                TransferOutcome::HostError(text)
            };
            self.finish(outcome);
            return Some(ack);
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Some(self.abort(TR_DATA_INSERT));
        }
        let chunk = if self.req.ascii && (self.req.crlf || self.req.remap) {
            convert_download(data, &self.req, self.code_page)
        } else {
            data.to_vec()
        };
        if let Local::Writer(w) = &mut self.local {
            if let Err(e) = w.write_all(&chunk) {
                let msg = format!("{}: {e}", self.req.local_file.display());
                let r = self.abort(TR_DATA_INSERT);
                self.finish(TransferOutcome::LocalError(msg));
                return Some(r);
            }
        }
        self.st().bytes += data.len() as u64;
        Some(self.data_ack())
    }

    fn get(&mut self) -> Vec<u8> {
        if self.cancel.load(Ordering::Relaxed) {
            return self.abort(TR_GET_REQ);
        }
        let max = self.buffer_size.saturating_sub(27).max(1);
        let chunk: Vec<u8> = match &mut self.local {
            Local::Reader(q) if !self.eof => {
                let n = max.min(q.len());
                q.drain(..n).collect()
            }
            _ => Vec::new(),
        };
        let out = if chunk.is_empty() {
            self.eof = true;
            let mut b = vec![(TR_GET_REQ >> 8) as u8, TR_ERROR_REPLY];
            put16(&mut b, TR_ERROR_HDR);
            put16(&mut b, TR_ERR_EOF);
            reply(&b)
        } else {
            let mut b = Vec::with_capacity(chunk.len() + 16);
            put16(&mut b, TR_GET_REPLY);
            put16(&mut b, TR_RECNUM_HDR);
            b.extend_from_slice(&self.recnum.to_be_bytes());
            self.recnum += 1;
            put16(&mut b, TR_NOT_COMPRESSED);
            b.push(TR_BEGIN_DATA);
            put16(&mut b, (chunk.len() + 5) as u16);
            b.extend_from_slice(&chunk);
            self.st().bytes += chunk.len() as u64;
            reply(&b)
        };
        self.saved_reply = Some(out.clone());
        out
    }
}

/// Query Reply DDM (Distributed Data Management, 0x95): anuncia o suporte DFT.
pub fn ddm_query_reply_payload(buffer_size: u16) -> Vec<u8> {
    let size = buffer_size.clamp(MIN_BUFFER_SIZE, MAX_BUFFER_SIZE);
    let mut v = vec![0x00, 0x00];
    v.extend_from_slice(&size.to_be_bytes()); // INLIM
    v.extend_from_slice(&size.to_be_bytes()); // OUTLIM
    v.extend_from_slice(&[0x01, 0x01]); // NSS, DDMSS
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tso_quotes() {
        assert_eq!(
            tso_quote_suggestion("inefe07.fontes.pgm107", "MEMBRO"),
            Some(("'INEFE07.FONTES.PGM107'".into(), "'INEFE07.FONTES.PGM107(MEMBRO)'".into()))
        );
        assert_eq!(tso_quote_suggestion("'INEFE07.FONTES.PGM107'", "M"), None);
        assert_eq!(tso_quote_suggestion("JCL(TESTE)", "M"), None);
        assert_eq!(tso_quote_suggestion("PROFILE EXEC A", "M"), None);
    }

    #[test]
    fn host_tables() {
        assert_eq!(ASC2FT[b'A' as usize], 0xC1);
        assert_eq!(ASC2FT[b'$' as usize], 0x5B);
        assert_eq!(FT2ASC[0xC1], b'A');
        assert_eq!(FT2ASC[0x5B], b'$');
        // Os caracteres imprimíveis fazem ida e volta
        for c in 0x20u8..0x7f {
            assert_eq!(FT2ASC[ASC2FT[c as usize] as usize], c);
        }
    }

    #[test]
    fn commands_for_each_host() {
        let mut r = TransferRequest { host_file: "'IBMUSER.TEST.DATA'".into(), ..Default::default() };
        assert_eq!(r.command(), "IND$FILE PUT 'IBMUSER.TEST.DATA' ASCII CRLF");
        r.recfm = RecordFormat::Fixed;
        r.lrecl = 80;
        r.blksize = 3120;
        r.units = SpaceUnits::Tracks;
        r.primary_space = 5;
        r.secondary_space = 2;
        assert_eq!(r.command(), "IND$FILE PUT 'IBMUSER.TEST.DATA' ASCII CRLF RECFM(F) LRECL(80) BLKSIZE(3120) SPACE(5,2) TRACKS");
        r.direction = Direction::Receive;
        assert_eq!(r.command(), "IND$FILE GET 'IBMUSER.TEST.DATA' ASCII CRLF");
        let cms = TransferRequest {
            host_file: "PROFILE EXEC A".into(),
            host_type: HostType::Vm,
            recfm: RecordFormat::Variable,
            lrecl: 255,
            ..Default::default()
        };
        assert_eq!(cms.command(), "IND$FILE PUT PROFILE EXEC A (ASCII CRLF RECFM V LRECL 255");
        let cics = TransferRequest { host_file: "DADOS".into(), host_type: HostType::Cics, ascii: false, ..Default::default() };
        assert_eq!(cics.command(), "IND$FILE PUT DADOS (BINARY NOCRLF");
    }

    #[test]
    fn text_conversion_round_trip_with_accents() {
        let req = TransferRequest::default();
        let up = prepare_upload("Olá João\nçã€\n".as_bytes(), &req, CodePage::Cp1140);
        assert!(up.windows(2).filter(|w| w == b"\r\n").count() == 2);
        let mut down_req = req.clone();
        down_req.direction = Direction::Receive;
        let mut with_eof = up.clone();
        with_eof.push(0x1a);
        let back = convert_download(&with_eof, &down_req, CodePage::Cp1140);
        let expected = if cfg!(windows) { "Olá João\r\nçã€\r\n" } else { "Olá João\nçã€\n" };
        assert_eq!(String::from_utf8(back).unwrap(), expected);
    }
}
