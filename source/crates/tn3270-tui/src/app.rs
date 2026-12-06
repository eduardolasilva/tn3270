//! Estado da aplicação, ligação à sessão e tratamento de teclado/rato.

use crate::actions::{Action, HelpTab};
use crate::colors::ColorMode;
use crate::dialogs::{ConnectForm, Dialog, ListKind, Outcome};
use crate::ft_form::TransferForm;
use crate::text_input::TextInput;
use crate::ui::{Hit, MenuState};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tn3270_core::config::{self, AppSettings, ConnectionProfile, Palette};
use tn3270_core::consts::aid;
use tn3270_core::ft::Direction;
use tn3270_core::hotspot::{self, HotspotAction};
use tn3270_core::i18n::{tr, trf, Language};
use tn3270_core::macros::{self, MacroKey, MacroRecorder, MacroScript};
use tn3270_core::platform;
use tn3270_core::session::{SessionOptions, TransferStartError};
use tn3270_core::trace_log::TrafficLogger;
use tn3270_core::{InputResult, KeyboardLock, ScreenBuffer, Session, SessionEvent, SessionState};

/// Trabalho que precisa do terminal "real" (fora do ecrã alternativo).
pub enum External {
    Shell,
    Command { cmd: String, stdin: Option<String> },
}

pub struct App {
    pub lang: Language,
    pub palette: Palette,
    pub colors: ColorMode,
    /// Consola Linux (TERM=linux) ou --ascii: sem símbolos Unicode fora do básico.
    pub ascii: bool,
    pub strict: bool,
    pub settings: AppSettings,
    pub profile: Option<ConnectionProfile>,
    pub session: Option<Session>,
    pub dirty: Arc<AtomicBool>,
    pub warning: Arc<Mutex<Option<String>>>,
    pub message: Option<String>,
    pub highlight_fields: bool,
    pub show_hints: bool,
    pub trace: Option<Arc<TrafficLogger>>,
    pub pending_macro: Option<MacroScript>,
    pub macro_cancel: Arc<AtomicBool>,
    pub recorder: MacroRecorder,
    pub menu: Option<MenuState>,
    pub dialog: Option<Dialog>,
    pub hits: Vec<(Rect, Hit)>,
    pub screen_area: Rect,
    pub quit: bool,
    pub external: Option<External>,
    /// Novo título da janela do terminal a aplicar.
    pub title: Option<String>,
}

pub fn list_macros() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(config::macros_dir())
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        Some(rest) => platform::home_dir().join(rest),
        None if p == "~" => platform::home_dir(),
        None => PathBuf::from(p),
    }
}

/// "host", "host:porta" → perfil novo com as predefinições.
pub fn profile_from_target(target: &str) -> ConnectionProfile {
    let mut p = ConnectionProfile::default();
    match target.rsplit_once(':') {
        Some((h, port)) if !h.contains(':') && port.parse::<u16>().is_ok() => {
            p.host = h.to_string();
            p.port = port.parse().unwrap_or(23);
        }
        _ => p.host = target.to_string(),
    }
    p.name = p.host.clone();
    p
}

impl App {
    pub fn new(settings: AppSettings, lang: Language, palette: Palette, colors: ColorMode, ascii: bool, strict: bool) -> App {
        App {
            lang,
            palette,
            colors,
            ascii,
            strict,
            settings,
            profile: None,
            session: None,
            dirty: Arc::new(AtomicBool::new(true)),
            warning: Arc::new(Mutex::new(None)),
            message: None,
            highlight_fields: false,
            show_hints: true,
            trace: None,
            pending_macro: None,
            macro_cancel: Arc::new(AtomicBool::new(false)),
            recorder: MacroRecorder::default(),
            menu: None,
            dialog: None,
            hits: Vec::new(),
            screen_area: Rect::default(),
            quit: false,
            external: None,
            title: Some("TN3270".into()),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.is_connected())
    }

