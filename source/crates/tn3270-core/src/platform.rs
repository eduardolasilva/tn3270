//! Diferenças entre sistemas operativos (Windows, Linux, macOS).

use std::path::PathBuf;

/// Abre um URL ou uma pasta com a aplicação predefinida do sistema.
pub fn open(target: &str) {
    use std::process::{Command, Stdio};
    #[cfg(windows)]
    let mut cmd = Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = Command::new("xdg-open");
    // Sem saída no terminal: mensagens do xdg-open estragariam o ecrã da versão de terminal
    let _ = cmd.arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Pasta de documentos (Windows: Documentos; Linux: ~/Documents ou ~), para guardar ecrãs.
pub fn documents_dir() -> PathBuf {
    dirs::document_dir().filter(|d| d.is_dir()).unwrap_or_else(home_dir)
}
