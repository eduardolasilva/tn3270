//! Constantes do fluxo de dados 3270.

/// Comandos 3270 (códigos locais; os SNA são normalizados por [`commands::normalize`]).
pub mod commands {
    pub const WRITE: u8 = 0xF1;
    pub const ERASE_WRITE: u8 = 0xF5;
    pub const ERASE_WRITE_ALTERNATE: u8 = 0x7E;
    pub const READ_BUFFER: u8 = 0xF2;
    pub const READ_MODIFIED: u8 = 0xF6;
    pub const READ_MODIFIED_ALL: u8 = 0x6E;
    pub const ERASE_ALL_UNPROTECTED: u8 = 0x6F;
    pub const WRITE_STRUCTURED_FIELD: u8 = 0xF3;

    pub fn normalize(command: u8) -> u8 {
        match command {
            0x01 => WRITE,
            0x05 => ERASE_WRITE,
            0x0D => ERASE_WRITE_ALTERNATE,
            0x02 => READ_BUFFER,
            0x06 => READ_MODIFIED,
            0x0E => READ_MODIFIED_ALL,
            0x0F => ERASE_ALL_UNPROTECTED,
            0x11 => WRITE_STRUCTURED_FIELD,
            other => other,
        }
    }
}

pub mod orders {
    pub const START_FIELD: u8 = 0x1D;
    pub const START_FIELD_EXTENDED: u8 = 0x29;
    pub const SET_BUFFER_ADDRESS: u8 = 0x11;
    pub const SET_ATTRIBUTE: u8 = 0x28;
    pub const MODIFY_FIELD: u8 = 0x2C;
    pub const INSERT_CURSOR: u8 = 0x13;
    pub const PROGRAM_TAB: u8 = 0x05;
    pub const REPEAT_TO_ADDRESS: u8 = 0x3C;
    pub const ERASE_UNPROTECTED_TO_ADDRESS: u8 = 0x12;
    pub const GRAPHIC_ESCAPE: u8 = 0x08;
}

pub mod wcc {
    pub const RESET: u8 = 0x40;
    pub const ALARM: u8 = 0x04;
    pub const KEYBOARD_RESTORE: u8 = 0x02;
    pub const RESET_MDT: u8 = 0x01;
}

pub mod ext_attr {
    pub const ALL: u8 = 0x00;
    pub const FIELD_ATTRIBUTE: u8 = 0xC0;
    pub const HIGHLIGHTING: u8 = 0x41;
    pub const FOREGROUND: u8 = 0x42;
}

pub mod color {
    pub const DEFAULT: u8 = 0x00;
    pub const NEUTRAL: u8 = 0xF0;
    pub const BLUE: u8 = 0xF1;
    pub const RED: u8 = 0xF2;
    pub const PINK: u8 = 0xF3;
    pub const GREEN: u8 = 0xF4;
    pub const TURQUOISE: u8 = 0xF5;
    pub const YELLOW: u8 = 0xF6;
    pub const WHITE: u8 = 0xF7;
}

pub mod highlight {
    pub const DEFAULT: u8 = 0x00;
    pub const NORMAL: u8 = 0xF0;
    pub const BLINK: u8 = 0xF1;
    pub const REVERSE: u8 = 0xF2;
    pub const UNDERSCORE: u8 = 0xF4;
    pub const INTENSIFY: u8 = 0xF8;
}

pub mod sf {
    pub const READ_PARTITION: u8 = 0x01;
    pub const ERASE_RESET: u8 = 0x03;
    pub const SET_REPLY_MODE: u8 = 0x09;
    pub const OUTBOUND_3270DS: u8 = 0x40;
    /// File Transfer Data (IND$FILE em modo DFT).
    pub const TRANSFER_DATA: u8 = 0xD0;
    pub const QUERY_REPLY: u8 = 0x81;
    pub const RP_QUERY: u8 = 0x02;
    pub const RP_QUERY_LIST: u8 = 0x03;
}

/// Códigos AID (Attention Identifier).
pub mod aid {
    pub const NO_AID: u8 = 0x60;
    pub const ENTER: u8 = 0x7D;
    pub const CLEAR: u8 = 0x6D;
    pub const PA1: u8 = 0x6C;
    pub const PA2: u8 = 0x6E;
    pub const PA3: u8 = 0x6B;
    pub const SYSREQ: u8 = 0xF0;
    pub const STRUCTURED_FIELD: u8 = 0x88;
    pub const CLEAR_PARTITION: u8 = 0x6A;

    const PF_CODES: [u8; 24] = [
        0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0x7A, 0x7B, 0x7C, //
        0xC1, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0x4A, 0x4B, 0x4C,
    ];

    /// AID de PF1–PF24 (`None` fora do intervalo).
    pub fn pf(n: u8) -> Option<u8> {
        (1..=24).contains(&n).then(|| PF_CODES[(n - 1) as usize])
    }

    /// Leitura curta: apenas o AID é enviado.
    pub fn is_short_read(aid: u8) -> bool {
        matches!(aid, CLEAR | PA1 | PA2 | PA3 | CLEAR_PARTITION)
    }

    pub fn name(aid: u8) -> String {
        match aid {
            ENTER => "ENTER".into(),
            CLEAR => "CLEAR".into(),
            PA1 => "PA1".into(),
            PA2 => "PA2".into(),
            PA3 => "PA3".into(),
            SYSREQ => "SYSREQ".into(),
            NO_AID => "NONE".into(),
            other => match PF_CODES.iter().position(|&c| c == other) {
                Some(i) => format!("PF{}", i + 1),
                None => format!("0x{other:02X}"),
            },
        }
    }

    /// "ENTER", "CLEAR", "PA1"…"PA3", "PF1"…"PF24", "SYSREQ" (sem distinção de maiúsculas).
    pub fn parse(name: &str) -> Option<u8> {
        let n = name.trim().to_ascii_uppercase();
        match n.as_str() {
            "ENTER" => Some(ENTER),
            "CLEAR" => Some(CLEAR),
            "PA1" => Some(PA1),
            "PA2" => Some(PA2),
            "PA3" => Some(PA3),
            "SYSREQ" => Some(SYSREQ),
            _ => n.strip_prefix("PF").and_then(|d| d.parse::<u8>().ok()).and_then(pf),
        }
    }
}
