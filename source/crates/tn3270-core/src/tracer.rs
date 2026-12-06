//! Descodificação legível de registos 3270 (para o registo de tráfego).

use crate::address;
use crate::consts::{aid, commands, ext_attr, orders, sf, wcc};
use crate::ebcdic::{self, CodePage};
use std::fmt::Write as _;

pub fn hex_dump(data: &[u8], cp: CodePage) -> String {
    let mut out = String::new();
    for (n, line) in data.chunks(16).enumerate() {
        let _ = write!(out, "    {:04X}  ", n * 16);
        for i in 0..16 {
            match line.get(i) {
                Some(b) => {
                    let _ = write!(out, "{b:02X} ");
                }
                None => out.push_str("   "),
            }
        }
        out.push(' ');
        for &b in line {
            out.push(match ebcdic::to_unicode(b, cp) {
                '\0' => '.',
                c => c,
            });
        }
        out.push('\n');
    }
    out
}

fn pos(address: usize, cols: usize) -> String {
    match address.checked_div(cols) {
        Some(row) => format!("({},{})", row + 1, address % cols + 1),
        None => format!("({address})"),
    }
}

fn addr_at(d: &[u8], i: usize, cols: usize) -> String {
    if i + 1 < d.len() {
        pos(address::decode(d[i], d[i + 1]), cols)
    } else {
        "(?)".into()
    }
}

fn command_name(cmd: u8) -> String {
    match cmd {
        commands::WRITE => "WRITE".into(),
        commands::ERASE_WRITE => "ERASE/WRITE".into(),
        commands::ERASE_WRITE_ALTERNATE => "ERASE/WRITE ALTERNATE".into(),
        commands::READ_BUFFER => "READ BUFFER".into(),
        commands::READ_MODIFIED => "READ MODIFIED".into(),
        commands::READ_MODIFIED_ALL => "READ MODIFIED ALL".into(),
        commands::ERASE_ALL_UNPROTECTED => "ERASE ALL UNPROTECTED".into(),
        commands::WRITE_STRUCTURED_FIELD => "WRITE STRUCTURED FIELD".into(),
        other => format!("UNKNOWN COMMAND 0x{other:02X}"),
    }
}

fn describe_attribute(a: u8) -> String {
    let mut parts = vec![if a & 0x20 != 0 { "prot" } else { "unprot" }];
    if a & 0x10 != 0 {
        parts.push("num");
    }
    match a & 0x0C {
        0x08 => parts.push("int"),
        0x0C => parts.push("hidden"),
        _ => {}
    }
    if a & 0x01 != 0 {
        parts.push("mdt");
    }
    format!("{a:02X}:{}", parts.join(","))
}

/// Registo enviado pelo host.
pub fn describe_host_to_terminal(record: &[u8], cols: usize, cp: CodePage) -> String {
    let Some((&first, body)) = record.split_first() else { return "    (empty)".into() };
    let cmd = commands::normalize(first);
    let mut out = format!("    {}", command_name(cmd));
    match cmd {
        commands::WRITE | commands::ERASE_WRITE | commands::ERASE_WRITE_ALTERNATE => describe_write(&mut out, body, cols, cp),
        commands::WRITE_STRUCTURED_FIELD => describe_structured_fields(&mut out, body, cols, cp),
        _ => {}
    }
    out.trim_end().to_string()
}

