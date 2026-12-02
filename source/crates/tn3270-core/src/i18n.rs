//! Traduções partilhadas (PT-PT, PT-BR, EN, ES, FR).

use crate::i18n_table::{PT_BR, STRINGS};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "pt-PT")]
    PtPt,
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "en-US")]
    En,
    #[serde(rename = "es-ES")]
    Es,
    #[serde(rename = "fr-FR")]
    Fr,
}

impl Language {
    pub const ALL: [Language; 5] = [Language::PtPt, Language::PtBr, Language::En, Language::Es, Language::Fr];

    pub fn code(self) -> &'static str {
        match self {
            Language::PtPt => "pt-PT",
            Language::PtBr => "pt-BR",
            Language::En => "en-US",
            Language::Es => "es-ES",
            Language::Fr => "fr-FR",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Language::PtPt => "Português (Portugal)",
            Language::PtBr => "Português (Brasil)",
            Language::En => "English",
            Language::Es => "Español",
            Language::Fr => "Français",
        }
    }

    /// Aceita "pt-PT", "pt_BR.UTF-8", "en", "es_ES", etc.
    pub fn from_code(code: &str) -> Option<Language> {
        let c = code.split('.').next()?.replace('_', "-").to_ascii_lowercase();
        match c.as_str() {
            "pt-br" => Some(Language::PtBr),
            _ if c.starts_with("pt") => Some(Language::PtPt),
            _ if c.starts_with("en") => Some(Language::En),
            _ if c.starts_with("es") => Some(Language::Es),
            _ if c.starts_with("fr") => Some(Language::Fr),
            _ => None,
        }
    }

    /// Idioma do sistema (LC_ALL / LC_MESSAGES / LANG), ou português (Portugal).
    pub fn from_environment() -> Language {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .find_map(|v| Language::from_code(&v))
            .unwrap_or_default()
    }

    fn column(self) -> usize {
        match self {
            Language::En => 0,
            Language::PtPt | Language::PtBr => 1,
            Language::Es => 2,
            Language::Fr => 3,
        }
    }
}

fn table() -> &'static HashMap<&'static str, &'static [&'static str; 4]> {
    static T: OnceLock<HashMap<&'static str, &'static [&'static str; 4]>> = OnceLock::new();
    T.get_or_init(|| STRINGS.iter().map(|(k, v)| (*k, v)).collect())
}

fn br_table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| PT_BR.iter().copied().collect())
}

/// Texto traduzido (devolve a própria chave se não existir).
pub fn tr(lang: Language, key: &'static str) -> &'static str {
    if lang == Language::PtBr {
        if let Some(v) = br_table().get(key) {
            return v;
        }
    }
    table().get(key).map(|v| v[lang.column()]).unwrap_or(key)
}

/// Texto traduzido com argumentos `{0}`, `{1}`…
pub fn trf(lang: Language, key: &'static str, args: &[&dyn Display]) -> String {
    let mut s = tr(lang, key).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), &a.to_string());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_languages_have_all_keys() {
        for (k, v) in STRINGS {
            assert!(v.iter().all(|s| !s.is_empty()), "{k}");
        }
        assert_eq!(tr(Language::PtPt, "MenuFile"), "Ficheiro");
        assert_eq!(tr(Language::PtBr, "MenuFile"), "Arquivo");
        assert_eq!(tr(Language::PtBr, "MenuEdit"), "Editar");
        assert_eq!(tr(Language::Fr, "MenuTools"), "Outils");
        assert_eq!(trf(Language::En, "StatusConnecting", &[&"host", &23]), "Connecting to host:23…");
    }

    #[test]
    fn locale_parsing() {
        assert_eq!(Language::from_code("pt_BR.UTF-8"), Some(Language::PtBr));
        assert_eq!(Language::from_code("pt_PT.UTF-8"), Some(Language::PtPt));
        assert_eq!(Language::from_code("en_US"), Some(Language::En));
        assert_eq!(Language::from_code("de_DE"), None);
    }
}
