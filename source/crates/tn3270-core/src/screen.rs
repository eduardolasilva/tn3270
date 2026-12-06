//! Buffer de apresentação 3270: campos, atributos, edição e navegação do operador.

use crate::consts::aid;
use crate::ebcdic::{self, CodePage};
use crate::snapshot::ScreenSnapshot;
use serde::{Deserialize, Serialize};

/// Modelos IBM 3278/3279.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScreenModel {
    #[default]
    Model2,
    Model3,
    Model4,
    Model5,
}

impl ScreenModel {
    pub const ALL: [ScreenModel; 4] = [ScreenModel::Model2, ScreenModel::Model3, ScreenModel::Model4, ScreenModel::Model5];

    pub fn number(self) -> u8 {
        match self {
            ScreenModel::Model2 => 2,
            ScreenModel::Model3 => 3,
            ScreenModel::Model4 => 4,
            ScreenModel::Model5 => 5,
        }
    }

    pub fn from_number(n: u8) -> Option<ScreenModel> {
        Self::ALL.into_iter().find(|m| m.number() == n)
    }

    /// (linhas, colunas) do tamanho alternativo.
    pub fn dimensions(self) -> (usize, usize) {
        match self {
            ScreenModel::Model2 => (24, 80),
            ScreenModel::Model3 => (32, 80),
            ScreenModel::Model4 => (43, 80),
            ScreenModel::Model5 => (27, 132),
        }
    }

    pub fn label(self) -> String {
        let (r, c) = self.dimensions();
        format!("Model {} – {r}×{c}", self.number())
    }
}

/// Inibição de teclado (indicadores "X" da OIA).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardLock {
    Unlocked,
    NotConnected,
    SystemWait,
    OperatorProtected,
    OperatorNumeric,
    OperatorOverflow,
}

impl KeyboardLock {
    pub fn indicator(self) -> &'static str {
        match self {
            KeyboardLock::Unlocked => "",
            KeyboardLock::NotConnected => "X ?",
            KeyboardLock::SystemWait => "X SYSTEM",
            KeyboardLock::OperatorProtected => "X PROT",
            KeyboardLock::OperatorNumeric => "X NUM",
            KeyboardLock::OperatorOverflow => "X OVERFLOW",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputResult {
    Accepted,
    Locked,
    Protected,
    NumericOnly,
    Overflow,
    Unmappable,
}

/// Bits do atributo de campo.
pub mod fa {
    pub const PROTECTED: u8 = 0x20;
    pub const NUMERIC: u8 = 0x10;
    pub const DISPLAY_MASK: u8 = 0x0C;
    pub const INTENSIFIED: u8 = 0x08;
    pub const NON_DISPLAY: u8 = 0x0C;
    pub const MODIFIED: u8 = 0x01;

    pub fn is_protected(a: u8) -> bool {
        a & PROTECTED != 0
    }
    pub fn is_numeric(a: u8) -> bool {
        a & NUMERIC != 0
    }
    pub fn is_autoskip(a: u8) -> bool {
        is_protected(a) && is_numeric(a)
    }
    pub fn is_intensified(a: u8) -> bool {
        a & DISPLAY_MASK == INTENSIFIED
    }
    pub fn is_non_display(a: u8) -> bool {
        a & DISPLAY_MASK == NON_DISPLAY
    }
    pub fn is_modified(a: u8) -> bool {
        a & MODIFIED != 0
    }
}

/// Posição do buffer: dado EBCDIC (0 = nulo) ou atributo de campo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenCell {
    pub data: u8,
    pub is_fa: bool,
    pub attr: u8,
    pub fg: u8,
    pub hl: u8,
    pub ge: bool,
}

pub const DEFAULT_ROWS: usize = 24;
pub const DEFAULT_COLUMNS: usize = 80;

#[derive(Clone, Debug)]
pub struct ScreenBuffer {
    cells: Vec<ScreenCell>,
    cursor: usize,
    pub model: ScreenModel,
    pub code_page: CodePage,
    alt_rows: usize,
    alt_cols: usize,
    rows: usize,
    cols: usize,
    is_alternate: bool,
    pub insert_mode: bool,
    pub keyboard_lock: KeyboardLock,
    pub last_aid: u8,
    /// true = 3270 estrito (erro de operador bloqueia o teclado até Reset).
    pub lock_on_operator_error: bool,
    /// Último salto automático ao escrever: (posição escrita, novo cursor). Permite ao Backspace
    /// apagar o último caractere de um campo cheio depois de o cursor ter saltado para o campo seguinte.
    autoskip: Option<(usize, usize)>,
}

impl ScreenBuffer {
    pub fn new(model: ScreenModel, code_page: CodePage) -> Self {
        let (alt_rows, alt_cols) = model.dimensions();
        let mut s = ScreenBuffer {
            cells: Vec::new(),
            cursor: 0,
            model,
            code_page,
            alt_rows,
            alt_cols,
            rows: DEFAULT_ROWS,
            cols: DEFAULT_COLUMNS,
            is_alternate: false,
            insert_mode: false,
            keyboard_lock: KeyboardLock::Unlocked,
            last_aid: aid::NO_AID,
            lock_on_operator_error: true,
            autoskip: None,
        };
        s.erase_all(false);
        s
    }