fn describe_write(out: &mut String, body: &[u8], cols: usize, cp: CodePage) {
    let Some((&w, d)) = body.split_first() else { return };
    let mut flags = Vec::new();
    if w & wcc::RESET != 0 {
        flags.push("reset");
    }
    if w & wcc::ALARM != 0 {
        flags.push("alarm");
    }
    if w & wcc::KEYBOARD_RESTORE != 0 {
        flags.push("restore");
    }
    if w & wcc::RESET_MDT != 0 {
        flags.push("resetMDT");
    }
    let _ = write!(out, " WCC={w:02X}[{}]", flags.join(","));

    let mut text = String::new();
    let flush = |out: &mut String, text: &mut String| {
        if !text.is_empty() {
            let _ = write!(out, " '{text}'");
            text.clear();
        }
    };
    let mut p = 0;
    while p < d.len() {
        let b = d[p];
        match b {
            orders::SET_BUFFER_ADDRESS => {
                flush(out, &mut text);
                if p + 2 >= d.len() {
                    out.push_str(" SBA<truncated>");
                    return;
                }
                let _ = write!(out, "\n      SBA{}", addr_at(d, p + 1, cols));
                p += 3;
            }
            orders::START_FIELD => {
                flush(out, &mut text);
                if p + 1 >= d.len() {
                    out.push_str(" SF<truncated>");
                    return;
                }
                let _ = write!(out, " SF({})", describe_attribute(d[p + 1] & 0x3F));
                p += 2;
            }
            orders::START_FIELD_EXTENDED | orders::MODIFY_FIELD => {
                flush(out, &mut text);
                if p + 1 >= d.len() {
                    out.push_str(" SFE<truncated>");
                    return;
                }
                let count = d[p + 1] as usize;
                out.push_str(if b == orders::START_FIELD_EXTENDED { " SFE[" } else { " MF[" });
                p += 2;
                let mut k = 0;
                while k < count && p + 1 < d.len() {
                    if k > 0 {
                        out.push(' ');
                    }
                    if d[p] == ext_attr::FIELD_ATTRIBUTE {
                        out.push_str(&describe_attribute(d[p + 1] & 0x3F));
                    } else {
                        let _ = write!(out, "{:02X}={:02X}", d[p], d[p + 1]);
                    }
                    k += 1;
                    p += 2;
                }
                out.push(']');
            }
            orders::SET_ATTRIBUTE => {
                flush(out, &mut text);
                if p + 2 >= d.len() {
                    out.push_str(" SA<truncated>");
                    return;
                }
                let _ = write!(out, " SA({:02X}={:02X})", d[p + 1], d[p + 2]);
                p += 3;
            }
            orders::INSERT_CURSOR => {
                flush(out, &mut text);
                out.push_str(" IC");
                p += 1;
            }
            orders::PROGRAM_TAB => {
                flush(out, &mut text);
                out.push_str(" PT");
                p += 1;
            }
            orders::REPEAT_TO_ADDRESS => {
                flush(out, &mut text);
                if p + 3 >= d.len() {
                    out.push_str(" RA<truncated>");
                    return;
                }
                let fill = ebcdic::to_unicode(d[p + 3], cp);
                let _ = write!(out, " RA{}", addr_at(d, p + 1, cols));
                if fill == '\0' {
                    let _ = write!(out, "[{:02X}]", d[p + 3]);
                } else {
                    let _ = write!(out, "'{fill}'");
                }
                p += if d[p + 3] == orders::GRAPHIC_ESCAPE { 5 } else { 4 };
            }
            orders::ERASE_UNPROTECTED_TO_ADDRESS => {
                flush(out, &mut text);
                if p + 2 >= d.len() {
                    out.push_str(" EUA<truncated>");
                    return;
                }
                let _ = write!(out, " EUA{}", addr_at(d, p + 1, cols));
                p += 3;
            }
            orders::GRAPHIC_ESCAPE => {
                flush(out, &mut text);
                match d.get(p + 1) {
                    Some(c) => {
                        let _ = write!(out, " GE({c:02X})");
                    }
                    None => out.push_str(" GE<truncated>"),
                }
                p += 2;
            }
            _ => {
                match ebcdic::to_unicode(b, cp) {
                    '\0' => {
                        flush(out, &mut text);
                        let _ = write!(out, " <{b:02X}>");
                    }
                    c => text.push(c),
                }
                p += 1;
            }
        }
    }
    flush(out, &mut text);
}

fn describe_structured_fields(out: &mut String, mut d: &[u8], cols: usize, cp: CodePage) {
    while d.len() >= 3 {
        let mut len = ((d[0] as usize) << 8) | d[1] as usize;
        if len == 0 {
            len = d.len();
        }
        if len < 3 || len > d.len() {
            out.push_str(" <invalid SF length>");
            return;
        }
        let id = d[2];
        let body = &d[3..len];
        let _ = write!(out, "\n      SF 0x{id:02X} ");
        match id {
            sf::READ_PARTITION => {
                out.push_str("READ PARTITION");
                match body.get(1) {
                    Some(&sf::RP_QUERY) => out.push_str(" QUERY"),
                    Some(&sf::RP_QUERY_LIST) => out.push_str(" QUERY LIST"),
                    Some(t) => {
                        let _ = write!(out, " type {t:02X}");
                    }
                    None => {}
                }
            }
            sf::ERASE_RESET => {
                out.push_str(if body.first().is_some_and(|f| f & 0x80 != 0) { "ERASE/RESET (alternate)" } else { "ERASE/RESET (default)" })
            }
            sf::SET_REPLY_MODE => out.push_str("SET REPLY MODE"),
            sf::OUTBOUND_3270DS => {
                out.push_str("OUTBOUND 3270DS");
                if body.len() >= 2 {
                    let cmd = commands::normalize(body[1]);
                    let _ = write!(out, " {}", command_name(cmd));
                    if matches!(cmd, commands::WRITE | commands::ERASE_WRITE | commands::ERASE_WRITE_ALTERNATE) {
                        describe_write(out, &body[2..], cols, cp);
                    }
                }
            }
            sf::TRANSFER_DATA => {
                let _ = write!(out, "FILE TRANSFER {}", ft_request_name(&d[..len]));
            }
            _ => out.push_str("(ignored)"),
        }
        d = &d[len..];
    }
}

