//! Diferenças entre sistemas operativos (Windows, Linux, macOS).

use std::path::PathBuf;

/// Abre um URL ou uma pasta com a aplicação predefinida do sistema.
pub fn open(target: &str) {
    #[cfg(windows)]
    let result = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(target).spawn();
    let _ = result;
}

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Pasta de documentos (Windows: Documentos; Linux: ~/Documents ou ~), para guardar ecrãs.
pub fn documents_dir() -> PathBuf {
    dirs::document_dir().filter(|d| d.is_dir()).unwrap_or_else(home_dir)
}