    // ------------------------------------------------------------------ básicos

    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn size(&self) -> usize {
        self.rows * self.cols
    }
    pub fn alternate_rows(&self) -> usize {
        self.alt_rows
    }
    pub fn alternate_cols(&self) -> usize {
        self.alt_cols
    }
    pub fn is_alternate_size(&self) -> bool {
        self.is_alternate
    }
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    pub fn set_cursor_address(&mut self, address: isize) {
        self.cursor = self.norm(address);
    }
    pub fn cursor_row(&self) -> usize {
        self.cursor / self.cols
    }
    pub fn cursor_col(&self) -> usize {
        self.cursor % self.cols
    }
    pub fn is_keyboard_locked(&self) -> bool {
        self.keyboard_lock != KeyboardLock::Unlocked
    }

    pub fn norm(&self, address: isize) -> usize {
        let size = self.size() as isize;
        if size == 0 {
            0
        } else {
            address.rem_euclid(size) as usize
        }
    }

    fn next(&self, a: usize) -> usize {
        if a + 1 >= self.size() {
            0
        } else {
            a + 1
        }
    }

    fn prev(&self, a: usize) -> usize {
        if a == 0 {
            self.size() - 1
        } else {
            a - 1
        }
    }

    pub fn cell(&self, address: usize) -> ScreenCell {
        self.cells[address % self.size()]
    }

    pub(crate) fn cell_mut(&mut self, address: usize) -> &mut ScreenCell {
        let size = self.size();
        &mut self.cells[address % size]
    }

    pub fn is_fa(&self, address: usize) -> bool {
        self.cells[address % self.size()].is_fa
    }

    pub fn is_formatted(&self) -> bool {
        self.cells.iter().any(|c| c.is_fa)
    }

    /// Apaga o buffer e define o tamanho: 24×80 ou o alternativo do modelo.
    pub fn erase_all(&mut self, alternate: bool) {
        self.is_alternate = alternate;
        self.rows = if alternate { self.alt_rows } else { DEFAULT_ROWS };
        self.cols = if alternate { self.alt_cols } else { DEFAULT_COLUMNS };
        self.cells.clear();
        self.cells.resize(self.rows * self.cols, ScreenCell::default());
        self.cursor = 0;
    }

    /// Tolerância a hosts com ecrã maior do que o modelo configurado (comum em Hercules/ADCD):
    /// com as mesmas colunas, cresce para o tamanho alternativo, ou para 32×80 / 43×80.
    pub(crate) fn try_grow_for_address(&mut self, address: usize) -> bool {
        let rows = if self.alt_cols == self.cols && self.alt_rows > self.rows && address < self.alt_rows * self.alt_cols {
            self.alt_rows
        } else if self.cols == 80 && self.rows < 32 && address < 32 * 80 {
            32
        } else if self.cols == 80 && self.rows < 43 && address < 43 * 80 {
            43
        } else {
            return false;
        };
        self.cells.resize(rows * self.cols, ScreenCell::default());
        self.rows = rows;
        self.is_alternate = rows == self.alt_rows && self.cols == self.alt_cols;
        true
    }

