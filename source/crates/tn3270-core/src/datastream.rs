//! Interpretação do fluxo de dados 3270 vindo do host e construção das respostas.

use crate::address;
use crate::consts::{aid, color, commands, ext_attr, highlight, orders, sf, wcc};
use crate::ft::{self, Transfer};
use crate::screen::{fa, KeyboardLock, ScreenBuffer, ScreenCell, DEFAULT_COLUMNS, DEFAULT_ROWS};

const SUPPORTED_QUERY_REPLIES: [u8; 6] = [0x81, 0x86, 0x87, 0x88, 0x95, 0xA6];

/// Estado do processador (avisos, alarme). Opera sobre um [`ScreenBuffer`] passado em cada chamada.
#[derive(Default)]
pub struct DataStreamProcessor {
    /// Terminal a cores (3279) – afeta a Query Reply de cor.
    pub extended_color: bool,
    /// Pedido de alarme pelo WCC (o chamador limpa).
    pub alarm_pending: bool,
    /// Anomalias do fluxo de dados (o chamador limpa).
    pub warnings: Vec<String>,
    growth_reported: bool,
    /// Tamanho do bloco DFT anunciado na Query Reply DDM (0x95).
    pub dft_buffer_size: u16,
    /// O host pediu a Query Reply (logo sabe que o terminal suporta DFT/IND$FILE).
    pub queried: bool,
    /// Transferência IND$FILE em curso (ou a última, já terminada).
    pub transfer: Option<Transfer>,
}

impl std::fmt::Debug for DataStreamProcessor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataStreamProcessor").field("queried", &self.queried).field("transfer", &self.transfer.is_some()).finish()
    }
}

impl DataStreamProcessor {
    pub fn new(extended_color: bool) -> Self {
        DataStreamProcessor { extended_color, dft_buffer_size: ft::DEFAULT_BUFFER_SIZE, ..Default::default() }
    }

    /// Processa um registo (comando + dados). Devolve dados a enviar ao host, se houver.
    pub fn process_record(&mut self, s: &mut ScreenBuffer, record: &[u8]) -> Option<Vec<u8>> {
        let (&first, body) = record.split_first()?;
        match commands::normalize(first) {
            commands::WRITE => self.execute_write(s, body, false, false),
            commands::ERASE_WRITE => self.execute_write(s, body, true, false),
            commands::ERASE_WRITE_ALTERNATE => self.execute_write(s, body, true, true),
            commands::READ_BUFFER => return Some(self.build_read_buffer(s, s.last_aid)),
            commands::READ_MODIFIED | commands::READ_MODIFIED_ALL if s.last_aid == aid::STRUCTURED_FIELD => {
                // Durante um envio IND$FILE, o host pode pedir de novo o último bloco
                if let Some(saved) = self.transfer.as_ref().and_then(|t| t.saved_reply.clone()) {
                    return Some(saved);
                }
                return Some(self.build_read_modified(s, s.last_aid, commands::normalize(first) == commands::READ_MODIFIED_ALL, false));
            }
            commands::READ_MODIFIED => return Some(self.build_read_modified(s, s.last_aid, false, false)),
            commands::READ_MODIFIED_ALL => return Some(self.build_read_modified(s, s.last_aid, true, false)),
            commands::ERASE_ALL_UNPROTECTED => s.erase_all_unprotected(),
            commands::WRITE_STRUCTURED_FIELD => return self.process_structured_fields(s, body),
            _ => {}
        }
        if let Some(t) = self.transfer.as_mut() {
            t.note_keyboard(s.keyboard_lock == KeyboardLock::Unlocked);
        }
        None
    }

    fn execute_write(&mut self, s: &mut ScreenBuffer, body: &[u8], erase: bool, alternate: bool) {
        if erase {
            s.erase_all(alternate);
        }
        let Some((&w, orders)) = body.split_first() else { return };
        if !erase && w & wcc::RESET_MDT != 0 {
            s.reset_all_modified_tags();
        }
        self.apply_orders(s, orders);
        if w & wcc::ALARM != 0 {
            self.alarm_pending = true;
        }
        if w & wcc::KEYBOARD_RESTORE != 0 && s.keyboard_lock != KeyboardLock::NotConnected {
            s.keyboard_lock = KeyboardLock::Unlocked;
            s.last_aid = aid::NO_AID;
        }
    }

