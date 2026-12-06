//! Perfis de ligação e preferências partilhados pelas versões terminal e gráfica
//! (`~/.config/tn3270/settings.json`).

use crate::ebcdic::CodePage;
use crate::i18n::Language;
use crate::screen::ScreenModel;
use crate::session::SessionOptions;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionProfile {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    pub allow_untrusted: bool,
    pub lu_name: Option<String>,
    pub model: ScreenModel,
    pub code_page: CodePage,
    pub extended_color: bool,
    pub enable_tn3270e: bool,
    pub keepalive_secs: u64,
}

impl Default for ConnectionProfile {
    fn default() -> Self {
        ConnectionProfile {
            name: String::new(),
            host: String::new(),
            port: 23,
            use_tls: false,
            allow_untrusted: false,
            lu_name: None,
            model: ScreenModel::Model2,
            code_page: CodePage::Cp037,
            extended_color: true,
            enable_tn3270e: true,
            keepalive_secs: 60,
        }
    }
}

impl ConnectionProfile {
    /// Opções de sessão; o tamanho do bloco DFT vem das preferências (`AppSettings::dft_buffer_size`).
    pub fn to_options(&self, strict_keyboard_lock: bool) -> SessionOptions {
        SessionOptions {
            host: self.host.trim().to_string(),
            port: self.port,
            use_tls: self.use_tls,
            allow_untrusted: self.use_tls && self.allow_untrusted,
            lu_name: self.lu_name.as_ref().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()),
            model: self.model,
            code_page: self.code_page,
            extended_color: self.extended_color,
            enable_tn3270e: self.enable_tn3270e,
            strict_keyboard_lock,
            keepalive: Duration::from_secs(self.keepalive_secs),
            ..SessionOptions::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Palette {
    #[default]
    Color3279,
    MonoGreen,
    MonoAmber,
    MonoWhite,
}

impl Palette {
    pub const ALL: [Palette; 4] = [Palette::Color3279, Palette::MonoGreen, Palette::MonoAmber, Palette::MonoWhite];

    pub fn key(self) -> &'static str {
        match self {
            Palette::Color3279 => "PaletteColor",
            Palette::MonoGreen => "PaletteGreen",
            Palette::MonoAmber => "PaletteAmber",
            Palette::MonoWhite => "PaletteWhite",
        }
    }

    /// Cor RGB para uma célula (cor 3279 + intensificado).
    pub fn rgb(self, color: u8, intensified: bool) -> (u8, u8, u8) {
        use crate::consts::color as c;
        match self {
            Palette::MonoGreen => {
                if intensified {
                    (0x77, 0xFF, 0x99)
                } else {
                    (0x22, 0xC8, 0x55)
                }
            }
            Palette::MonoAmber => {
                if intensified {
                    (0xFF, 0xCC, 0x44)
                } else {
                    (0xE0, 0x9A, 0x00)
                }
            }
            Palette::MonoWhite => {
                if intensified {
                    (0xFF, 0xFF, 0xFF)
                } else {
                    (0xC0, 0xC0, 0xC0)
                }
            }
            Palette::Color3279 => match color {
                c::BLUE => (0x5C, 0x8C, 0xFF),
                c::RED => (0xFF, 0x44, 0x44),
                c::PINK => (0xFF, 0x66, 0xFF),
                c::TURQUOISE => (0x40, 0xE0, 0xD0),
                c::YELLOW => (0xFF, 0xFF, 0x55),
                c::WHITE => (0xFF, 0xFF, 0xFF),
                _ => (0x33, 0xFF, 0x66),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: Language,
    pub last_profile: Option<String>,
    pub profiles: Vec<ConnectionProfile>,
    pub palette: Palette,
    pub cross_hair: bool,
    pub hotspots: bool,
    pub show_toolbar: bool,
    pub show_pf_bar: bool,
    /// false (omissão) = erro de operador só avisa, sem bloquear o teclado.
    pub strict_keyboard_lock: bool,
    /// 0 = automático (ajusta à janela).
    pub font_size: f32,
    /// Últimas opções usadas na transferência de ficheiros (IND$FILE).
    pub file_transfer: crate::ft::TransferRequest,
    /// Tamanho do bloco DFT anunciado ao host (256–32767).
    pub dft_buffer_size: u16,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            language: Language::from_environment(),
            last_profile: None,
            profiles: Vec::new(),
            palette: Palette::Color3279,
            cross_hair: true,
            hotspots: true,
            show_toolbar: true,
            show_pf_bar: true,
            strict_keyboard_lock: false,
            font_size: 0.0,
            file_transfer: crate::ft::TransferRequest::default(),
            dft_buffer_size: crate::ft::DEFAULT_BUFFER_SIZE,
        }
    }
}

impl AppSettings {
    pub fn profile(&self, name: &str) -> Option<&ConnectionProfile> {
        self.profiles.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Insere ou substitui pelo nome e marca como último perfil.
    pub fn upsert_profile(&mut self, profile: ConnectionProfile) {
        self.last_profile = Some(profile.name.clone());
        match self.profiles.iter_mut().find(|p| p.name == profile.name) {
            Some(p) => *p = profile,
            None => self.profiles.push(profile),
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .map(|d| d.join("tn3270"))
        .or_else(|| dirs::home_dir().map(|h| h.join(".tn3270")))
        .unwrap_or_else(|| PathBuf::from(".tn3270"))
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn logs_dir() -> PathBuf {
    config_dir().join("logs")
}

pub fn macros_dir() -> PathBuf {
    config_dir().join("macros")
}

pub fn load() -> AppSettings {
    import(settings_path()).unwrap_or_default()
}

pub fn save(settings: &AppSettings) -> io::Result<()> {
    let path = settings_path();
    std::fs::create_dir_all(config_dir())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(settings).map_err(io::Error::other)?)?;
    std::fs::rename(tmp, path)
}

pub fn export(settings: &AppSettings, path: impl AsRef<Path>) -> io::Result<()> {
    std::fs::write(path, serde_json::to_string_pretty(settings).map_err(io::Error::other)?)
}

pub fn import(path: impl AsRef<Path>) -> Option<AppSettings> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}