    /// Endereço do atributo que governa a posição (`None` em ecrã não formatado).
    pub fn find_field_attribute(&self, address: usize) -> Option<usize> {
        let size = self.size();
        let mut p = address % size;
        for _ in 0..size {
            if self.cells[p].is_fa {
                return Some(p);
            }
            p = self.prev(p);
        }
        None
    }

    pub fn is_protected(&self, address: usize) -> bool {
        let a = address % self.size();
        match self.find_field_attribute(a) {
            None => false,
            Some(f) => f == a || fa::is_protected(self.cells[f].attr),
        }
    }

    /// Para cada posição, o atributo que a governa. O(n).
    pub fn build_field_map(&self) -> Vec<Option<usize>> {
        let size = self.size();
        let mut last = (0..size).rev().find(|&i| self.cells[i].is_fa);
        let mut map = Vec::with_capacity(size);
        for i in 0..size {
            if self.cells[i].is_fa {
                last = Some(i);
            }
            map.push(last);
        }
        map
    }

    pub fn set_field_attribute(&mut self, address: usize, attribute: u8, fg: u8, hl: u8) {
        *self.cell_mut(address) = ScreenCell { is_fa: true, attr: attribute & 0x3F, fg, hl, ..Default::default() };
    }

    pub(crate) fn set_data(&mut self, address: usize, data: u8, fg: u8, hl: u8, ge: bool) {
        *self.cell_mut(address) = ScreenCell { data, fg, hl, ge, ..Default::default() };
    }

    pub fn reset_all_modified_tags(&mut self) {
        for c in self.cells.iter_mut().filter(|c| c.is_fa) {
            c.attr &= !fa::MODIFIED;
        }
    }

    fn clear_unprotected_fields(&mut self) {
        let map = self.build_field_map();
        for (i, field) in map.iter().enumerate() {
            if self.cells[i].is_fa {
                if !fa::is_protected(self.cells[i].attr) {
                    self.cells[i].attr &= !fa::MODIFIED;
                }
                continue;
            }
            if let Some(f) = *field {
                if !fa::is_protected(self.cells[f].attr) {
                    self.cells[i] = ScreenCell::default();
                }
            }
        }
    }

    /// Comando EAU.
    pub fn erase_all_unprotected(&mut self) {
        if !self.is_formatted() {
            self.cells.fill(ScreenCell::default());
            self.cursor = 0;
        } else {
            self.clear_unprotected_fields();
            self.cursor = self.find_next_unprotected_field(self.size() - 1);
        }
        self.keyboard_lock = KeyboardLock::Unlocked;
        self.last_aid = aid::NO_AID;
    }

    fn field_end(&self, address: usize) -> usize {
        let mut p = address % self.size();
        for _ in 0..self.size() {
            let n = self.next(p);
            if self.cells[n].is_fa {
                return p;
            }
            p = n;
        }
        p
    }

    fn row_end(&self, address: usize) -> usize {
        (address % self.size()) / self.cols * self.cols + self.cols - 1
    }

    // ------------------------------------------------------------------ navegação

    /// Primeira posição do próximo campo desprotegido a partir de `from` (inclusive); 0 se não houver.
    pub fn find_next_unprotected_field(&self, from: usize) -> usize {
        let start = from % self.size();
        let mut b = start;
        loop {
            let n = self.next(b);
            if self.cells[b].is_fa && !fa::is_protected(self.cells[b].attr) && !self.cells[n].is_fa {
                return n;
            }
            b = n;
            if b == start {
                return 0;
            }
        }
    }

