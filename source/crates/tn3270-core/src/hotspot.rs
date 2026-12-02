//! Hotspots clicáveis no ecrã: `PF3`, `PF 03`, `PF3=Exit`, `F3=Exit`, `PA1`, `ENTER`, `CLEAR` e URLs http(s).

use crate::consts::aid;
use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotspotAction {
    Aid(u8),
    Url(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotspot {
    /// Coluna inicial (em caracteres) e comprimento.
    pub start: usize,
    pub len: usize,
    pub action: HotspotAction,
}

fn regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?P<url>https?://[^\s'"<>]+)|\b(?:PF ?(?P<pf>\d{1,2})(?:=\S*|\b)|F(?P<f>\d{1,2})=\S*|PA ?(?P<pa>[1-3])\b|(?P<word>ENTER|CLEAR)\b)"#)
            .expect("valid regex")
    })
}

/// Hotspot que contém a coluna `col` da linha `line`, se existir.
pub fn find(line: &str, col: usize) -> Option<Hotspot> {
    for caps in regex().captures_iter(line) {
        let m = caps.get(0)?;
        let start = line[..m.start()].chars().count();
        let len = m.as_str().chars().count();
        if col < start || col >= start + len {
            continue;
        }
        if let Some(url) = caps.name("url") {
            let text = url.as_str().trim_end_matches(['.', ',', ';', ')']);
            return Some(Hotspot { start, len: text.chars().count(), action: HotspotAction::Url(text.to_string()) });
        }
        // "F3=Exit" / "PF3=Exit": o rótulo inteiro é clicável
        let pf = caps.name("pf").or_else(|| caps.name("f"));
        let code = if let Some(n) = pf {
            aid::pf(n.as_str().parse().ok()?)?
        } else if let Some(pa) = caps.name("pa") {
            match pa.as_str() {
                "1" => aid::PA1,
                "2" => aid::PA2,
                _ => aid::PA3,
            }
        } else if caps.name("word")?.as_str() == "ENTER" {
            aid::ENTER
        } else {
            aid::CLEAR
        };
        return Some(Hotspot { start, len, action: HotspotAction::Aid(code) });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_ispf_and_cua_keys() {
        let line = " F1=Help  F3=Exit  PF12=Cancel  PA1  Press ENTER   http://ibm.com/x.";
        assert_eq!(find(line, 2).unwrap().action, HotspotAction::Aid(aid::pf(1).unwrap()));
        assert_eq!(find(line, 10).unwrap().action, HotspotAction::Aid(aid::pf(3).unwrap()));
        assert_eq!(find(line, 20).unwrap().action, HotspotAction::Aid(aid::pf(12).unwrap()));
        assert_eq!(find(line, 33).unwrap().action, HotspotAction::Aid(aid::PA1));
        assert_eq!(find(line, 45).unwrap().action, HotspotAction::Aid(aid::ENTER));
        assert_eq!(find(line, 55).unwrap().action, HotspotAction::Url("http://ibm.com/x".into()));
        assert_eq!(find(line, 5).unwrap().action, HotspotAction::Aid(aid::pf(1).unwrap())); // "F1=Help" inteiro
        assert!(find(line, 8).is_none()); // espaço entre rótulos
        assert!(find("SPF3", 1).is_none());
        assert!(find("PF25", 1).is_none());
    }

    #[test]
    fn handles_non_ascii_columns() {
        let line = "Ação  PF3=Sair";
        assert_eq!(find(line, 7).unwrap().start, 6);
    }
}
