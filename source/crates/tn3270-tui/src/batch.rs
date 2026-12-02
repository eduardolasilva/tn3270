//! Modo sem ecrã (`--batch`) para scripts: liga, executa a macro, espera por texto e imprime o ecrã.
//!
//! Códigos de saída: 0 ok · 1 falha de ligação · 3 tempo esgotado · 4 macro falhou.

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tn3270_core::config::ConnectionProfile;
use tn3270_core::macros::{self, MacroScript};
use tn3270_core::trace_log::TrafficLogger;
use tn3270_core::{KeyboardLock, Session, SessionEvent, SessionState};

pub const EXIT_CONNECT: i32 = 1;
pub const EXIT_TIMEOUT: i32 = 3;
pub const EXIT_MACRO: i32 = 4;

const QUIET: Duration = Duration::from_millis(500);

struct Watch {
    changes: AtomicUsize,
    last: Mutex<Instant>,
}

fn print_screen(session: &Session) {
    let text = session.screen_text();
    let mut out = std::io::stdout().lock();
    for line in text.lines() {
        let _ = writeln!(out, "{}", line.trim_end());
    }
}

/// Espera até o ecrã estar estável (teclado livre e sem alterações durante QUIET).
fn wait_ready(session: &Session, w: &Watch, deadline: Instant) -> Result<(), i32> {
    loop {
        if session.state() == SessionState::Disconnected {
            let reason = session.disconnect_reason().unwrap_or_else(|| "connection closed by host".into());
            eprintln!("tn3270: {reason}");
            return Err(EXIT_CONNECT);
        }
        let quiet = w.last.lock().unwrap().elapsed() >= QUIET;
        if session.is_connected() && session.keyboard_lock() == KeyboardLock::Unlocked && w.changes.load(Ordering::Relaxed) > 0 && quiet {
            return Ok(());
        }
        if Instant::now() >= deadline {
            eprintln!("tn3270: timeout waiting for the host");
            return Err(EXIT_TIMEOUT);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn run(
    profile: &ConnectionProfile,
    strict: bool,
    script: Option<MacroScript>,
    wait_text: Option<String>,
    timeout: Duration,
    trace: Option<Arc<TrafficLogger>>,
) -> i32 {
    let watch = Arc::new(Watch { changes: AtomicUsize::new(0), last: Mutex::new(Instant::now()) });
    let w = watch.clone();
    let session = Session::start(
        profile.to_options(strict),
        Arc::new(move |e| {
            if matches!(e, SessionEvent::ScreenChanged) {
                w.changes.fetch_add(1, Ordering::Relaxed);
            }
            *w.last.lock().unwrap() = Instant::now();
        }),
    );
    session.set_trace(trace);
    let deadline = Instant::now() + timeout;
    let code = (|| {
        wait_ready(&session, &watch, deadline)?;
        if let Some(script) = script {
            let cancel = AtomicBool::new(false);
            if let Err(e) = macros::execute(&script, &session, &cancel) {
                eprintln!("tn3270: macro: {e}");
                return Err(EXIT_MACRO);
            }
            *watch.last.lock().unwrap() = Instant::now();
            wait_ready(&session, &watch, deadline)?;
        }
        if let Some(t) = wait_text.filter(|t| !t.is_empty()) {
            let needle = t.to_lowercase();
            while !session.screen_text().to_lowercase().contains(&needle) {
                if Instant::now() >= deadline {
                    eprintln!("tn3270: text '{t}' not found before timeout");
                    return Err(EXIT_TIMEOUT);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        Ok(())
    })();
    if code != Err(EXIT_CONNECT) {
        print_screen(&session);
    }
    session.disconnect();
    code.err().unwrap_or(0)
}