    /// Prepara o campo de entrada atual para receber um comando (como o `kybd_prime` do x3270):
    /// move o cursor para o início do campo (ou do próximo campo desprotegido), apaga-o e
    /// devolve o seu comprimento. `None` = teclado bloqueado ou nenhum campo de entrada.
    pub fn prime_input_field(&mut self) -> Option<usize> {
        if self.keyboard_lock != KeyboardLock::Unlocked {
            return None;
        }
        let size = self.size();
        if !self.is_formatted() {
            // Ecrã sem campos: usa os nulos/espaços a partir do cursor
            let mut len = 0;
            let mut b = self.cursor;
            while matches!(self.cells[b].data, 0x00 | 0x40) {
                len += 1;
                b = self.next(b);
                if b == self.cursor {
                    break;
                }
            }
            return (len > 1).then_some(len - 1);
        }
        let start = match self.find_field_attribute(self.cursor) {
            Some(f) if f != self.cursor && !fa::is_protected(self.cells[f].attr) && !self.cells[self.cursor].is_fa => self.next(f),
            _ => {
                let n = self.find_next_unprotected_field(self.cursor);
                if n == 0 && !self.is_editable_position(0) {
                    return None;
                }
                n
            }
        };
        self.cursor = start;
        let mut len = 0;
        let mut b = start;
        while !self.cells[b].is_fa && len < size {
            self.cells[b].data = 0;
            self.cells[b].ge = false;
            len += 1;
            b = self.next(b);
        }
        Some(len)
    }

    pub fn tab(&mut self) {
        self.cursor = if self.is_formatted() { self.find_next_unprotected_field(self.cursor) } else { 0 };
    }

    pub fn back_tab(&mut self) {
        if !self.is_formatted() {
            self.cursor = 0;
            return;
        }
        let mut b = self.prev(self.cursor);
        if self.cells[b].is_fa {
            b = self.prev(b);
        }
        let start = b;
        loop {
            let n = self.next(b);
            if self.cells[b].is_fa && !fa::is_protected(self.cells[b].attr) && !self.cells[n].is_fa {
                break;
            }
            b = self.prev(b);
            if b == start {
                self.cursor = 0;
                return;
            }
        }
        self.cursor = self.next(b);
    }

    pub fn home(&mut self) {
        self.cursor = if self.is_formatted() { self.find_next_unprotected_field(self.size() - 1) } else { 0 };
    }

    pub fn new_line(&mut self) {
        let b = (self.cursor + self.cols) % self.size() / self.cols * self.cols;
        if !self.is_formatted() {
            self.cursor = b;
            return;
        }
        let f = self.find_field_attribute(b).unwrap_or(b);
        self.cursor = if f != b && !fa::is_protected(self.cells[f].attr) { b } else { self.find_next_unprotected_field(b) };
    }

    pub fn move_cursor(&mut self, d_rows: isize, d_cols: isize) {
        self.cursor = self.norm(self.cursor as isize + d_rows * self.cols as isize + d_cols);
    }

    pub fn set_cursor(&mut self, row: usize, col: usize) {
        self.cursor = row.min(self.rows - 1) * self.cols + col.min(self.cols - 1);
    }

    /// Tecla End: após o último caractere não nulo do campo.
    pub fn field_end_key(&mut self) {
        let Some(f) = self.find_field_attribute(self.cursor) else { return };
        if f == self.cursor || fa::is_protected(self.cells[f].attr) {
            return;
        }
        let start = self.next(f);
        let end = self.field_end(start);
        let mut last = None;
        let mut p = start;
        loop {
            if self.cells[p].data != 0 {
                last = Some(p);
            }
            if p == end {
                break;
            }
            p = self.next(p);
        }
        self.cursor = match last {
            None => start,
            Some(l) if l == end => end,
            Some(l) => self.next(l),
        };
    }

    pub fn toggle_insert_mode(&mut self) {
        self.insert_mode = !self.insert_mode;
    }

    /// Reset: limpa erros de operador/espera e o modo de inserção.
    pub fn reset_keyboard(&mut self) {
        if self.keyboard_lock != KeyboardLock::NotConnected {
            self.keyboard_lock = KeyboardLock::Unlocked;
        }
        self.insert_mode = false;
    }

    // ------------------------------------------------------------------ edição

    pub fn is_numeric_character(ch: char) -> bool {
        ch.is_ascii_digit() || ch == '.' || ch == '-'
    }

    fn operator_error(&mut self, lock: KeyboardLock, result: InputResult) -> InputResult {
        if self.lock_on_operator_error {
            self.keyboard_lock = lock;
        }
        result
    }