/// Registo enviado pelo terminal.
pub fn describe_terminal_to_host(record: &[u8], cols: usize, cp: CodePage) -> String {
    let Some(&first) = record.first() else { return "    (empty)".into() };
    let mut out = String::from("    ");
    if first == aid::STRUCTURED_FIELD && record.get(3) == Some(&sf::TRANSFER_DATA) {
        let _ = write!(out, "FILE TRANSFER {}", ft_reply_name(&record[1..]));
        return out;
    }
    if first == aid::STRUCTURED_FIELD {
        out.push_str("QUERY REPLY:");
        let mut d = &record[1..];
        while d.len() >= 4 {
            let len = ((d[0] as usize) << 8) | d[1] as usize;
            if len < 4 || len > d.len() {
                break;
            }
            let _ = write!(out, " {:02X}", d[3]);
            d = &d[len..];
        }
        return out;
    }
    let _ = write!(out, "AID {}", aid::name(first));
    if record.len() >= 3 {
        let _ = write!(out, " cursor{}", pos(address::decode(record[1], record[2]), cols));
    }
    let mut text = String::new();
    let mut p = 3;
    while p < record.len() {
        if record[p] == orders::SET_BUFFER_ADDRESS && p + 2 < record.len() {
            if !text.is_empty() {
                let _ = write!(out, " '{text}'");
                text.clear();
            }
            let _ = write!(out, "\n      SBA{}", pos(address::decode(record[p + 1], record[p + 2]), cols));
            p += 3;
            continue;
        }
        text.push(match ebcdic::to_unicode(record[p], cp) {
            '\0' => '.',
            c => c,
        });
        p += 1;
    }
    if !text.is_empty() {
        let _ = write!(out, " '{text}'");
    }
    out
}

fn be16(d: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([d.get(at).copied().unwrap_or(0), d.get(at + 1).copied().unwrap_or(0)])
}

/// Pedido IND$FILE (DFT) do host.
fn ft_request_name(sf: &[u8]) -> String {
    match be16(sf, 3) {
        0x0012 => {
            let n = sf.len().saturating_sub(7);
            format!("OPEN '{}'", String::from_utf8_lossy(&sf[n..]).trim_end())
        }
        0x4112 => "CLOSE".into(),
        0x4511 => "SET CURSOR".into(),
        0x4611 => "GET".into(),
        0x4711 => "INSERT".into(),
        0x4704 => format!("DATA ({} bytes)", be16(sf, 8).saturating_sub(5)),
        t => format!("request {t:04X}"),
    }
}

/// Resposta IND$FILE (DFT) do terminal.
fn ft_reply_name(sf: &[u8]) -> String {
    match be16(sf, 3) {
        0x0009 => "OPEN ACK".into(),
        0x4109 => "CLOSE ACK".into(),
        0x4705 => format!(
            "DATA ACK (record {})",
            u32::from_be_bytes([
                sf.get(7).copied().unwrap_or(0),
                sf.get(8).copied().unwrap_or(0),
                sf.get(9).copied().unwrap_or(0),
                sf.get(10).copied().unwrap_or(0)
            ])
        ),
        0x4605 => format!("DATA ({} bytes)", be16(sf, 14).saturating_sub(5)),
        0x4608 if be16(sf, 7) == 0x2200 => "END OF FILE".into(),
        t if t & 0xFF == 0x08 => "ERROR (transfer cancelled)".into(),
        t => format!("reply {t:04X}"),
    }
}
