//! Preparação do terminal e execução de comandos/shell fora do ecrã alternativo.

use crate::app::External;
use ratatui::crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::style::{Attribute, Color, Print, ResetColor, SetAttribute, SetForegroundColor};
use ratatui::crossterm::terminal::{self, EnterAlternateScreen, SetTitle};
use std::io::{self, BufRead, Write};
use std::process::{Command, Stdio};
use tn3270_core::i18n::{tr, Language};

#[derive(Clone, Copy)]
pub struct TermFeatures {
    pub mouse: bool,
    pub enhanced_keys: bool,
    pub titles: bool,
}

/// Ativa rato, colar entre parênteses e o protocolo de teclado melhorado (kitty), quando disponíveis.
pub fn enable_extras(f: TermFeatures) {
    let mut out = io::stdout();
    // Chamadas separadas: a consola clássica do Windows não suporta tudo
    if f.mouse {
        let _ = execute!(out, EnableMouseCapture);
    }
    let _ = execute!(out, EnableBracketedPaste);
    if f.enhanced_keys {
        let _ = execute!(out, PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES));
    }
}

pub fn disable_extras(f: TermFeatures) {
    let mut out = io::stdout();
    if f.enhanced_keys {
        let _ = execute!(out, PopKeyboardEnhancementFlags);
    }
    let _ = execute!(out, DisableBracketedPaste);
    if f.mouse {
        let _ = execute!(out, DisableMouseCapture);
    }
}

/// Guarda/repõe o título da janela (pilha de títulos do xterm).
pub fn push_title(f: TermFeatures) {
    if f.titles {
        let _ = io::stdout().write_all(b"\x1b[22;0t");
    }
}

pub fn pop_title(f: TermFeatures) {
    if f.titles {
        let _ = io::stdout().write_all(b"\x1b[23;0t");
        let _ = io::stdout().flush();
    }
}

pub fn set_title(f: TermFeatures, title: &str) {
    if f.titles {
        let _ = execute!(io::stdout(), SetTitle(title));
    }
}

pub fn suspend(f: TermFeatures) {
    disable_extras(f);
    ratatui::restore();
}

pub fn resume(terminal: &mut ratatui::DefaultTerminal, f: TermFeatures) -> io::Result<()> {
    terminal::enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    enable_extras(f);
    terminal.clear()
}

fn banner(text: &str) {
    let _ = execute!(
        io::stdout(),
        SetForegroundColor(Color::Yellow),
        SetAttribute(Attribute::Bold),
        Print(format!("── TN3270 ── {text}\n")),
        SetAttribute(Attribute::Reset),
        ResetColor
    );
}

fn shell_command(cmd: &str) -> Command {
    if cfg!(windows) {
        let mut c = Command::new(std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into()));
        c.arg("/C").arg(cmd);
        c
    } else {
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        c
    }
}

fn interactive_shell() -> Command {
    if cfg!(windows) {
        Command::new(std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into()))
    } else {
        Command::new(std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into()))
    }
}

/// Corre o trabalho externo com o terminal em modo normal (o TUI deve estar suspenso).
pub fn run_external(ext: External, lang: Language, host: Option<&str>) {
    match ext {
        External::Shell => {
            banner(tr(lang, "TuiShellReturn"));
            let mut c = interactive_shell();
            c.env("TN3270_SHELL", "1");
            if let Some(h) = host {
                c.env("TN3270_HOST", h);
            }
            if let Err(e) = c.status() {
                eprintln!("tn3270: {e}");
                wait_enter(lang);
            }
        }
        External::Command { cmd, stdin } => {
            banner(&format!("$ {}{cmd}", if stdin.is_some() { "… | " } else { "" }));
            let mut c = shell_command(&cmd);
            c.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::inherit() });
            match c.spawn() {
                Ok(mut child) => {
                    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
                        // Numa thread: o comando pode ler devagar (less) sem bloquear
                        std::thread::spawn(move || {
                            let _ = pipe.write_all(text.as_bytes());
                        });
                    }
                    match child.wait() {
                        Ok(st) if !st.success() => {
                            banner(&format!("exit {}", st.code().map(|c| c.to_string()).unwrap_or_else(|| "?".into())))
                        }
                        Err(e) => eprintln!("tn3270: {e}"),
                        _ => {}
                    }
                }
                Err(e) => eprintln!("tn3270: {cmd}: {e}"),
            }
            wait_enter(lang);
        }
    }
}

fn wait_enter(lang: Language) {
    println!();
    banner(tr(lang, "TuiPressEnter"));
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().lock().read_line(&mut line);
}