    pub fn type_character(&mut self, ch: char) -> InputResult {
        if self.keyboard_lock != KeyboardLock::Unlocked {
            return InputResult::Locked;
        }
        let Some(value) = ebcdic::from_unicode(ch, self.code_page) else {
            return InputResult::Unmappable;
        };
        let addr = self.cursor;
        let field = self.find_field_attribute(addr);
        if let Some(f) = field {
            let attr = self.cells[f].attr;
            if f == addr || fa::is_protected(attr) {
                return self.operator_error(KeyboardLock::OperatorProtected, InputResult::Protected);
            }
            if fa::is_numeric(attr) && !Self::is_numeric_character(ch) {
                return self.operator_error(KeyboardLock::OperatorNumeric, InputResult::NumericOnly);
            }
        }

        if self.insert_mode {
            let end = if field.is_some() { self.field_end(addr) } else { self.row_end(addr) };
            if !matches!(self.cells[end].data, 0x00 | 0x40) {
                return self.operator_error(KeyboardLock::OperatorOverflow, InputResult::Overflow);
            }
            let mut p = end;
            while p != addr {
                let q = self.prev(p);
                self.cells[p] = self.cells[q];
                p = q;
            }
        }

        let cell = &mut self.cells[addr];
        cell.data = value;
        cell.ge = false;
        if let Some(f) = field {
            self.cells[f].attr |= fa::MODIFIED;
        }

        let mut next = self.next(addr);
        self.autoskip = None;
        if field.is_some() && self.cells[next].is_fa {
            next = self.find_next_unprotected_field(next);
            self.autoskip = Some((addr, next));
        }
        self.cursor = next;
        InputResult::Accepted
    }

    /// Posição editável (campo desprotegido, fora de atributos)?
    fn is_editable_position(&self, addr: usize) -> bool {
        if self.cells[addr].is_fa {
            return false;
        }
        match self.find_field_attribute(addr) {
            Some(f) => f != addr && !fa::is_protected(self.cells[f].attr),
            None => true,
        }
    }

    fn check_editable(&mut self) -> Result<Option<usize>, InputResult> {
        if self.keyboard_lock != KeyboardLock::Unlocked {
            return Err(InputResult::Locked);
        }
        let f = self.find_field_attribute(self.cursor);
        if let Some(f) = f {
            if f == self.cursor || fa::is_protected(self.cells[f].attr) {
                return Err(self.operator_error(KeyboardLock::OperatorProtected, InputResult::Protected));
            }
        }
        Ok(f)
    }

    /// Delete: remove o caractere no cursor e desloca o resto do campo.
    pub fn delete_character(&mut self) -> InputResult {
        let field = match self.check_editable() {
            Ok(f) => f,
            Err(r) => return r,
        };
        let addr = self.cursor;
        let end = if field.is_some() { self.field_end(addr) } else { self.row_end(addr) };
        let mut p = addr;
        while p != end {
            let n = self.next(p);
            self.cells[p] = self.cells[n];
            p = n;
        }
        self.cells[end] = ScreenCell::default();
        if let Some(f) = field {
            self.cells[f].attr |= fa::MODIFIED;
        }
        InputResult::Accepted
    }

    /// Backspace (Erase): recua uma posição dentro do campo e apaga.
    ///
    /// Além do caso normal, apaga o caractere à esquerda quando:
    /// - o campo ficou cheio e o cursor saltou para o campo seguinte (salto automático);
    /// - o cursor está no atributo logo a seguir a um campo (p.ex. depois de End num campo cheio).
    pub fn erase_backward(&mut self) -> InputResult {
        if self.keyboard_lock != KeyboardLock::Unlocked {
            return InputResult::Locked;
        }
        let autoskip = self.autoskip.take();
        if let Some((from, to)) = autoskip {
            if to == self.cursor && from != to && self.is_editable_position(from) {
                self.cursor = from;
                return self.delete_character();
            }
        }
        // Cursor sobre um atributo (ou zona protegida) logo a seguir a um campo editável
        if !self.is_editable_position(self.cursor) {
            let p = self.prev(self.cursor);
            if self.cells[self.cursor].is_fa && self.is_editable_position(p) {
                self.cursor = p;
                return self.delete_character();
            }
        }
        let field = match self.check_editable() {
            Ok(f) => f,
            Err(r) => return r,
        };
        match field {
            Some(f) if self.next(f) == self.cursor => return InputResult::Accepted,
            None if self.cursor == 0 => return InputResult::Accepted,
            _ => {}
        }
        self.cursor = self.prev(self.cursor);
        self.delete_character()
    }

