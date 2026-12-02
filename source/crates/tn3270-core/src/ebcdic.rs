//! Conversão EBCDIC ↔ Unicode com as tabelas oficiais (geradas em `codepage_tables.rs`).

use crate::codepage_tables as t;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Páginas de código EBCDIC. Portugal e Brasil usam habitualmente CP037/CP1140.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CodePage {
    #[default]
    Cp037,
    Cp1140,
    Cp284,
    Cp1145,
    Cp297,
    Cp1147,
    Cp500,
    Cp1148,
    Cp1047,
}

impl CodePage {
    pub const ALL: [CodePage; 9] = [
        CodePage::Cp037,
        CodePage::Cp1140,
        CodePage::Cp284,
        CodePage::Cp1145,
        CodePage::Cp297,
        CodePage::Cp1147,
        CodePage::Cp500,
        CodePage::Cp1148,
        CodePage::Cp1047,
    ];

    /// CCSID/CPGID IBM.
    pub fn number(self) -> u16 {
        match self {
            CodePage::Cp037 => 37,
            CodePage::Cp1140 => 1140,
            CodePage::Cp284 => 284,
            CodePage::Cp1145 => 1145,
            CodePage::Cp297 => 297,
            CodePage::Cp1147 => 1147,
            CodePage::Cp500 => 500,
            CodePage::Cp1148 => 1148,
            CodePage::Cp1047 => 1047,
        }
    }

    pub fn from_number(n: u16) -> Option<CodePage> {
        Self::ALL.into_iter().find(|cp| cp.number() == n)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            CodePage::Cp037 => "CP037 (US/Canada, PT/BR)",
            CodePage::Cp1140 => "CP1140 (US/Canada, PT/BR + €)",
            CodePage::Cp284 => "CP284 (España)",
            CodePage::Cp1145 => "CP1145 (España + €)",
            CodePage::Cp297 => "CP297 (France)",
            CodePage::Cp1147 => "CP1147 (France + €)",
            CodePage::Cp500 => "CP500 (International)",
            CodePage::Cp1148 => "CP1148 (International + €)",
            CodePage::Cp1047 => "CP1047 (Latin-1 / z/OS UNIX)",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|&c| c == self).unwrap_or(0)
    }

    fn table(self) -> &'static [u16; 256] {
        match self {
            CodePage::Cp037 => &t::CP037,
            CodePage::Cp1140 => &t::CP1140,
            CodePage::Cp284 => &t::CP284,
            CodePage::Cp1145 => &t::CP1145,
            CodePage::Cp297 => &t::CP297,
            CodePage::Cp1147 => &t::CP1147,
            CodePage::Cp500 => &t::CP500,
            CodePage::Cp1148 => &t::CP1148,
            CodePage::Cp1047 => &t::CP1047,
        }
    }
}

fn reverse_maps() -> &'static Vec<HashMap<char, u8>> {
    static MAPS: OnceLock<Vec<HashMap<char, u8>>> = OnceLock::new();
    MAPS.get_or_init(|| {
        CodePage::ALL
            .iter()
            .map(|cp| {
                let mut map = HashMap::with_capacity(200);
                for (b, &u) in cp.table().iter().enumerate() {
                    if u != 0 {
                        if let Some(ch) = char::from_u32(u as u32) {
                            map.entry(ch).or_insert(b as u8);
                        }
                    }
                }
                map
            })
            .collect()
    })
}

/// Byte EBCDIC → caractere para apresentação (`'\0'` para nulos/controlos; DUP → `*`, FM → `;`).
pub fn to_unicode(b: u8, cp: CodePage) -> char {
    match b {
        0x1C => '*',
        0x1E => ';',
        _ => char::from_u32(cp.table()[b as usize] as u32).unwrap_or('\0'),
    }
}

/// Caractere → byte EBCDIC (`None` se não existir na página de código).
pub fn from_unicode(ch: char, cp: CodePage) -> Option<u8> {
    reverse_maps()[cp.index()].get(&ch).copied()
}

pub fn decode(bytes: &[u8], cp: CodePage) -> String {
    bytes
        .iter()
        .map(|&b| match to_unicode(b, cp) {
            '\0' => ' ',
            c => c,
        })
        .collect()
}

/// Codifica texto; caracteres sem correspondência viram `?` (0x6F).
pub fn encode(text: &str, cp: CodePage) -> Vec<u8> {
    text.chars().map(|c| from_unicode(c, cp).unwrap_or(0x6F)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cp037_basics() {
        assert_eq!(from_unicode('A', CodePage::Cp037), Some(0xC1));
        assert_eq!(to_unicode(0xC1, CodePage::Cp037), 'A');
        assert_eq!(to_unicode(0x40, CodePage::Cp037), ' ');
        assert_eq!(to_unicode(0x48, CodePage::Cp037), 'ç');
        assert_eq!(to_unicode(0x46, CodePage::Cp037), 'ã');
    }

    #[test]
    fn national_pages_use_official_tables() {
        assert_eq!(to_unicode(0x4A, CodePage::Cp297), '°');
        assert_eq!(to_unicode(0x7B, CodePage::Cp297), '£');
        assert_eq!(to_unicode(0x7B, CodePage::Cp284), 'Ñ');
        assert_eq!(to_unicode(0x4A, CodePage::Cp500), '[');
        assert_eq!(to_unicode(0x9F, CodePage::Cp1140), '€');
    }

    #[test]
    fn all_pages_round_trip() {
        for cp in CodePage::ALL {
            for b in 0x40u8..0xFF {
                let ch = to_unicode(b, cp);
                if ch == '\0' {
                    continue;
                }
                let back = from_unicode(ch, cp).unwrap_or_else(|| panic!("{cp:?} 0x{b:02X}"));
                assert_eq!(to_unicode(back, cp), ch);
            }
        }
    }

    #[test]
    fn controls_not_printable() {
        assert_eq!(to_unicode(0x00, CodePage::Cp037), '\0');
        assert_eq!(to_unicode(0x05, CodePage::Cp037), '\0');
        assert_eq!(to_unicode(0x1C, CodePage::Cp037), '*');
        assert_eq!(from_unicode('\t', CodePage::Cp037), None);
        assert_eq!(from_unicode('€', CodePage::Cp037), None);
    }
}
