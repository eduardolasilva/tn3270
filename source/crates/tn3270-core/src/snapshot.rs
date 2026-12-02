//! Cópia imutável do ecrã, pronta a desenhar (cores e realce já resolvidos).

use crate::consts::{color, highlight};
use crate::ebcdic;
use crate::screen::{fa, KeyboardLock, ScreenBuffer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayCell {
    pub ch: char,
    /// Cor 3279 efetiva (0xF1–0xF7).
    pub color: u8,
    /// Realce efetivo (0 = normal, 0xF1 intermitente, 0xF2 inverso, 0xF4 sublinhado).
    pub highlight: u8,
    pub is_input: bool,
    pub is_fa: bool,
    pub intensified: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug)]
pub struct ScreenSnapshot {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<DisplayCell>,
    pub cursor: usize,
    pub insert_mode: bool,
    pub keyboard_lock: KeyboardLock,
    pub formatted: bool,
}

impl ScreenSnapshot {
    pub(crate) fn create(screen: &ScreenBuffer) -> Self {
        let raw = screen.raw_cells();
        let map = screen.build_field_map();
        let formatted = map.first().is_some_and(|m| m.is_some());
        let mut cells = Vec::with_capacity(raw.len());

        for (i, c) in raw.iter().enumerate() {
            let field = map[i].map(|f| raw[f]);
            let attr = field.map(|f| f.attr).unwrap_or(0);
            let prot = field.is_some() && fa::is_protected(attr);
            let mut intens = field.is_some() && fa::is_intensified(attr);
            let hidden = field.is_some() && fa::is_non_display(attr);
            let field_fg = field.map(|f| f.fg).unwrap_or(0);
            let field_hl = field.map(|f| f.hl).unwrap_or(0);

            let mut col = if c.fg != 0 {
                c.fg
            } else if field_fg != 0 {
                field_fg
            } else {
                base_color(field.is_some(), prot, intens)
            };
            if col == color::NEUTRAL || !(color::BLUE..=color::WHITE).contains(&col) {
                col = if col == color::NEUTRAL { color::WHITE } else { base_color(field.is_some(), prot, intens) };
            }
            let mut hl = if c.hl != 0 { c.hl } else { field_hl };
            if hl == highlight::NORMAL {
                hl = highlight::DEFAULT;
            }
            if hl == highlight::INTENSIFY {
                intens = true;
                hl = highlight::DEFAULT;
            }

            if c.is_fa {
                cells.push(DisplayCell {
                    ch: ' ',
                    color: col,
                    highlight: 0,
                    is_input: false,
                    is_fa: true,
                    intensified: intens,
                    hidden: true,
                });
                continue;
            }
            let ch = match ebcdic::to_unicode(c.data, screen.code_page) {
                '\0' => ' ',
                ch => ch,
            };
            cells.push(DisplayCell {
                ch,
                color: col,
                highlight: hl,
                is_input: field.is_some() && !prot,
                is_fa: false,
                intensified: intens,
                hidden,
            });
        }

        ScreenSnapshot {
            rows: screen.rows(),
            cols: screen.cols(),
            cells,
            cursor: screen.cursor(),
            insert_mode: screen.insert_mode,
            keyboard_lock: screen.keyboard_lock,
            formatted,
        }
    }

    pub fn cursor_row(&self) -> usize {
        self.cursor / self.cols.max(1)
    }

    pub fn cursor_col(&self) -> usize {
        self.cursor % self.cols.max(1)
    }

    pub fn cell(&self, row: usize, col: usize) -> &DisplayCell {
        &self.cells[row * self.cols + col]
    }

    pub fn row_text(&self, row: usize) -> String {
        (0..self.cols)
            .map(|c| {
                let cell = self.cell(row, c);
                if cell.hidden {
                    ' '
                } else {
                    cell.ch
                }
            })
            .collect()
    }

    /// Texto de uma seleção retangular (inclusiva).
    pub fn rect_text(&self, r1: usize, c1: usize, r2: usize, c2: usize) -> String {
        let (r0, r1) = (r1.min(r2).min(self.rows - 1), r1.max(r2).min(self.rows - 1));
        let (c0, c1) = (c1.min(c2).min(self.cols - 1), c1.max(c2).min(self.cols - 1));
        (r0..=r1)
            .map(|r| {
                let line: String = self.row_text(r).chars().skip(c0).take(c1 - c0 + 1).collect();
                line.trim_end().to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn all_text(&self) -> String {
        (0..self.rows).map(|r| self.row_text(r).trim_end().to_string()).collect::<Vec<_>>().join("\n")
    }
}

/// Cores base 3279 quando o host não define cor estendida.
fn base_color(formatted: bool, protected: bool, intensified: bool) -> u8 {
    match (formatted, protected, intensified) {
        (false, _, _) => color::GREEN,
        (true, true, true) => color::WHITE,
        (true, true, false) => color::BLUE,
        (true, false, true) => color::RED,
        (true, false, false) => color::GREEN,
    }
}