    /// Erase EOF.
    pub fn erase_to_end_of_field(&mut self) -> InputResult {
        let field = match self.check_editable() {
            Ok(f) => f,
            Err(r) => return r,
        };
        let end = if field.is_some() { self.field_end(self.cursor) } else { self.size() - 1 };
        let mut p = self.cursor;
        loop {
            self.cells[p] = ScreenCell::default();
            if p == end {
                break;
            }
            p = self.next(p);
        }
        if let Some(f) = field {
            self.cells[f].attr |= fa::MODIFIED;
        }
        InputResult::Accepted
    }

    /// Erase Input: limpa todos os campos desprotegidos.
    pub fn erase_input(&mut self) -> InputResult {
        if self.keyboard_lock != KeyboardLock::Unlocked {
            return InputResult::Locked;
        }
        if !self.is_formatted() {
            self.cells.fill(ScreenCell::default());
            self.cursor = 0;
        } else {
            self.clear_unprotected_fields();
            self.cursor = self.find_next_unprotected_field(self.size() - 1);
        }
        InputResult::Accepted
    }

    /// Field Exit (convenção 5250/PC): Erase EOF + Tab.
    pub fn field_exit(&mut self) -> InputResult {
        let r = self.erase_to_end_of_field();
        if r == InputResult::Accepted {
            self.tab();
        }
        r
    }

    // ------------------------------------------------------------------ texto

    pub fn display_char(&self, address: usize) -> char {
        let c = self.cell(address);
        if c.is_fa {
            return ' ';
        }
        match ebcdic::to_unicode(c.data, self.code_page) {
            '\0' => ' ',
            ch => ch,
        }
    }

    /// Texto do ecrã (campos não visíveis em branco).
    pub fn dump_text(&self) -> String {
        let map = self.build_field_map();
        let mut out = String::with_capacity(self.size() + self.rows);
        for r in 0..self.rows {
            let mut line = String::with_capacity(self.cols);
            for c in 0..self.cols {
                let a = r * self.cols + c;
                let hidden = map[a].is_some_and(|f| fa::is_non_display(self.cells[f].attr));
                line.push(if hidden { ' ' } else { self.display_char(a) });
            }
            out.push_str(line.trim_end());
            if r + 1 < self.rows {
                out.push('\n');
            }
        }
        out
    }

    pub(crate) fn raw_cells(&self) -> &[ScreenCell] {
        &self.cells
    }

