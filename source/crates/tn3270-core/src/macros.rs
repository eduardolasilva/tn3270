//! Macros em JSON (formato compatível com a versão Windows).

use crate::consts::aid;
use crate::screen::{InputResult, KeyboardLock, ScreenBuffer};
use crate::session::Session;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroAction {
    TypeText,
    SendAid,
    Key,
    MoveCursor,
    WaitMilliseconds,
    WaitForText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroKey {
    Tab,
    BackTab,
    Home,
    NewLine,
    EraseEof,
    EraseInput,
    FieldExit,
    Reset,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MacroStep {
    pub action: MacroAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// ENTER, CLEAR, PA1–PA3, PF1–PF24, SYSREQ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<MacroKey>,
    /// Linha/coluna base 1.
    #[serde(default)]
    pub row: usize,
    #[serde(default)]
    pub column: usize,
    /// Espera (WaitMilliseconds) ou timeout (WaitForText / desbloqueio após AID).
    #[serde(default)]
    pub delay_ms: u64,
}

impl MacroStep {
    fn new(action: MacroAction) -> Self {
        MacroStep { action, text: None, aid: None, key: None, row: 0, column: 0, delay_ms: 0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MacroScript {
    pub name: String,
    pub steps: Vec<MacroStep>,
}

impl MacroScript {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }
}

/// Gravação de macros.
#[derive(Debug, Default)]
pub struct MacroRecorder {
    recording: bool,
    steps: Vec<MacroStep>,
    pending: String,
}

impl MacroRecorder {
    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn start(&mut self) {
        self.steps.clear();
        self.pending.clear();
        self.recording = true;
    }

    pub fn stop(&mut self, name: &str) -> MacroScript {
        self.flush();
        self.recording = false;
        MacroScript { name: name.to_string(), steps: std::mem::take(&mut self.steps) }
    }

    pub fn character(&mut self, ch: char) {
        if self.recording {
            self.pending.push(ch);
        }
    }

    pub fn aid(&mut self, code: u8) {
        if self.recording {
            self.flush();
            self.steps.push(MacroStep { aid: Some(aid::name(code)), ..MacroStep::new(MacroAction::SendAid) });
        }
    }

    pub fn key(&mut self, key: MacroKey) {
        if self.recording {
            self.flush();
            self.steps.push(MacroStep { key: Some(key), ..MacroStep::new(MacroAction::Key) });
        }
    }

    pub fn cursor(&mut self, row: usize, col: usize) {
        if self.recording {
            self.flush();
            self.steps.push(MacroStep { row: row + 1, column: col + 1, ..MacroStep::new(MacroAction::MoveCursor) });
        }
    }

    fn flush(&mut self) {
        if !self.pending.is_empty() {
            self.steps.push(MacroStep { text: Some(std::mem::take(&mut self.pending)), ..MacroStep::new(MacroAction::TypeText) });
        }
    }
}

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

pub fn apply_key(s: &mut ScreenBuffer, key: MacroKey) -> InputResult {
    match key {
        MacroKey::Tab => s.tab(),
        MacroKey::BackTab => s.back_tab(),
        MacroKey::Home => s.home(),
        MacroKey::NewLine => s.new_line(),
        MacroKey::EraseEof => return s.erase_to_end_of_field(),
        MacroKey::EraseInput => return s.erase_input(),
        MacroKey::FieldExit => return s.field_exit(),
        MacroKey::Reset => s.reset_keyboard(),
    }
    InputResult::Accepted
}

fn wait_until(cond: impl Fn() -> bool, timeout: Duration, cancel: &AtomicBool, error: String) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    while !cond() {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        if Instant::now() >= deadline {
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Executa a macro (bloqueante – correr numa thread). Espera pelo desbloqueio do teclado após cada AID.
pub fn execute(script: &MacroScript, session: &Session, cancel: &AtomicBool) -> Result<(), String> {
    for (i, step) in script.steps.iter().enumerate() {
        let n = i + 1;
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        if !session.is_connected() {
            return Err(format!("Step {n}: session is not connected."));
        }
        let timeout = if step.delay_ms > 0 { Duration::from_millis(step.delay_ms) } else { DEFAULT_TIMEOUT };
        let unlocked = || session.keyboard_lock() == KeyboardLock::Unlocked;
        let locked_msg = || format!("Step {n}: keyboard still locked (X SYSTEM) after timeout.");
        match step.action {
            MacroAction::TypeText => {
                if let Some(t) = step.text.as_deref().filter(|t| !t.is_empty()) {
                    wait_until(unlocked, timeout, cancel, locked_msg())?;
                    let r = session.type_text(t);
                    if r != InputResult::Accepted {
                        return Err(format!("Step {n}: input rejected ({r:?})."));
                    }
                }
            }
            MacroAction::SendAid => {
                let code = step
                    .aid
                    .as_deref()
                    .and_then(aid::parse)
                    .ok_or_else(|| format!("Step {n}: unknown AID '{}'.", step.aid.as_deref().unwrap_or("")))?;
                wait_until(unlocked, timeout, cancel, locked_msg())?;
                if !session.send_aid(code) {
                    return Err(format!("Step {n}: keyboard locked, AID not sent."));
                }
                wait_until(unlocked, timeout, cancel, locked_msg())?;
            }
            MacroAction::Key => {
                if let Some(k) = step.key {
                    session.with_screen(|s| apply_key(s, k));
                }
            }
            MacroAction::MoveCursor => session.with_screen(|s| s.set_cursor(step.row.saturating_sub(1), step.column.saturating_sub(1))),
            MacroAction::WaitMilliseconds => std::thread::sleep(Duration::from_millis(step.delay_ms)),
            MacroAction::WaitForText => {
                if let Some(t) = step.text.as_deref().filter(|t| !t.is_empty()) {
                    let needle = t.to_lowercase();
                    wait_until(
                        || session.screen_text().to_lowercase().contains(&needle),
                        timeout,
                        cancel,
                        format!("Step {n}: text '{t}' not found."),
                    )?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip_and_windows_compatibility() {
        let mut r = MacroRecorder::default();
        r.start();
        for c in "TSO".chars() {
            r.character(c);
        }
        r.key(MacroKey::Tab);
        r.aid(aid::pf(3).unwrap());
        let script = r.stop("Teste");
        let json = script.to_json();
        assert!(json.contains("\"Action\": \"SendAid\""));
        let back = MacroScript::from_json(&json).unwrap();
        assert_eq!(back, script);

        // JSON produzido pela versão Windows (.NET)
        let win = r#"{"Name":"W","Steps":[{"Action":"TypeText","Text":"X","Row":0,"Column":0,"DelayMs":0},{"Action":"SendAid","Aid":"PF3","Row":0,"Column":0,"DelayMs":0}]}"#;
        let w = MacroScript::from_json(win).unwrap();
        assert_eq!(w.steps[1].aid.as_deref(), Some("PF3"));
    }
}
