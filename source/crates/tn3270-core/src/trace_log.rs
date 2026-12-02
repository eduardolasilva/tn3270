//! Registo de tráfego (diagnóstico). O conteúdo de campos não visíveis enviado ao host é mascarado.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct TrafficLogger {
    path: PathBuf,
    file: Mutex<File>,
}

impl TrafficLogger {
    pub fn create(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let logger = TrafficLogger { path, file: Mutex::new(file) };
        logger.note(&format!(
            "Trace started – {} {}, tn3270-rs {}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            env!("CARGO_PKG_VERSION")
        ));
        Ok(logger)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn now() -> String {
        chrono::Local::now().format("%H:%M:%S%.3f").to_string()
    }

    fn write(&self, text: &str) {
        if let Ok(mut f) = self.file.lock() {
            let _ = writeln!(f, "{text}");
        }
    }

    pub fn note(&self, text: &str) {
        self.write(&format!("{} ## {text}", Self::now()));
    }

    pub fn telnet(&self, direction: &str, text: &str) {
        self.write(&format!("{} {direction} {text}", Self::now()));
    }

    pub fn record(&self, direction: &str, len: usize, hex_dump: &str, description: &str) {
        self.write(&format!("{} {direction} 3270 record, {len} bytes\n{hex_dump}{description}\n", Self::now()));
    }
}