    pub fn snapshot(&self) -> ScreenSnapshot {
        ScreenSnapshot::create(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formatted() -> ScreenBuffer {
        let mut s = ScreenBuffer::new(ScreenModel::Model2, CodePage::Cp037);
        s.set_field_attribute(0, 0x20, 0, 0);
        s.set_field_attribute(10, 0x00, 0, 0);
        s.set_field_attribute(20, 0x20, 0, 0);
        s.set_field_attribute(30, 0x10, 0, 0);
        s.set_field_attribute(40, 0x20, 0, 0);
        s
    }

    fn text(s: &ScreenBuffer, from: usize, len: usize) -> String {
        (from..from + len).map(|a| s.display_char(a)).collect()
    }

    #[test]
    fn protected_typing_locks_until_reset() {
        let mut s = formatted();
        s.set_cursor_address(2);
        assert_eq!(s.type_character('X'), InputResult::Protected);
        assert_eq!(s.keyboard_lock, KeyboardLock::OperatorProtected);
        assert_eq!(s.type_character('X'), InputResult::Locked);
        s.reset_keyboard();
        assert!(!s.is_keyboard_locked());
    }

    #[test]
    fn non_strict_mode_does_not_lock() {
        let mut s = formatted();
        s.lock_on_operator_error = false;
        s.set_cursor_address(2);
        assert_eq!(s.type_character('X'), InputResult::Protected);
        assert!(!s.is_keyboard_locked());
    }

    #[test]
    fn tab_and_backtab() {
        let mut s = formatted();
        s.set_cursor_address(2);
        s.tab();
        assert_eq!(s.cursor(), 11);
        s.set_cursor_address(13);
        s.tab();
        assert_eq!(s.cursor(), 31);
        s.tab();
        assert_eq!(s.cursor(), 11);
        s.set_cursor_address(35);
        s.back_tab();
        assert_eq!(s.cursor(), 31);
        s.back_tab();
        assert_eq!(s.cursor(), 11);
    }

    #[test]
    fn numeric_field() {
        let mut s = formatted();
        s.set_cursor_address(31);
        assert_eq!(s.type_character('A'), InputResult::NumericOnly);
        s.reset_keyboard();
        assert_eq!(s.type_character('7'), InputResult::Accepted);
    }

    #[test]
    fn mdt_and_autoskip() {
        let mut s = formatted();
        s.set_cursor_address(19);
        s.type_character('Z');
        assert!(fa::is_modified(s.cell(10).attr));
        assert_eq!(s.cursor(), 31);
    }

    #[test]
    fn insert_mode_and_overflow() {
        let mut s = formatted();
        s.set_cursor_address(11);
        for ch in "BCD".chars() {
            s.type_character(ch);
        }
        s.set_cursor_address(11);
        s.insert_mode = true;
        s.type_character('A');
        assert_eq!(text(&s, 11, 4), "ABCD");
        s.set_cursor_address(11);
        for ch in "12345".chars() {
            s.type_character(ch);
        }
        assert_eq!(s.type_character('X'), InputResult::Overflow);
    }

    #[test]
    fn delete_and_backspace() {
        let mut s = formatted();
        s.set_cursor_address(11);
        for ch in "ABCD".chars() {
            s.type_character(ch);
        }
        s.set_cursor_address(12);
        s.delete_character();
        assert_eq!(text(&s, 11, 3), "ACD");
        s.set_cursor_address(12);
        s.erase_backward();
        assert_eq!(s.cursor(), 11);
        assert_eq!(text(&s, 11, 2), "CD");
    }

    #[test]
    fn backspace_after_autoskip_and_on_attribute() {
        let mut s = formatted();
        s.lock_on_operator_error = false;
        s.set_cursor_address(11);
        for ch in "123456789".chars() {
            s.type_character(ch);
        }
        // Campo 11..=19 cheio: o cursor saltou para o campo seguinte (31)
        assert_eq!(s.cursor(), 31);
        assert_eq!(s.erase_backward(), InputResult::Accepted);
        assert_eq!(s.cursor(), 19);
        assert_eq!(text(&s, 11, 9), "12345678 ");
        assert_eq!(s.erase_backward(), InputResult::Accepted);
        assert_eq!(text(&s, 11, 9), "1234567  ");
        // Cursor no atributo a seguir ao campo
        s.set_cursor_address(20);
        assert_eq!(s.erase_backward(), InputResult::Accepted);
        assert_eq!(s.cursor(), 19);
        // Início de campo sem salto automático: não apaga o campo anterior
        s.set_cursor_address(31);
        assert_eq!(s.erase_backward(), InputResult::Accepted);
        assert_eq!(s.cursor(), 31);
        assert_eq!(text(&s, 11, 7), "1234567");
    }

    #[test]
    fn erase_eof_and_erase_input() {
        let mut s = formatted();
        s.set_cursor_address(11);
        for ch in "ABCD".chars() {
            s.type_character(ch);
        }
        s.set_cursor_address(13);
        s.erase_to_end_of_field();
        assert_eq!(s.cell(13).data, 0);
        assert_eq!(s.display_char(12), 'B');
        s.erase_input();
        assert_eq!(s.cell(11).data, 0);
        assert!(!fa::is_modified(s.cell(10).attr));
        assert_eq!(s.cursor(), 11);
    }

    #[test]
    fn unmappable_is_rejected_without_lock() {
        let mut s = ScreenBuffer::new(ScreenModel::Model2, CodePage::Cp037);
        assert_eq!(s.type_character('€'), InputResult::Unmappable);
        assert!(!s.is_keyboard_locked());
    }
}