    fn valid_address(&mut self, s: &mut ScreenBuffer, address: usize, order: u8) -> bool {
        if address < s.size() {
            return true;
        }
        let old_rows = s.rows();
        if s.try_grow_for_address(address) {
            if !self.growth_reported {
                self.warnings.push(format!(
                    "Host addressed position {address} beyond {old_rows}x{}: screen enlarged to {}x{}. \
                     Choose a matching screen model in the connection profile.",
                    s.cols(),
                    s.rows(),
                    s.cols()
                ));
                self.growth_reported = true;
            }
            return true;
        }
        self.warnings.push(format!(
            "Invalid buffer address {address} in order 0x{order:02X} (buffer {}); data up to the next valid SBA ignored.",
            s.size()
        ));
        false
    }

    fn apply_orders(&mut self, s: &mut ScreenBuffer, d: &[u8]) {
        let mut addr = s.cursor(); // Write começa no endereço do cursor (EW já o pôs a 0)
        let (mut fg, mut hl) = (0u8, 0u8);
        let (mut last_cmd, mut last_zpt) = (true, false);
        let mut discarding = false;
        let mut i = 0usize;

        macro_rules! truncated {
            ($order:expr) => {{
                self.warnings.push(format!("Truncated order 0x{:02X} at offset {}; rest of write ignored.", $order, i + 1));
                return;
            }};
        }
        let inc = |s: &ScreenBuffer, a: usize| if a + 1 >= s.size() { 0 } else { a + 1 };

        while i < d.len() {
            let b = d[i];
            match b {
                orders::SET_BUFFER_ADDRESS => {
                    if i + 2 >= d.len() {
                        truncated!(b);
                    }
                    let target = address::decode(d[i + 1], d[i + 2]);
                    i += 3;
                    last_cmd = true;
                    discarding = !self.valid_address(s, target, b);
                    if !discarding {
                        addr = target;
                    }
                }
                orders::START_FIELD => {
                    if i + 1 >= d.len() {
                        truncated!(b);
                    }
                    if !discarding {
                        s.set_field_attribute(addr, d[i + 1], 0, 0);
                        addr = inc(s, addr);
                    }
                    i += 2;
                    last_cmd = true;
                }
                orders::START_FIELD_EXTENDED => {
                    if i + 1 >= d.len() {
                        truncated!(b);
                    }
                    let count = d[i + 1] as usize;
                    i += 2;
                    let (mut a, mut efg, mut ehl) = (0u8, 0u8, 0u8);
                    let mut p = 0;
                    while p < count && i + 1 < d.len() {
                        apply_extended(d[i], d[i + 1], &mut a, &mut efg, &mut ehl);
                        p += 1;
                        i += 2;
                    }
                    if !discarding {
                        s.set_field_attribute(addr, a, efg, ehl);
                        addr = inc(s, addr);
                    }
                    last_cmd = true;
                }
                orders::SET_ATTRIBUTE => {
                    if i + 2 >= d.len() {
                        truncated!(b);
                    }
                    match d[i + 1] {
                        ext_attr::ALL => {
                            fg = 0;
                            hl = 0;
                        }
                        ext_attr::HIGHLIGHTING => hl = d[i + 2],
                        ext_attr::FOREGROUND => fg = d[i + 2],
                        _ => {}
                    }
                    i += 3;
                    last_cmd = true;
                }
                orders::MODIFY_FIELD => {
                    if i + 1 >= d.len() {
                        truncated!(b);
                    }
                    let count = d[i + 1] as usize;
                    i += 2;
                    if discarding {
                        i += 2 * count;
                        continue;
                    }
                    let cell: ScreenCell = s.cell(addr);
                    let (mut a, mut efg, mut ehl) = (cell.attr, cell.fg, cell.hl);
                    let mut p = 0;
                    while p < count && i + 1 < d.len() {
                        apply_extended(d[i], d[i + 1], &mut a, &mut efg, &mut ehl);
                        p += 1;
                        i += 2;
                    }
                    if cell.is_fa {
                        let c = s.cell_mut(addr);
                        c.attr = a & 0x3F;
                        c.fg = efg;
                        c.hl = ehl;
                        addr = inc(s, addr);
                    }
                    last_cmd = true;
                }
                orders::INSERT_CURSOR => {
                    if !discarding {
                        s.set_cursor_address(addr as isize);
                    }
                    i += 1;
                    last_cmd = true;
                }
                orders::PROGRAM_TAB => {
                    i += 1;
                    if discarding {
                        continue;
                    }
                    let size = s.size();
                    if s.is_fa(addr) && !fa::is_protected(s.cell(addr).attr) {
                        addr = inc(s, addr);
                        last_zpt = false;
                        last_cmd = true;
                        continue;
                    }
                    let mut next = s.find_next_unprotected_field(addr);
                    if next < addr {
                        next = 0;
                    }
                    if !last_cmd || last_zpt {
                        // PT após texto: anula o resto do campo
                        let mut n = addr;
                        while n < size && (n < next || next == 0) && !s.is_fa(n) {
                            s.set_data(n, 0, 0, 0, false);
                            n += 1;
                        }
                        last_zpt = next == 0;
                    } else {
                        last_zpt = false;
                    }
                    addr = next;
                    last_cmd = true;
                }
                orders::REPEAT_TO_ADDRESS => {
                    if i + 3 >= d.len() {
                        truncated!(b);
                    }
                    let stop = address::decode(d[i + 1], d[i + 2]);
                    let mut ch = d[i + 3];
                    let mut ge = false;
                    i += 4;
                    if ch == orders::GRAPHIC_ESCAPE {
                        if i >= d.len() {
                            truncated!(b);
                        }
                        ch = d[i];
                        i += 1;
                        ge = true;
                    }
                    last_cmd = true;
                    if discarding {
                        continue;
                    }
                    if !self.valid_address(s, stop, b) {
                        discarding = true;
                        continue;
                    }
                    // stop == endereço atual => preenche o buffer inteiro
                    loop {
                        s.set_data(addr, ch, fg, hl, ge);
                        addr = inc(s, addr);
                        if addr == stop {
                            break;
                        }
                    }
                }
                orders::ERASE_UNPROTECTED_TO_ADDRESS => {
                    if i + 2 >= d.len() {
                        truncated!(b);
                    }
                    let stop = address::decode(d[i + 1], d[i + 2]);
                    i += 3;
                    last_cmd = true;
                    if discarding {
                        continue;
                    }
                    if !self.valid_address(s, stop, b) {
                        discarding = true;
                        continue;
                    }
                    let map = s.build_field_map();
                    loop {
                        let protected = map[addr].is_some_and(|f| f == addr || fa::is_protected(s.cell(f).attr));
                        if !protected {
                            s.set_data(addr, 0, 0, 0, false);
                        }
                        addr = inc(s, addr);
                        if addr == stop {
                            break;
                        }
                    }
                }
                orders::GRAPHIC_ESCAPE => {
                    if i + 1 >= d.len() {
                        truncated!(b);
                    }
                    if !discarding {
                        s.set_data(addr, d[i + 1], fg, hl, true);
                        addr = inc(s, addr);
                    }
                    i += 2;
                    last_cmd = false;
                }
                _ => {
                    if !discarding {
                        s.set_data(addr, b, fg, hl, false);
                        addr = inc(s, addr);
                    }
                    i += 1;
                    last_cmd = false;
                }
            }
        }
    }