    pub fn insert_mode(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.with_screen(|b| b.insert_mode))
    }

    fn save_settings(&mut self) {
        self.settings.language = self.lang;
        self.settings.palette = self.palette;
        self.settings.strict_keyboard_lock = self.strict;
        if let Err(e) = config::save(&self.settings) {
            self.message = Some(e.to_string());
        }
    }

    // ------------------------------------------------------------------ sessão

    /// `remember` = guardar como perfil e marcar como último usado.
    pub fn connect(&mut self, profile: ConnectionProfile, remember: bool) {
        if let Some(s) = self.session.take() {
            s.disconnect();
        }
        let d = self.dirty.clone();
        let w = self.warning.clone();
        *self.warning.lock().unwrap() = None;
        let session = Session::start(
            SessionOptions { dft_buffer_size: self.settings.dft_buffer_size, ..profile.to_options(self.strict) },
            Arc::new(move |e| {
                match e {
                    SessionEvent::Message(m) => *w.lock().unwrap() = Some(m),
                    SessionEvent::Alarm => {
                        let _ = io::stdout().write_all(b"\x07");
                    }
                    _ => {}
                }
                d.store(true, Ordering::Relaxed);
            }),
        );
        session.set_trace(self.trace.clone());
        self.title = Some(format!("TN3270 · {}", profile.host));
        if remember && !profile.name.is_empty() {
            self.settings.upsert_profile(profile.clone());
            self.save_settings();
        }
        self.session = Some(session);
        self.profile = Some(profile);
        self.message = None;
    }

    fn beep(&self) {
        let _ = io::stdout().write_all(b"\x07");
        let _ = io::stdout().flush();
    }

    fn send_aid(&mut self, code: u8) {
        let Some(s) = &self.session else { return };
        if s.send_aid(code) {
            self.recorder.aid(code);
        } else {
            self.beep();
        }
    }

    fn local(&mut self, key: Option<MacroKey>, f: impl FnOnce(&mut ScreenBuffer) -> InputResult) {
        let Some(s) = &self.session else { return };
        if s.with_screen(f) == InputResult::Accepted {
            if let Some(k) = key {
                self.recorder.key(k);
            }
        } else {
            self.beep();
        }
    }

    fn nav(&mut self, key: Option<MacroKey>, f: impl FnOnce(&mut ScreenBuffer)) {
        self.local(key, |s| {
            f(s);
            InputResult::Accepted
        });
    }

    fn type_char(&mut self, ch: char) {
        let Some(s) = &self.session else { return };
        if s.with_screen(|b| b.type_character(ch)) == InputResult::Accepted {
            self.recorder.character(ch);
        } else {
            self.beep();
        }
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(d) = self.dialog.as_mut() {
            d.paste(text);
            return;
        }
        if !self.is_connected() {
            return;
        }
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.nav(Some(MacroKey::NewLine), |s| s.new_line());
            }
            for ch in line.chars().filter(|c| !c.is_control()) {
                self.type_char(ch);
            }
        }
    }

    fn toggle_trace(&mut self) {
        if self.trace.take().is_some() {
            if let Some(s) = &self.session {
                s.set_trace(None);
            }
            self.message = Some(tr(self.lang, "LogStopped").into());
            return;
        }
        let path = config::logs_dir().join(format!("trace-{}.log", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        match TrafficLogger::create(&path) {
            Ok(l) => {
                let l = Arc::new(l);
                if let Some(s) = &self.session {
                    s.set_trace(Some(l.clone()));
                }
                self.trace = Some(l);
                self.message = Some(trf(self.lang, "LogStarted", &[&path.display()]));
            }
            Err(e) => self.message = Some(e.to_string()),
        }
    }

    fn screen_text(&self) -> Option<String> {
        self.session.as_ref().map(|s| s.screen_text().lines().map(str::trim_end).collect::<Vec<_>>().join("\n") + "\n")
    }

    /// Copia o ecrã para a área de transferência através do terminal (OSC 52; funciona também por SSH).
    fn copy_osc52(&mut self) {
        let Some(text) = self.screen_text() else { return };
        let seq = format!("\x1b]52;c;{}\x07", base64(text.as_bytes()));
        // Dentro do tmux é preciso o passthrough
        let seq = if std::env::var_os("TMUX").is_some() { format!("\x1bPtmux;{}\x1b\\", seq.replace('\x1b', "\x1b\x1b")) } else { seq };
        let _ = io::stdout().write_all(seq.as_bytes());
        let _ = io::stdout().flush();
        self.message = Some(tr(self.lang, "ScreenCopied").into());
    }

    pub fn start_macro_if_ready(&mut self) {
        let Some(session) = self.session.clone() else { return };
        if self.pending_macro.is_none() || !session.is_connected() || session.keyboard_lock() != KeyboardLock::Unlocked {
            return;
        }
        let script = self.pending_macro.take().unwrap();
        let cancel = self.macro_cancel.clone();
        let warning = self.warning.clone();
        let lang = self.lang;
        let dirty = self.dirty.clone();
        std::thread::spawn(move || {
            let msg = match macros::execute(&script, &session, &cancel) {
                Ok(()) => tr(lang, "MacroDone").to_string(),
                Err(e) => trf(lang, "MacroFailed", &[&e]),
            };
            *warning.lock().unwrap() = Some(msg);
            dirty.store(true, Ordering::Relaxed);
        });
    }

    // ------------------------------------------------------------------ diálogos

    fn input(&mut self, title: &str, prompt: &str, initial: &str, on_enter: fn(String) -> Action) {
        self.dialog = Some(Dialog::Input {
            title: title.trim_end_matches('…').to_string(),
            prompt: prompt.to_string(),
            input: TextInput::new(initial),
            on_enter,
        });
    }

    fn viewer(&mut self, title: &str, text: &str) {
        self.dialog = Some(Dialog::Viewer { title: title.to_string(), lines: text.lines().map(String::from).collect(), scroll: 0 });
    }

    fn open_profiles(&mut self) {
        let items: Vec<_> = self
            .settings
            .profiles
            .iter()
            .map(|p| {
                let detail = format!("{}:{}{}", p.host, p.port, if p.use_tls { " TLS" } else { "" });
                (p.name.clone(), detail, Action::ConnectProfile(p.name.clone()))
            })
            .collect();
        let sel = self.settings.last_profile.as_ref().and_then(|n| items.iter().position(|i| &i.0 == n)).unwrap_or(0);
        self.dialog = Some(Dialog::List {
            kind: ListKind::Profiles,
            title: tr(self.lang, "TuiSavedConnections").trim_end_matches('…').to_string(),
            items,
            empty: tr(self.lang, "MenuNoRecent").to_string(),
            sel,
        });
    }

    fn connect_form(&mut self, p: &ConnectionProfile) {
        self.dialog = Some(Dialog::Connect(ConnectForm::new(p, tr(self.lang, "HostRequired"))));
    }

    /// Ecrã inicial quando o programa arranca sem host.
    pub fn open_start_dialog(&mut self) {
        if self.settings.profiles.is_empty() {
            self.connect_form(&ConnectionProfile::default());
        } else {
            self.open_profiles();
        }
    }

    // ------------------------------------------------------------------ ações

    pub fn perform(&mut self, action: Action) {
        self.menu = None;
        let l = self.lang;
        match action {
            Action::NewConnection => self.connect_form(&ConnectionProfile::default()),
            Action::SavedConnections => self.open_profiles(),
            Action::SaveScreen => {
                let path = platform::documents_dir().join(format!("tn3270-screen-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S")));
                self.input(tr(l, "MenuSaveScreen"), tr(l, "TuiSaveScreenPrompt"), &path.display().to_string(), Action::SaveScreenTo);
            }
            Action::SaveScreenTo(p) => {
                let path = expand_home(&p);
                let text = self.screen_text().unwrap_or_default();
                self.message = Some(match std::fs::write(&path, text) {
                    Ok(()) => trf(l, "ScreenSaved", &[&path.display()]),
                    Err(e) => format!("{}: {e}", path.display()),
                });
            }
            Action::CopyScreen => self.copy_osc52(),
            Action::PipeScreen => {
                if self.session.is_some() {
                    self.input(tr(l, "TuiPipeScreen"), tr(l, "TuiPipePrompt"), "", Action::Pipe);
                }
            }
            Action::Pipe(cmd) => {
                if let Some(text) = self.screen_text() {
                    self.external = Some(External::Command { cmd, stdin: Some(text) });
                }
            }
            Action::Shell(cmd) => self.external = Some(External::Command { cmd, stdin: None }),
            Action::OpenShell => self.external = Some(External::Shell),
            Action::Quit => {
                if self.is_connected() {
                    self.dialog = Some(Dialog::Quit { yes: true });
                } else {
                    self.quit = true;
                }
            }
            Action::QuitNow => self.quit = true,
            Action::Reconnect => {
                if let Some(p) = self.profile.clone() {
                    self.connect(p, false);
                }
            }
            Action::Disconnect => {
                if let Some(s) = &self.session {
                    s.disconnect();
                }
            }
            Action::TrafficLog => self.toggle_trace(),
            Action::ToggleStrict => {
                self.strict = !self.strict;
                self.save_settings();
            }
            Action::Aid(code) => self.send_aid(code),
            Action::Attn => {
                if let Some(s) = &self.session {
                    s.send_attention();
                }
            }
            Action::Reset => self.nav(Some(MacroKey::Reset), |s| s.reset_keyboard()),
            Action::EraseEof => self.local(Some(MacroKey::EraseEof), |s| s.erase_to_end_of_field()),
            Action::EraseInput => self.local(Some(MacroKey::EraseInput), |s| s.erase_input()),
            Action::FieldExit => self.local(Some(MacroKey::FieldExit), |s| s.field_exit()),
            Action::NewLine => self.nav(Some(MacroKey::NewLine), |s| s.new_line()),
            Action::ToggleInsert => self.nav(None, |s| s.toggle_insert_mode()),
            Action::PfKeypad => {
                if self.is_connected() {
                    self.dialog = Some(Dialog::Keypad { sel: 0 });
                }
            }
            Action::ToggleHighlight => self.highlight_fields = !self.highlight_fields,
            Action::ToggleHints => self.show_hints = !self.show_hints,
            Action::SetPalette(p) => {
                self.palette = p;
                self.save_settings();
            }
            Action::ChooseLanguage => {
                let items = Language::ALL
                    .iter()
                    .map(|lg| (lg.native_name().to_string(), lg.code().to_string(), Action::SetLanguage(*lg)))
                    .collect();
                let sel = Language::ALL.iter().position(|x| *x == self.lang).unwrap_or(0);
                self.dialog = Some(Dialog::List {
                    kind: ListKind::Languages,
                    title: tr(l, "TuiLanguageMenu").trim_end_matches('…').to_string(),
                    items,
                    empty: String::new(),
                    sel,
                });
            }
            Action::SetLanguage(lg) => {
                self.lang = lg;
                self.save_settings();
            }
            Action::FtSend | Action::FtReceive => {
                if self.is_connected() {
                    let dir = if action == Action::FtSend { Direction::Send } else { Direction::Receive };
                    self.dialog = Some(Dialog::Transfer(TransferForm::new(self.settings.file_transfer.clone(), dir)));
                }
            }
            Action::StartTransfer(req) => {
                self.settings.file_transfer = (*req).clone();
                self.save_settings();
                let result = match &self.session {
                    Some(s) => s.start_transfer((*req).clone()),
                    None => Err(TransferStartError::NotConnected),
                };
                match result {
                    Ok(handle) => self.dialog = Some(Dialog::TransferProgress(handle)),
                    Err(e) => {
                        let mut form = TransferForm::from_request((*req).clone());
                        form.error = Some(crate::ft_form::start_error_text(l, &e));
                        self.dialog = Some(Dialog::Transfer(form));
                    }
                }
            }
            Action::MacroRecord => {
                if self.recorder.is_recording() {
                    let name = format!("macro-{}", chrono::Local::now().format("%Y%m%d-%H%M"));
                    self.input(tr(l, "MenuMacroStop"), tr(l, "TuiMacroNamePrompt"), &name, Action::SaveMacro);
                } else if self.is_connected() {
                    self.recorder.start();
                }
            }
            Action::SaveMacro(name) => {
                let name = name.trim_end_matches(".json").to_string();
                let script = self.recorder.stop(&name);
                let dir = config::macros_dir();
                let path = dir.join(format!("{name}.json"));
                let result = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, script.to_json()));
                self.message = Some(match result {
                    Ok(()) => trf(l, "MacroSaved", &[&path.display()]),
                    Err(e) => e.to_string(),
                });
            }
            Action::MacroPlay => {
                let items: Vec<_> = list_macros()
                    .into_iter()
                    .map(|p| {
                        (p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), String::new(), Action::RunMacroFile(p))
                    })
                    .collect();
                self.dialog = Some(Dialog::List {
                    kind: ListKind::Macros,
                    title: tr(l, "TuiMacroPickTitle").to_string(),
                    items,
                    empty: trf(l, "TuiNoMacros", &[&config::macros_dir().display()]),
                    sel: 0,
                });
            }
            Action::RunMacroFile(path) => {
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|j| MacroScript::from_json(&j)) {
                    Ok(m) => {
                        self.pending_macro = Some(m);
                        self.start_macro_if_ready();
                    }
                    Err(e) => self.message = Some(trf(l, "MacroFailed", &[&e])),
                }
            }
            Action::CommandPalette => self.dialog = Some(Dialog::Palette { input: TextInput::default(), sel: 0 }),
            Action::ConfigPaths => {
                let text = trf(
                    l,
                    "TuiConfigPaths",
                    &[&config::settings_path().display(), &config::macros_dir().display(), &config::logs_dir().display()],
                );
                self.viewer(tr(l, "TuiConfigPathsMenu"), &text);
            }
            Action::OpenUrl(url) => {
                platform::open(&url);
                self.message = Some(url);
            }
            Action::Help(tab) => self.dialog = Some(Dialog::Help { tab, scroll: 0 }),
            Action::OpenMenu(i) => {
                let menus = self.menus();
                let i = i.min(menus.len() - 1);
                self.menu = Some(MenuState { menu: i, item: menus[i].first_enabled() });
            }
            Action::Connect(p) => self.connect(*p, true),
            Action::ConnectTo(target) => {
                let p = profile_from_target(&target);
                self.connect(p, false);
            }
            Action::ConnectProfile(name) => {
                if let Some(p) = self.settings.profile(&name).cloned() {
                    self.connect(p, true);
                }
            }
            Action::EditProfile(name) => {
                if let Some(p) = self.settings.profile(&name).cloned() {
                    self.connect_form(&p);
                }
            }
            Action::DeleteProfile(name) => {
                self.settings.profiles.retain(|p| p.name != name);
                if self.settings.last_profile.as_deref() == Some(name.as_str()) {
                    self.settings.last_profile = None;
                }
                self.save_settings();
                self.open_profiles();
            }
        }
    }

    // ------------------------------------------------------------------ teclado

    fn ctrl_shortcut(&mut self, c: char) -> bool {
        let action = match c {
            'q' | 'c' => Action::Quit,
            'a' | ' ' => Action::OpenMenu(0),
            'p' => Action::CommandPalette,
            'g' => Action::Help(HelpTab::Keys),
            'n' => Action::NewConnection,
            'z' => Action::OpenShell,
            'o' => Action::CopyScreen,
            's' => Action::SaveScreen,
            'w' => Action::TrafficLog,
            'f' => Action::ToggleHighlight,
            'l' => Action::Aid(aid::CLEAR),
            'r' => Action::Reset,
            't' => Action::Attn,
            'y' => Action::Aid(aid::SYSREQ),
            'e' => Action::EraseEof,
            'u' => Action::EraseInput,
            'k' => Action::FieldExit,
            'j' => Action::NewLine,
            '\\' | '4' => Action::PipeScreen,
            _ => return false,
        };
        self.perform(action);
        true
    }

    fn menu_key(&mut self, k: &KeyEvent, alt: bool) {
        let Some(mut st) = self.menu else { return };
        let menus = self.menus();
        let n = menus.len();
        match k.code {
            KeyCode::Esc => self.menu = None,
            KeyCode::Char(c) if k.modifiers.contains(KeyModifiers::CONTROL) && matches!(c.to_ascii_lowercase(), 'a' | ' ') => {
                self.menu = None
            }
            KeyCode::Char(c) if k.modifiers.contains(KeyModifiers::CONTROL) && matches!(c.to_ascii_lowercase(), 'q' | 'c') => {
                self.perform(Action::Quit)
            }
            KeyCode::Left => {
                st.menu = (st.menu + n - 1) % n;
                st.item = menus[st.menu].first_enabled();
                self.menu = Some(st);
            }
            KeyCode::Right | KeyCode::Tab => {
                st.menu = (st.menu + 1) % n;
                st.item = menus[st.menu].first_enabled();
                self.menu = Some(st);
            }
            KeyCode::Up => {
                st.item = menus[st.menu].step(st.item, -1);
                self.menu = Some(st);
            }
            KeyCode::Down => {
                st.item = menus[st.menu].step(st.item, 1);
                self.menu = Some(st);
            }
            KeyCode::Home => {
                st.item = menus[st.menu].first_enabled();
                self.menu = Some(st);
            }
            KeyCode::End => {
                st.item = menus[st.menu].step(menus[st.menu].first_enabled(), -1);
                self.menu = Some(st);
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(Some(it)) = menus[st.menu].items.get(st.item).filter(|i| i.as_ref().is_some_and(|i| i.enabled)) {
                    self.perform(it.action.clone());
                }
            }
            KeyCode::Char(c) => {
                let c = c.to_lowercase().next().unwrap_or(c);
                if alt {
                    if let Some(i) = menus.iter().position(|m| m.hotkey().is_some_and(|h| h.0 == c)) {
                        self.perform(Action::OpenMenu(i));
                    }
                    return;
                }
                // Salta para o próximo item começado por essa letra
                let items = &menus[st.menu].items;
                let len = items.len();
                for off in 1..=len {
                    let j = (st.item + off) % len;
                    if let Some(it) = items[j].as_ref().filter(|i| i.enabled) {
                        if it.label.chars().next().and_then(|x| x.to_lowercase().next()) == Some(c) {
                            st.item = j;
                            self.menu = Some(st);
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub fn handle_key(&mut self, k: KeyEvent) {
        if k.kind == KeyEventKind::Release {
            return;
        }
        let k = normalize_key(k);
        if let Some(mut d) = self.dialog.take() {
            match d.handle_key(&k, self) {
                Outcome::Keep => self.dialog = Some(d),
                Outcome::Close => {}
                Outcome::Act(a) => self.perform(a),
            }
            return;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        // No Windows o AltGr chega como Ctrl+Alt: '@', '€', '[', ']', '{', '}' nos teclados PT/ES/FR
        let altgr = ctrl && alt && matches!(k.code, KeyCode::Char(_));
        if self.menu.is_some() {
            self.menu_key(&k, alt && !altgr);
            return;
        }
        if ctrl && !altgr {
            if let KeyCode::Char(c) = k.code {
                // Ctrl+letra sem atalho não escreve a letra no ecrã
                self.ctrl_shortcut(c.to_ascii_lowercase());
                return;
            }
        }
        if alt && !ctrl {
            if let KeyCode::Char(c) = k.code {
                let c = c.to_lowercase().next().unwrap_or(c);
                if let Some(i) = self.menus().iter().position(|m| m.hotkey().is_some_and(|h| h.0 == c)) {
                    self.perform(Action::OpenMenu(i));
                    return;
                }
            }
        }
        self.message = None;

        // Sem sessão ativa: Enter liga / volta a ligar
        match self.session.as_ref().map(|s| s.state()) {
            None => {
                if k.code == KeyCode::Enter {
                    self.open_start_dialog();
                }
                return;
            }
            Some(SessionState::Disconnected) => {
                if k.code == KeyCode::Enter {
                    self.perform(Action::Reconnect);
                }
                return;
            }
            Some(SessionState::Connecting | SessionState::Negotiating) => return,
            _ => {}
        }

        match k.code {
            KeyCode::Enter if shift => self.perform(Action::NewLine),
            KeyCode::Enter => self.send_aid(aid::ENTER),
            KeyCode::F(n @ 1..=3) if alt => self.send_aid([aid::PA1, aid::PA2, aid::PA3][(n - 1) as usize]),
            KeyCode::F(n @ 1..=12) if !alt => self.send_aid(aid::pf(n + if shift { 12 } else { 0 }).unwrap_or(aid::ENTER)),
            KeyCode::F(n @ 13..=24) => self.send_aid(aid::pf(n).unwrap_or(aid::ENTER)),
            KeyCode::Char(c @ '1'..='3') if alt && !altgr => self.send_aid([aid::PA1, aid::PA2, aid::PA3][(c as u8 - b'1') as usize]),
            KeyCode::PageUp => self.send_aid(aid::pf(7).unwrap()),
            KeyCode::PageDown => self.send_aid(aid::pf(8).unwrap()),
            KeyCode::Esc => self.perform(Action::Reset),
            KeyCode::Tab => self.nav(Some(MacroKey::Tab), |s| s.tab()),
            KeyCode::BackTab => self.nav(Some(MacroKey::BackTab), |s| s.back_tab()),
            KeyCode::Home => self.nav(Some(MacroKey::Home), |s| s.home()),
            KeyCode::End => self.nav(None, |s| s.field_end_key()),
            KeyCode::Left => self.nav(None, |s| s.move_cursor(0, -1)),
            KeyCode::Right => self.nav(None, |s| s.move_cursor(0, 1)),
            KeyCode::Up => self.nav(None, |s| s.move_cursor(-1, 0)),
            KeyCode::Down => self.nav(None, |s| s.move_cursor(1, 0)),
            KeyCode::Backspace => self.local(None, |s| s.erase_backward()),
            KeyCode::Delete => self.local(None, |s| s.delete_character()),
            KeyCode::Insert => self.perform(Action::ToggleInsert),
            KeyCode::Char(c) if !alt || altgr => self.type_char(c),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ rato

    fn hit_at(&self, col: u16, row: u16) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| col >= r.x && row >= r.y && col < r.x + r.width && row < r.y + r.height)
            .map(|(_, h)| h.clone())
    }

    pub fn handle_mouse(&mut self, m: MouseEvent) {
        let hit = self.hit_at(m.column, m.row);
        if let Some(mut d) = self.dialog.take() {
            let dh = match &hit {
                Some(Hit::Dialog(x)) => *x,
                _ => None,
            };
            let outcome = match m.kind {
                MouseEventKind::Down(MouseButton::Left) | MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                    d.handle_mouse(dh, m.kind, self)
                }
                _ => Outcome::Keep,
            };
            match outcome {
                Outcome::Keep => self.dialog = Some(d),
                Outcome::Close => {}
                Outcome::Act(a) => self.perform(a),
            }
            return;
        }
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => match hit {
                Some(Hit::MenuTitle(i)) => {
                    if self.menu.is_some_and(|s| s.menu == i) {
                        self.menu = None;
                    } else {
                        self.perform(Action::OpenMenu(i));
                    }
                }
                Some(Hit::MenuItem(i, j)) => {
                    let action =
                        self.menus().get(i).and_then(|menu| menu.items.get(j).and_then(|it| it.as_ref().map(|it| it.action.clone())));
                    self.menu = None;
                    if let Some(a) = action {
                        self.perform(a);
                    }
                }
                Some(Hit::Hint(a)) => self.perform(a),
                Some(Hit::Dialog(_)) => {}
                Some(Hit::Screen) if self.menu.is_none() => self.click_screen(m.column, m.row),
                _ => self.menu = None,
            },
            MouseEventKind::Moved => {
                if let Some(st) = self.menu.as_mut() {
                    match hit {
                        Some(Hit::MenuItem(i, j)) if i == st.menu => st.item = j,
                        Some(Hit::MenuTitle(i)) if i != st.menu => self.perform(Action::OpenMenu(i)),
                        _ => {}
                    }
                }
            }
            MouseEventKind::ScrollDown if self.menu.is_none() && hit == Some(Hit::Screen) => self.nav(Some(MacroKey::Tab), |s| s.tab()),
            MouseEventKind::ScrollUp if self.menu.is_none() && hit == Some(Hit::Screen) => {
                self.nav(Some(MacroKey::BackTab), |s| s.back_tab())
            }
            _ => {}
        }
    }

    fn click_screen(&mut self, col: u16, row: u16) {
        let Some(s) = &self.session else {
            self.open_start_dialog();
            return;
        };
        if !s.is_connected() {
            return;
        }
        let a = self.screen_area;
        let (row, col) = ((row - a.y) as usize, (col - a.x) as usize);
        let line = s.snapshot().row_text(row);
        match hotspot::find(&line, col).map(|h| h.action) {
            Some(HotspotAction::Aid(code)) => self.send_aid(code),
            Some(HotspotAction::Url(url)) => platform::open(&url),
            None => {
                s.with_screen(|b| b.set_cursor(row, col));
                self.recorder.cursor(row, col);
            }
        }
    }
}

/// Muitos terminais (PuTTY, consolas antigas, alguns xterm) enviam Backspace como Ctrl+H (0x08)
/// ou como o caractere DEL: trata-os todos como Backspace.
fn normalize_key(k: KeyEvent) -> KeyEvent {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    match k.code {
        KeyCode::Char('h' | 'H') if ctrl && !alt => KeyEvent::new_with_kind(KeyCode::Backspace, KeyModifiers::NONE, k.kind),
        KeyCode::Char('\x08' | '\x7f') => KeyEvent::new_with_kind(KeyCode::Backspace, KeyModifiers::NONE, k.kind),
        _ => k,
    }
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[((n >> (18 - 6 * i)) & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::Action;
    use ratatui::crossterm::event::KeyEvent;

    fn app() -> App {
        App::new(AppSettings::default(), Language::PtPt, Palette::Color3279, ColorMode::True, false, false)
    }

    fn key(code: KeyCode, m: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, m)
    }

    #[test]
    fn quit_without_session_is_immediate_case_insensitive() {
        let mut a = app();
        a.handle_key(key(KeyCode::Char('Q'), KeyModifiers::CONTROL));
        assert!(a.quit);
        let mut a = app();
        a.handle_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(a.quit);
    }

    #[test]
    fn quit_from_any_dialog_and_menu() {
        let mut a = app();
        a.perform(Action::Help(HelpTab::About));
        a.handle_key(key(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(a.quit);
        let mut a = app();
        a.perform(Action::OpenMenu(0));
        a.handle_key(key(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(a.quit);
    }

    #[test]
    fn menu_navigation_reaches_exit() {
        let mut a = app();
        a.handle_key(key(KeyCode::Char('f'), KeyModifiers::ALT));
        assert_eq!(a.menu.map(|m| m.menu), Some(0));
        // "Sair" é o último item do menu Ficheiro
        a.handle_key(key(KeyCode::Up, KeyModifiers::NONE));
        a.handle_key(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(a.quit);
    }

    #[test]
    fn palette_runs_actions() {
        let mut a = app();
        a.handle_key(key(KeyCode::Char('p'), KeyModifiers::CONTROL));
        for c in "sobre".chars() {
            a.handle_key(key(KeyCode::Char(c), KeyModifiers::NONE));
        }
        a.handle_key(key(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(a.dialog, Some(Dialog::Help { tab: HelpTab::About, .. })));
    }

    #[test]
    fn backspace_variants_and_unmapped_ctrl() {
        assert_eq!(normalize_key(key(KeyCode::Char('h'), KeyModifiers::CONTROL)).code, KeyCode::Backspace);
        assert_eq!(normalize_key(key(KeyCode::Char('\x7f'), KeyModifiers::NONE)).code, KeyCode::Backspace);
        assert_eq!(normalize_key(key(KeyCode::Backspace, KeyModifiers::NONE)).code, KeyCode::Backspace);
        // Ctrl+H num campo de texto de um diálogo apaga à esquerda
        let mut a = app();
        a.perform(Action::CommandPalette);
        for c in "pf3".chars() {
            a.handle_key(key(KeyCode::Char(c), KeyModifiers::NONE));
        }
        a.handle_key(key(KeyCode::Char('h'), KeyModifiers::CONTROL));
        match &a.dialog {
            Some(Dialog::Palette { input, .. }) => assert_eq!(input.text(), "pf"),
            _ => panic!("palette closed"),
        }
    }

    #[test]
    fn targets_and_base64() {
        let p = profile_from_target("mvs.example.com:3270");
        assert_eq!((p.host.as_str(), p.port), ("mvs.example.com", 3270));
        assert_eq!(base64(b"TN3270"), "VE4zMjcw");
        assert_eq!(expand_home("~/x.txt"), platform::home_dir().join("x.txt"));
    }
}
