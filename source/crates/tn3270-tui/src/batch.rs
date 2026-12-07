//! Modo sem ecrã (`--batch`) para scripts: liga, executa a macro, espera por texto e imprime o ecrã.
//!
//! Também transfere ficheiros (IND$FILE) com `--put` / `--get`.
//!
//! Códigos de saída: 0 ok · 1 falha de ligação · 3 tempo esgotado · 4 macro falhou · 5 transferência falhou.

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tn3270_core::config::ConnectionProfile;
use tn3270_core::ft::{TransferOutcome, TransferPhase, TransferRequest};
use tn3270_core::macros::{self, MacroScript};
use tn3270_core::session::SessionOptions;
use tn3270_core::trace_log::TrafficLogger;
use tn3270_core::{KeyboardLock, Session, SessionEvent, SessionState};

pub const EXIT_CONNECT: i32 = 1;
pub const EXIT_TIMEOUT: i32 = 3;
pub const EXIT_MACRO: i32 = 4;
pub const EXIT_TRANSFER: i32 = 5;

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
        // Pronto: ligado, teclado livre, o host já escreveu algo e o ecrã está estável
        if session.is_connected()
            && session.keyboard_lock() == KeyboardLock::Unlocked
            && w.changes.load(Ordering::Relaxed) > 0
            && quiet
            && !session.screen_text().trim().is_empty()
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            eprintln!("tn3270: timeout waiting for the host");
            return Err(EXIT_TIMEOUT);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// O que o modo `--batch` deve fazer.
pub struct Job {
    pub profile: ConnectionProfile,
    pub strict: bool,
    pub script: Option<MacroScript>,
    pub wait_text: Option<String>,
    pub timeout: Duration,
    pub trace: Option<Arc<TrafficLogger>>,
    pub transfer: Option<TransferRequest>,
    pub dft_buffer_size: u16,
}

pub fn run(job: Job) -> i32 {
    let Job { profile, strict, script, wait_text, timeout, trace, transfer, dft_buffer_size } = job;
    let watch = Arc::new(Watch { changes: AtomicUsize::new(0), last: Mutex::new(Instant::now()) });
    let w = watch.clone();
    let session = Session::start(
        SessionOptions { dft_buffer_size, ..profile.to_options(strict) },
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
        if let Some(req) = transfer {
            run_transfer(&session, req, timeout)?;
            *watch.last.lock().unwrap() = Instant::now();
            wait_ready(&session, &watch, Instant::now() + timeout)?;
        }
        Ok(())
    })();
    if code != Err(EXIT_CONNECT) {
        print_screen(&session);
    }
    session.disconnect();
    code.err().unwrap_or(0)
}

/// Transfere um ficheiro e espera pelo fim. Desiste se não houver progresso durante `timeout`.
fn run_transfer(session: &Session, req: TransferRequest, timeout: Duration) -> Result<(), i32> {
    let deadline = Instant::now() + timeout;
    while !session.transfer_available() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let handle = session.start_transfer(req).map_err(|e| {
        eprintln!("tn3270: file transfer: {e}");
        EXIT_TRANSFER
    })?;
    let mut last = (0u64, Instant::now());
    loop {
        let st = handle.status();
        if let TransferPhase::Finished(outcome) = st.phase {
            return match outcome {
                TransferOutcome::Success(msg) => {
                    eprintln!("tn3270: {msg} ({} bytes)", st.bytes);
                    Ok(())
                }
                TransferOutcome::HostError(msg) => {
                    eprintln!("tn3270: file transfer failed: {msg}");
                    Err(EXIT_TRANSFER)
                }
                TransferOutcome::LocalError(msg) => {
                    eprintln!("tn3270: file transfer failed: {msg}");
                    Err(EXIT_TRANSFER)
                }
                TransferOutcome::Cancelled => {
                    eprintln!("tn3270: file transfer cancelled (no progress for {} s)", timeout.as_secs());
                    Err(EXIT_TIMEOUT)
                }
                TransferOutcome::NoResponse(lines) => {
                    eprintln!("tn3270: IND$FILE did not start the transfer (check the file name and the command line)");
                    for l in lines {
                        eprintln!("tn3270: host: {l}");
                    }
                    Err(EXIT_TRANSFER)
                }
            };
        }
        if st.bytes != last.0 {
            last = (st.bytes, Instant::now());
        } else if last.1.elapsed() >= timeout {
            handle.cancel();
            last.1 = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