    // ------------------------------------------------------------------ leituras (inbound)

    /// Read Modified: AID + cursor + campos com MDT (nulos suprimidos, espaços preservados).
    /// `mask_hidden` substitui o conteúdo de campos não visíveis por `*` (cópia para registos).
    pub fn build_read_modified(&self, s: &ScreenBuffer, aid_code: u8, all: bool, mask_hidden: bool) -> Vec<u8> {
        let mut o = Vec::with_capacity(256);
        let size = s.size();
        if aid_code == aid::SYSREQ {
            o.extend_from_slice(&[0x01, 0x5B, 0x61, 0x02]); // cabeçalho "test request"
        } else {
            o.push(aid_code);
            if !all && aid::is_short_read(aid_code) {
                return o;
            }
            push_address(&mut o, s.cursor(), size);
        }

        if s.is_formatted() {
            for f in 0..size {
                let attr_cell = s.cell(f);
                if !attr_cell.is_fa || !fa::is_modified(attr_cell.attr) {
                    continue;
                }
                let start = if f + 1 >= size { 0 } else { f + 1 };
                o.push(orders::SET_BUFFER_ADDRESS);
                push_address(&mut o, start, size);
                let hidden = mask_hidden && fa::is_non_display(attr_cell.attr);
                let mut p = start;
                while !s.is_fa(p) {
                    let mut c = s.cell(p);
                    if hidden && c.data != 0 {
                        c.data = 0x5C; // '*'
                    }
                    push_data(&mut o, c);
                    p = if p + 1 >= size { 0 } else { p + 1 };
                }
            }
        } else {
            for p in 0..size {
                push_data(&mut o, s.cell(p));
            }
        }
        o
    }

    /// Read Buffer: AID + cursor + buffer completo (atributos como SF).
    pub fn build_read_buffer(&self, s: &ScreenBuffer, aid_code: u8) -> Vec<u8> {
        let size = s.size();
        let mut o = Vec::with_capacity(size + 16);
        o.push(aid_code);
        push_address(&mut o, s.cursor(), size);
        for p in 0..size {
            let c = s.cell(p);
            if c.is_fa {
                o.push(orders::START_FIELD);
                o.push(address::encode_six_bits(c.attr));
            } else {
                if c.ge {
                    o.push(orders::GRAPHIC_ESCAPE);
                }
                o.push(c.data);
            }
        }
        o
    }

    // ------------------------------------------------------------------ structured fields

    fn process_structured_fields(&mut self, s: &mut ScreenBuffer, mut d: &[u8]) -> Option<Vec<u8>> {
        let mut reply = None;
        while d.len() >= 3 {
            let mut len = ((d[0] as usize) << 8) | d[1] as usize;
            if len == 0 {
                len = d.len();
            }
            if len < 3 || len > d.len() {
                break;
            }
            let id = d[2];
            let body = &d[3..len];
            match id {
                sf::READ_PARTITION => {
                    if matches!(body.get(1), Some(&sf::RP_QUERY) | Some(&sf::RP_QUERY_LIST)) {
                        self.queried = true;
                    }
                    if reply.is_none() {
                        reply = self.read_partition(s, body);
                    }
                }
                sf::TRANSFER_DATA => {
                    if let Some(t) = self.transfer.as_mut() {
                        if let Some(r) = t.handle_sf(&d[..len]) {
                            s.last_aid = aid::STRUCTURED_FIELD;
                            reply.get_or_insert(r);
                        }
                    }
                }
                sf::ERASE_RESET => s.erase_all(body.first().is_some_and(|f| f & 0x80 != 0)),
                sf::OUTBOUND_3270DS if body.len() >= 2 => {
                    let rest = &body[2..];
                    match commands::normalize(body[1]) {
                        commands::WRITE => self.execute_write(s, rest, false, false),
                        commands::ERASE_WRITE => self.execute_write(s, rest, true, false),
                        commands::ERASE_WRITE_ALTERNATE => self.execute_write(s, rest, true, true),
                        commands::ERASE_ALL_UNPROTECTED => s.erase_all_unprotected(),
                        _ => {}
                    }
                }
                _ => {} // SetReplyMode, ResetPartition: aceites
            }
            d = &d[len..];
        }
        reply
    }

    fn read_partition(&self, s: &ScreenBuffer, body: &[u8]) -> Option<Vec<u8>> {
        let (&partition, rest) = body.split_first()?;
        let (&kind, rest) = rest.split_first()?;
        match kind {
            sf::RP_QUERY => (partition == 0xFF).then(|| self.build_query_reply(s, None)),
            sf::RP_QUERY_LIST => {
                if partition != 0xFF {
                    return None;
                }
                match rest.split_first() {
                    Some((&0x80, _)) | None => Some(self.build_query_reply(s, None)),
                    Some((_, codes)) => Some(self.build_query_reply(s, Some(codes))),
                }
            }
            commands::READ_BUFFER => Some(self.build_read_buffer(s, s.last_aid)),
            commands::READ_MODIFIED => Some(self.build_read_modified(s, s.last_aid, false, false)),
            commands::READ_MODIFIED_ALL => Some(self.build_read_modified(s, s.last_aid, true, false)),
            _ => None,
        }
    }

    /// Query Reply (AID 0x88): Summary, Usable Area, Color, Highlighting, Reply Modes, Implicit Partition.
    pub fn build_query_reply(&self, s: &ScreenBuffer, requested: Option<&[u8]>) -> Vec<u8> {
        let mut o = vec![aid::STRUCTURED_FIELD];
        let mut summary = vec![0x80];
        summary.extend_from_slice(&SUPPORTED_QUERY_REPLIES);
        add_query_reply(&mut o, 0x80, &summary);
        for code in SUPPORTED_QUERY_REPLIES {
            if requested.is_some_and(|r| !r.contains(&code)) {
                continue;
            }
            add_query_reply(&mut o, code, &self.query_reply_payload(s, code));
        }
        o
    }

    fn query_reply_payload(&self, s: &ScreenBuffer, code: u8) -> Vec<u8> {
        let cols = s.alternate_cols();
        let rows = s.alternate_rows();
        match code {
            0x81 => {
                let size = cols * rows;
                vec![
                    0x01,
                    0x00, // endereçamento 12/14 bits
                    (cols >> 8) as u8,
                    cols as u8,
                    (rows >> 8) as u8,
                    rows as u8, //
                    0x01,       // unidades: mm
                    0x00,
                    0x01,
                    0x00,
                    0x01,
                    0x00,
                    0x01,
                    0x00,
                    0x01, // Xr, Yr
                    0x07,
                    0x0C, // AW, AH
                    (size >> 8) as u8,
                    size as u8,
                ]
            }
            0x86 => {
                let mut p = vec![0x00, 0x08, 0x00, color::GREEN];
                for c in color::BLUE..=color::WHITE {
                    p.push(c);
                    p.push(if self.extended_color { c } else { 0x00 });
                }
                p
            }
            0x87 => vec![
                0x05,
                0x00,
                highlight::NORMAL,
                highlight::BLINK,
                highlight::BLINK,
                highlight::REVERSE,
                highlight::REVERSE,
                highlight::UNDERSCORE,
                highlight::UNDERSCORE,
                highlight::INTENSIFY,
                highlight::INTENSIFY,
            ],
            0x88 => vec![0x00, 0x01, 0x02],
            0x95 => ft::ddm_query_reply_payload(self.dft_buffer_size),
            0xA6 => vec![
                0x00,
                0x00,
                0x0B,
                0x01,
                0x00,
                0x00,
                DEFAULT_COLUMNS as u8,
                0x00,
                DEFAULT_ROWS as u8,
                (cols >> 8) as u8,
                cols as u8,
                (rows >> 8) as u8,
                rows as u8,
            ],
            _ => Vec::new(),
        }
    }
}

fn apply_extended(kind: u8, value: u8, a: &mut u8, fg: &mut u8, hl: &mut u8) {
    match kind {
        ext_attr::FIELD_ATTRIBUTE => *a = value,
        ext_attr::HIGHLIGHTING => *hl = value,
        ext_attr::FOREGROUND => *fg = value,
        _ => {}
    }
}

fn push_address(o: &mut Vec<u8>, address: usize, size: usize) {
    let (b1, b2) = address::encode(address, size);
    o.push(b1);
    o.push(b2);
}

fn push_data(o: &mut Vec<u8>, c: ScreenCell) {
    if c.data == 0 {
        return; // nulos não são transmitidos (espaços sim)
    }
    if c.ge {
        o.push(orders::GRAPHIC_ESCAPE);
    }
    o.push(c.data);
}

fn add_query_reply(o: &mut Vec<u8>, code: u8, payload: &[u8]) {
    let len = payload.len() + 4;
    o.push((len >> 8) as u8);
    o.push(len as u8);
    o.push(sf::QUERY_REPLY);
    o.push(code);
    o.extend_from_slice(payload);
}
