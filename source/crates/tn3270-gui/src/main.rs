//! `tn3270-gui` – emulador TN3270/TN3270E gráfico (egui/eframe).

// Windows: sem janela de consola nas versões de release
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ft_dialog;
mod view;

use egui::{Color32, Event, Key, Modifiers, RichText, ViewportCommand};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tn3270_core::config::{self, AppSettings, ConnectionProfile, Palette};
use tn3270_core::consts::aid;
use tn3270_core::ft::{Direction, TransferHandle};
use tn3270_core::hotspot::HotspotAction;
use tn3270_core::i18n::{tr, trf, Language};
use tn3270_core::macros::{self, MacroKey, MacroRecorder, MacroScript};
use tn3270_core::platform;
use tn3270_core::session::SessionOptions;
use tn3270_core::trace_log::TrafficLogger;
use tn3270_core::{CodePage, InputResult, KeyboardLock, ScreenBuffer, ScreenModel, Session, SessionEvent, SessionState};
use view::{ContextLabels, TerminalView, ViewEvent, ViewOptions};

/// Windows: Direct3D 12 via wgpu (funciona em VMs e RDP sem OpenGL 3).
/// `TN3270_RENDERER=glow` força OpenGL.
#[cfg(any(windows, feature = "wgpu"))]
fn default_renderer() -> eframe::Renderer {
    match std::env::var("TN3270_RENDERER").as_deref() {
        Ok("glow") | Ok("opengl") => eframe::Renderer::Glow,
        _ => eframe::Renderer::Wgpu,
    }
}

#[cfg(not(any(windows, feature = "wgpu")))]
fn default_renderer() -> eframe::Renderer {
    eframe::Renderer::Glow
}

fn main() -> eframe::Result {
    let settings = config::load();
    let arg = std::env::args().nth(1);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 760.0])
            .with_min_inner_size([640.0, 420.0])
            .with_app_id("tn3270-gui")
            .with_title(tr(settings.language, "AppTitle"))
            .with_icon(egui::IconData { rgba: include_bytes!("icon-64.rgba").to_vec(), width: 64, height: 64 }),
        renderer: default_renderer(),
        ..Default::default()
    };
    eframe::run_native("tn3270-gui", options, Box::new(move |cc| Ok(Box::new(GuiApp::new(cc, settings, arg)))))
}

// ---------------------------------------------------------------------- diálogos

struct ConnectionForm {
    name: String,
    host: String,
    port: String,
    lu: String,
    model: ScreenModel,
    code_page: CodePage,
    color: bool,
    tn3270e: bool,
    tls: bool,
    untrusted: bool,
    error: Option<String>,
}

impl ConnectionForm {
    fn from_profile(p: &ConnectionProfile) -> Self {
        ConnectionForm {
            name: p.name.clone(),
            host: p.host.clone(),
            port: p.port.to_string(),
            lu: p.lu_name.clone().unwrap_or_default(),
            model: p.model,
            code_page: p.code_page,
            color: p.extended_color,
            tn3270e: p.enable_tn3270e,
            tls: p.use_tls,
            untrusted: p.allow_untrusted,
            error: None,
        }
    }

    fn to_profile(&self, keepalive_secs: u64) -> ConnectionProfile {
        let host = self.host.trim().to_string();
        let name = if self.name.trim().is_empty() { host.clone() } else { self.name.trim().to_string() };
        ConnectionProfile {
            name,
            port: self.port.trim().parse().unwrap_or(if self.tls { 992 } else { 23 }),
            host,
            use_tls: self.tls,
            allow_untrusted: self.tls && self.untrusted,
            lu_name: Some(self.lu.trim().to_ascii_uppercase()).filter(|l| !l.is_empty()),
            model: self.model,
            code_page: self.code_page,
            extended_color: self.color,
            enable_tn3270e: self.tn3270e,
            keepalive_secs,
        }
    }
}

enum PathPurpose {
    SaveScreen,
    SaveMacro(MacroScript),
    RunMacro,
    ExportConfig,
    ImportConfig,
}

enum Dialog {
    Connection(ConnectionForm),
    Message { title: String, text: String },
    About { text: String },
    Path { purpose: PathPurpose, path: String, error: Option<String> },
    ConfirmReset,
    Transfer(ft_dialog::TransferForm),
    TransferProgress(TransferHandle),
}

// ---------------------------------------------------------------------- aplicação

struct GuiApp {
    settings: AppSettings,
    ctx: egui::Context,
    session: Option<Session>,
    profile: Option<ConnectionProfile>,
    warning: Arc<Mutex<Option<String>>>,
    toast: Option<(String, Instant)>,
    recorder: MacroRecorder,
    macro_cancel: Arc<AtomicBool>,
    trace: Option<Arc<TrafficLogger>>,
    highlight_fields: bool,
    view: TerminalView,
    dialog: Option<Dialog>,
    title: String,
    skip_text: bool,
    /// Havia um menu/popup aberto no fim da última passagem (o teclado pertence-lhe).
    popup_open: bool,
    /// Foi pedido "Colar": o evento Paste chega na frame seguinte, eventualmente com um menu ainda aberto.
    paste_pending: bool,
}

impl GuiApp {
    fn new(cc: &eframe::CreationContext<'_>, settings: AppSettings, arg: Option<String>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let mut app = GuiApp {
            settings,
            ctx: cc.egui_ctx.clone(),
            session: None,
            profile: None,
            warning: Arc::new(Mutex::new(None)),
            toast: None,
            recorder: MacroRecorder::default(),
            macro_cancel: Arc::new(AtomicBool::new(false)),
            trace: None,
            highlight_fields: false,
            view: TerminalView::default(),
            dialog: None,
            title: String::new(),
            skip_text: false,
            popup_open: false,
            paste_pending: false,
        };
        // Argumento: nome de perfil ou host[:porta]
        match arg {
            Some(a) => {
                let profile = app.settings.profile(&a).cloned().unwrap_or_else(|| {
                    let (host, port) = match a.rsplit_once(':') {
                        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap_or(23)),
                        _ => (a.clone(), 23),
                    };
                    ConnectionProfile { name: host.clone(), host, port, ..Default::default() }
                });
                app.connect(profile);
            }
            None => app.open_connection_dialog(),
        }
        app
    }

    fn lang(&self) -> Language {
        self.settings.language
    }

    fn t(&self, key: &'static str) -> &'static str {
        tr(self.settings.language, key)
    }

    fn save_settings(&self) {
        let _ = config::save(&self.settings);
    }

    fn notify(&mut self, text: String) {
        self.toast = Some((text, Instant::now()));
    }

    // ------------------------------------------------------------------ ligação

    fn open_connection_dialog(&mut self) {
        let base = self.settings.last_profile.as_deref().and_then(|n| self.settings.profile(n)).cloned().unwrap_or_default();
        self.dialog = Some(Dialog::Connection(ConnectionForm::from_profile(&base)));
    }

    fn connect(&mut self, profile: ConnectionProfile) {
        self.disconnect();
        *self.warning.lock().unwrap() = None;
        let ctx = self.ctx.clone();
        let warning = self.warning.clone();
        let session = Session::start(
            SessionOptions { dft_buffer_size: self.settings.dft_buffer_size, ..profile.to_options(self.settings.strict_keyboard_lock) },
            Arc::new(move |e| {
                if let SessionEvent::Message(m) = e {
                    *warning.lock().unwrap() = Some(m);
                }
                ctx.request_repaint();
            }),
        );
        if let Some(t) = &self.trace {
            t.note(&format!("Connecting to {}:{} ({})", profile.host, profile.port, session.options().terminal_type()));
        }
        session.set_trace(self.trace.clone());
        self.session = Some(session);
        self.profile = Some(profile);
    }

    fn disconnect(&mut self) {
        self.macro_cancel.store(true, Ordering::Relaxed);
        if let Some(s) = self.session.take() {
            s.disconnect();
        }
        self.macro_cancel = Arc::new(AtomicBool::new(false));
    }

    // ------------------------------------------------------------------ ações

    fn send_aid(&mut self, code: u8) {
        self.view.clear_selection();
        if let Some(s) = &self.session {
            if s.send_aid(code) {
                self.recorder.aid(code);
            }
        }
    }

    fn local(&mut self, key: Option<MacroKey>, f: impl FnOnce(&mut ScreenBuffer) -> InputResult) {
        self.view.clear_selection();
        if let Some(s) = &self.session {
            if s.with_screen(f) == InputResult::Accepted {
                if let Some(k) = key {
                    self.recorder.key(k);
                }
            }
        }
    }

    fn nav(&mut self, key: Option<MacroKey>, f: impl FnOnce(&mut ScreenBuffer)) {
        self.local(key, |s| {
            f(s);
            InputResult::Accepted
        });
    }

    fn type_text(&mut self, text: &str) {
        let Some(s) = &self.session else { return };
        for ch in text.chars().filter(|c| !c.is_control()) {
            if s.with_screen(|b| b.type_character(ch)) != InputResult::Accepted {
                break;
            }
            self.recorder.character(ch);
        }
    }

    fn copy(&mut self, append: bool) {
        let Some(s) = &self.session else { return };
        let snap = s.snapshot();
        let mut text = self.view.selected_text(&snap).unwrap_or_else(|| snap.all_text());
        if append {
            // egui não lê a área de transferência a pedido: "anexar" junta ao último texto copiado nesta sessão
            if let Some(prev) = self.ctx.data(|d| d.get_temp::<String>(egui::Id::unique("last_copy"))) {
                text = format!("{prev}\n{text}");
            }
        }
        self.ctx.data_mut(|d| d.insert_temp(egui::Id::unique("last_copy"), text.clone()));
        self.ctx.copy_text(text);
        self.view.clear_selection();
        self.notify(self.t("ScreenCopied").into());
    }

    fn open_transfer(&mut self, direction: Direction) {
        let form = ft_dialog::TransferForm::new(self.settings.file_transfer.clone(), direction, self.settings.dft_buffer_size);
        self.dialog = Some(Dialog::Transfer(form));
    }

    fn request_paste(&mut self, ctx: &egui::Context) {
        self.paste_pending = true;
        ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
    }

    /// Entrega o texto colado pedido por menu (mesmo que um menu/popup ainda esteja a fechar).
    fn deliver_pending_paste(&mut self, ctx: &egui::Context) {
        if !self.paste_pending {
            return;
        }
        let pasted: Vec<String> = ctx.input_mut(|i| {
            let v = i.events.iter().filter_map(|e| if let Event::Paste(t) = e { Some(t.clone()) } else { None }).collect();
            i.events.retain(|e| !matches!(e, Event::Paste(_)));
            v
        });
        for t in pasted {
            self.paste_pending = false;
            self.type_text(&t.replace("\r\n", "\n"));
        }
    }

    fn toggle_trace(&mut self) {
        if self.trace.take().is_some() {
            if let Some(s) = &self.session {
                s.set_trace(None);
            }
            self.notify(self.t("LogStopped").into());
            return;
        }
        let path = config::logs_dir().join(format!("trace-{}.log", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        match TrafficLogger::create(&path) {
            Ok(l) => {
                let l = Arc::new(l);
                if let Some(s) = &self.session {
                    l.note(&format!("Attached to {}:{} ({:?})", s.options().host, s.options().port, s.state()));
                    s.set_trace(Some(l.clone()));
                }
                self.trace = Some(l);
                self.dialog =
                    Some(Dialog::Message { title: self.t("InfoTitle").into(), text: trf(self.lang(), "LogStarted", &[&path.display()]) });
            }
            Err(e) => self.dialog = Some(Dialog::Message { title: self.t("ErrorTitle").into(), text: e.to_string() }),
        }
    }

    fn run_macro(&mut self, script: MacroScript) {
        let Some(session) = self.session.clone().filter(|s| s.is_connected()) else {
            self.dialog = Some(Dialog::Message { title: self.t("InfoTitle").into(), text: self.t("NotConnected").into() });
            return;
        };
        let cancel = self.macro_cancel.clone();
        let warning = self.warning.clone();
        let lang = self.lang();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let msg = match macros::execute(&script, &session, &cancel) {
                Ok(()) => tr(lang, "MacroDone").to_string(),
                Err(e) => trf(lang, "MacroFailed", &[&e]),
            };
            *warning.lock().unwrap() = Some(msg);
            ctx.request_repaint();
        });
    }

    fn open_path_dialog(&mut self, purpose: PathPurpose) {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let path: PathBuf = match &purpose {
            PathPurpose::SaveScreen => platform::documents_dir().join(format!("tn3270-screen-{stamp}.txt")),
            PathPurpose::SaveMacro(_) => config::macros_dir().join(format!("macro-{stamp}.json")),
            PathPurpose::RunMacro => config::macros_dir().join("macro.json"),
            PathPurpose::ExportConfig => platform::documents_dir().join("tn3270-config.json"),
            PathPurpose::ImportConfig => platform::documents_dir().join("tn3270-config.json"),
        };
        self.dialog = Some(Dialog::Path { purpose, path: path.display().to_string(), error: None });
    }

    /// Executa a ação do diálogo de ficheiro. Devolve erro para mostrar no próprio diálogo.
    fn complete_path(&mut self, purpose: PathPurpose, path: &str) -> Result<(), (PathPurpose, String)> {
        let p = PathBuf::from(path);
        if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(dir);
        }
        match purpose {
            PathPurpose::SaveScreen => {
                let text = self.session.as_ref().map(|s| s.screen_text()).unwrap_or_default();
                std::fs::write(&p, text + "\n").map_err(|e| (PathPurpose::SaveScreen, e.to_string()))?;
                self.notify(trf(self.lang(), "ScreenSaved", &[&p.display()]));
            }
            PathPurpose::SaveMacro(mut script) => {
                script.name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                if let Err(e) = std::fs::write(&p, script.to_json()) {
                    return Err((PathPurpose::SaveMacro(script), e.to_string()));
                }
                self.notify(trf(self.lang(), "MacroSaved", &[&p.display()]));
            }
            PathPurpose::RunMacro => {
                let script = std::fs::read_to_string(&p)
                    .map_err(|e| e.to_string())
                    .and_then(|j| MacroScript::from_json(&j))
                    .map_err(|e| (PathPurpose::RunMacro, e))?;
                self.run_macro(script);
            }
            PathPurpose::ExportConfig => {
                config::export(&self.settings, &p).map_err(|e| (PathPurpose::ExportConfig, e.to_string()))?;
                self.notify(trf(self.lang(), "ConfigExported", &[&p.display()]));
            }
            PathPurpose::ImportConfig => {
                let imported = config::import(&p).ok_or_else(|| (PathPurpose::ImportConfig, self.t("ConfigInvalid").to_string()))?;
                self.settings = imported;
                self.save_settings();
                self.notify(self.t("ConfigImported").into());
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ teclado

    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        let interesting = |e: &Event| matches!(e, Event::Key { .. } | Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_));
        let events: Vec<Event> = ctx.input_mut(|i| {
            let ev = i.events.iter().filter(|e| interesting(e)).cloned().collect();
            i.events.retain(|e| !interesting(e));
            ev
        });
        // O foco nunca fica num botão: Tab/Enter pertencem ao terminal
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });

        self.skip_text = false;
        for e in events {
            match e {
                Event::Copy => self.copy(false),
                Event::Cut => self.copy(false),
                Event::Paste(text) => self.type_text(&text.replace("\r\n", "\n")),
                Event::Text(t) => {
                    if !std::mem::take(&mut self.skip_text) {
                        self.type_text(&t);
                    }
                }
                Event::Key { key, pressed: true, modifiers, .. } => self.handle_key(key, modifiers),
                _ => {}
            }
        }
    }

    fn handle_key(&mut self, key: Key, m: Modifiers) {
        let (ctrl, alt, shift) = (m.ctrl || m.command, m.alt, m.shift);
        if ctrl && !alt {
            match key {
                Key::L => self.send_aid(aid::CLEAR),
                Key::R => self.nav(Some(MacroKey::Reset), |s| s.reset_keyboard()),
                Key::T => self.attention(),
                Key::Y => self.send_aid(aid::SYSREQ),
                Key::E | Key::End => self.local(Some(MacroKey::EraseEof), |s| s.erase_to_end_of_field()),
                Key::U => self.local(Some(MacroKey::EraseInput), |s| s.erase_input()),
                Key::K => self.local(Some(MacroKey::FieldExit), |s| s.field_exit()),
                Key::F => self.highlight_fields = !self.highlight_fields,
                Key::A => {
                    if let Some(s) = &self.session {
                        let snap = s.snapshot();
                        self.view.select_all(snap.rows, snap.cols);
                    }
                }
                Key::S => self.open_path_dialog(PathPurpose::SaveScreen),
                Key::N => self.open_connection_dialog(),
                Key::Home => self.nav(None, |s| s.set_cursor_address(0)),
                _ => {}
            }
            return;
        }
        // AltGr (Ctrl+Alt no Windows) produz texto ('@', '€'…): não é PA
        if alt && !ctrl {
            let pa = match key {
                Key::F1 | Key::Num1 => Some(aid::PA1),
                Key::F2 | Key::Num2 => Some(aid::PA2),
                Key::F3 | Key::Num3 => Some(aid::PA3),
                _ => None,
            };
            if let Some(code) = pa {
                self.skip_text = true;
                self.send_aid(code);
            }
            return;
        }
        if let Some(n) = function_key_number(key) {
            let pf = if (1..=12).contains(&n) && shift { n + 12 } else { n };
            if let Some(code) = aid::pf(pf) {
                self.send_aid(code);
            }
            return;
        }
        // Sem ligação: Enter abre/repete a ligação
        if key == Key::Enter && !shift && self.session.as_ref().is_none_or(|s| s.state() == SessionState::Disconnected) {
            match self.profile.clone() {
                Some(p) => self.connect(p),
                None => self.open_connection_dialog(),
            }
            return;
        }
        match key {
            Key::Enter if shift => self.nav(Some(MacroKey::NewLine), |s| s.new_line()),
            Key::Enter => self.send_aid(aid::ENTER),
            Key::PageUp => self.send_aid(aid::pf(7).unwrap()),
            Key::PageDown => self.send_aid(aid::pf(8).unwrap()),
            Key::Pause => self.send_aid(aid::CLEAR),
            Key::Escape => self.nav(Some(MacroKey::Reset), |s| s.reset_keyboard()),
            Key::Tab if shift => self.nav(Some(MacroKey::BackTab), |s| s.back_tab()),
            Key::Tab => self.nav(Some(MacroKey::Tab), |s| s.tab()),
            Key::Home => self.nav(Some(MacroKey::Home), |s| s.home()),
            Key::End => self.nav(None, |s| s.field_end_key()),
            Key::ArrowLeft => self.nav(None, |s| s.move_cursor(0, -1)),
            Key::ArrowRight => self.nav(None, |s| s.move_cursor(0, 1)),
            Key::ArrowUp => self.nav(None, |s| s.move_cursor(-1, 0)),
            Key::ArrowDown => self.nav(None, |s| s.move_cursor(1, 0)),
            Key::Backspace => self.local(None, |s| s.erase_backward()),
            Key::Delete => self.local(None, |s| s.delete_character()),
            Key::Insert => self.nav(None, |s| s.toggle_insert_mode()),
            Key::ScrollLock => self.highlight_fields = !self.highlight_fields,
            _ => {}
        }
    }

    fn attention(&mut self) {
        if let Some(s) = &self.session {
            s.send_attention();
        }
    }

    // ------------------------------------------------------------------ menus e barras

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let l = self.lang();
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(tr(l, "MenuFile"), |ui| {
                if ui.button(format!("🔌  {}", tr(l, "MenuNewConnection"))).clicked() {
                    self.open_connection_dialog();
                    ui.close();
                }
                ui.menu_button(tr(l, "MenuRecent"), |ui| {
                    if self.settings.profiles.is_empty() {
                        ui.label(tr(l, "MenuNoRecent"));
                    }
                    for p in self.settings.profiles.clone() {
                        let label = format!("{}  ({}:{})", p.name, p.host, p.port);
                        if ui.button(label).clicked() {
                            self.settings.last_profile = Some(p.name.clone());
                            self.save_settings();
                            self.connect(p);
                            ui.close();
                        }
                    }
                });
                if ui.button(format!("✖  {}", tr(l, "MenuDisconnect"))).clicked() {
                    self.disconnect();
                    ui.close();
                }
                ui.separator();
                if ui.button(format!("💾  {}", tr(l, "MenuSaveScreen"))).clicked() {
                    self.open_path_dialog(PathPurpose::SaveScreen);
                    ui.close();
                }
                ui.separator();
                if ui.button(tr(l, "MenuExit")).clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            });

            ui.menu_button(tr(l, "MenuEdit"), |ui| {
                if ui.button(format!("📋  {}", tr(l, "MenuCopy"))).clicked() {
                    self.copy(false);
                    ui.close();
                }
                if ui.button(tr(l, "MenuAppend")).clicked() {
                    self.copy(true);
                    ui.close();
                }
                if ui.button(format!("📥  {}", tr(l, "MenuPaste"))).clicked() {
                    self.request_paste(ui.ctx());
                    ui.close();
                }
                ui.separator();
                if ui.button(tr(l, "MenuSelectAll")).clicked() {
                    if let Some(s) = &self.session {
                        let snap = s.snapshot();
                        self.view.select_all(snap.rows, snap.cols);
                    }
                    ui.close();
                }
            });

            ui.menu_button(tr(l, "MenuView"), |ui| {
                let mut changed = false;
                changed |= ui.checkbox(&mut self.settings.show_toolbar, tr(l, "MenuToolbar")).changed();
                changed |= ui.checkbox(&mut self.settings.show_pf_bar, tr(l, "MenuPfBar")).changed();
                ui.separator();
                changed |= ui.checkbox(&mut self.settings.cross_hair, tr(l, "MenuCrossHair")).changed();
                changed |= ui.checkbox(&mut self.settings.hotspots, tr(l, "MenuHotspots")).on_hover_text(tr(l, "TipHotspots")).changed();
                ui.checkbox(&mut self.highlight_fields, tr(l, "MenuHighlight"));
                ui.separator();
                ui.menu_button(format!("🎨  {}", tr(l, "MenuColors")), |ui| {
                    for p in Palette::ALL {
                        changed |= ui.radio_value(&mut self.settings.palette, p, tr(l, p.key())).changed();
                    }
                });
                ui.menu_button(tr(l, "MenuFontSize"), |ui| {
                    changed |= ui.radio_value(&mut self.settings.font_size, 0.0, tr(l, "FontAuto")).changed();
                    for size in [10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0] {
                        changed |= ui.radio_value(&mut self.settings.font_size, size, format!("{size} px")).changed();
                    }
                });
                ui.menu_button(format!("🌐  {}", tr(l, "MenuLanguage")), |ui| {
                    for lang in Language::ALL {
                        changed |= ui.radio_value(&mut self.settings.language, lang, lang.native_name()).changed();
                    }
                });
                if changed {
                    self.save_settings();
                }
            });

            ui.menu_button(tr(l, "MenuTools"), |ui| {
                let can_transfer = self.session.as_ref().is_some_and(|s| s.is_connected());
                ui.menu_button(format!("↕  {}", tr(l, "FtMenu")), |ui| {
                    if ui.add_enabled(can_transfer, egui::Button::new(format!("⬆  {}", tr(l, "FtSend")))).clicked() {
                        self.open_transfer(Direction::Send);
                        ui.close();
                    }
                    if ui.add_enabled(can_transfer, egui::Button::new(format!("⬇  {}", tr(l, "FtReceive")))).clicked() {
                        self.open_transfer(Direction::Receive);
                        ui.close();
                    }
                });
                ui.separator();
                ui.menu_button(format!("⏺  {}", tr(l, "MenuMacro")), |ui| {
                    if ui.add_enabled(!self.recorder.is_recording(), egui::Button::new(tr(l, "MenuMacroStart"))).clicked() {
                        self.recorder.start();
                        ui.close();
                    }
                    if ui.add_enabled(self.recorder.is_recording(), egui::Button::new(tr(l, "MenuMacroStop"))).clicked() {
                        let script = self.recorder.stop("macro");
                        self.open_path_dialog(PathPurpose::SaveMacro(script));
                        ui.close();
                    }
                    if ui.button(tr(l, "MenuMacroPlay")).clicked() {
                        self.open_path_dialog(PathPurpose::RunMacro);
                        ui.close();
                    }
                });
                ui.separator();
                if ui
                    .checkbox(&mut self.settings.strict_keyboard_lock, tr(l, "MenuStrictLock"))
                    .on_hover_text(tr(l, "TipStrictLock"))
                    .changed()
                {
                    let strict = self.settings.strict_keyboard_lock;
                    if let Some(s) = &self.session {
                        s.with_screen(|b| {
                            b.lock_on_operator_error = strict;
                            if !strict {
                                b.reset_keyboard();
                            }
                        });
                    }
                    self.save_settings();
                }
                ui.separator();
                let mut tracing = self.trace.is_some();
                if ui.checkbox(&mut tracing, tr(l, "MenuTrafficLog")).on_hover_text(tr(l, "TipTrafficLog")).changed() {
                    self.toggle_trace();
                    ui.close();
                }
                if ui.button(tr(l, "MenuOpenLogs")).clicked() {
                    open_folder(config::logs_dir());
                    ui.close();
                }
                ui.separator();
                ui.menu_button(format!("⚙  {}", tr(l, "MenuConfig")), |ui| {
                    if ui.button(tr(l, "MenuConfigExport")).clicked() {
                        self.open_path_dialog(PathPurpose::ExportConfig);
                        ui.close();
                    }
                    if ui.button(tr(l, "MenuConfigImport")).clicked() {
                        self.open_path_dialog(PathPurpose::ImportConfig);
                        ui.close();
                    }
                    if ui.button(tr(l, "MenuConfigReset")).clicked() {
                        self.dialog = Some(Dialog::ConfirmReset);
                        ui.close();
                    }
                    if ui.button(tr(l, "MenuConfigFolder")).clicked() {
                        open_folder(config::config_dir());
                        ui.close();
                    }
                });
            });

            ui.menu_button(tr(l, "MenuHelp"), |ui| {
                if ui.button(format!("⌨  {}", tr(l, "MenuKeyboardMap"))).clicked() {
                    self.dialog = Some(Dialog::Message {
                        title: tr(l, "KeyboardMapTitle").into(),
                        text: format!("{}\n\n{}", tr(l, "KeysCommon"), tr(l, "KeysGui")),
                    });
                    ui.close();
                }
                if ui.button(format!("ℹ  {}", tr(l, "MenuAbout"))).clicked() {
                    let platform = format!("{} {} · egui", std::env::consts::OS, std::env::consts::ARCH);
                    self.dialog = Some(Dialog::About {
                        text: format!(
                            "{}\n\n{}\n\n{}",
                            tn3270_core::art::DINO,
                            trf(l, "AboutText", &[&tr(l, "AppTitle"), &env!("CARGO_PKG_VERSION"), &platform]),
                            trf(l, "CreatedBy", &[&tn3270_core::art::AUTHOR])
                        ),
                    });
                    ui.close();
                }
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let l = self.lang();
        ui.horizontal(|ui| {
            if ui.button("🔌").on_hover_text(tr(l, "TipConnect")).clicked() {
                self.open_connection_dialog();
            }
            if ui.button("✖").on_hover_text(tr(l, "TipDisconnect")).clicked() {
                self.disconnect();
            }
            ui.separator();
            if ui.button("📋").on_hover_text(tr(l, "TipCopy")).clicked() {
                self.copy(false);
            }
            if ui.button("📥").on_hover_text(tr(l, "TipPaste")).clicked() {
                self.request_paste(ui.ctx());
            }
            if ui.button("💾").on_hover_text(tr(l, "TipSaveScreen")).clicked() {
                self.open_path_dialog(PathPurpose::SaveScreen);
            }
            ui.separator();
            for (label, tip, code) in [
                ("Enter", "TipEnter", Some(aid::ENTER)),
                ("Clear", "TipClear", Some(aid::CLEAR)),
                ("Reset", "TipReset", None),
                ("EraseEOF", "TipEraseEof", None),
                ("PA1", "TipPa", Some(aid::PA1)),
                ("PA2", "TipPa", Some(aid::PA2)),
                ("PA3", "TipPa", Some(aid::PA3)),
                ("SysReq", "TipSysReq", Some(aid::SYSREQ)),
                ("Attn", "TipAttn", None),
            ] {
                if ui.button(label).on_hover_text(tr(l, tip)).clicked() {
                    match (label, code) {
                        (_, Some(c)) => self.send_aid(c),
                        ("Reset", _) => self.nav(Some(MacroKey::Reset), |s| s.reset_keyboard()),
                        ("EraseEOF", _) => self.local(Some(MacroKey::EraseEof), |s| s.erase_to_end_of_field()),
                        _ => self.attention(),
                    }
                }
            }
            ui.separator();
            let recording = self.recorder.is_recording();
            let rec = RichText::new(if recording { "⏹" } else { "⏺" }).color(Color32::from_rgb(220, 50, 50));
            if ui.button(rec).on_hover_text(tr(l, if recording { "TipMacroStop" } else { "TipMacroRecord" })).clicked() {
                if recording {
                    let script = self.recorder.stop("macro");
                    self.open_path_dialog(PathPurpose::SaveMacro(script));
                } else {
                    self.recorder.start();
                }
            }
            if ui.button(RichText::new("▶").color(Color32::from_rgb(60, 180, 80))).on_hover_text(tr(l, "TipMacroPlay")).clicked() {
                self.open_path_dialog(PathPurpose::RunMacro);
            }
        });
    }

    fn pf_bar(&mut self, ui: &mut egui::Ui) {
        let tip = self.t("TipPf");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for n in 1..=24u8 {
                if ui.small_button(format!("PF{n}")).on_hover_text(tip).clicked() {
                    self.send_aid(aid::pf(n).unwrap());
                }
            }
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let l = self.lang();
        let snap = self.session.as_ref().map(|s| s.snapshot());
        let status = match &self.session {
            None => tr(l, "StatusDisconnected").to_string(),
            Some(s) => {
                let host = &s.options().host;
                let mut t = match s.state() {
                    SessionState::Connecting => trf(l, "StatusConnecting", &[host, &s.options().port]),
                    SessionState::Negotiating => trf(l, "StatusNegotiating", &[host]),
                    SessionState::Connected3270 => format!("{} · TN3270", trf(l, "StatusConnected", &[host])),
                    SessionState::ConnectedTn3270E => {
                        let lu = s.assigned_lu().map(|lu| format!(" · LU {lu}")).unwrap_or_default();
                        format!("{} · TN3270E{lu}", trf(l, "StatusConnected", &[host]))
                    }
                    SessionState::Disconnected => match s.disconnect_reason() {
                        Some(r) => trf(l, "StatusConnectionFailed", &[&r]),
                        None => tr(l, "StatusClosedByHost").to_string(),
                    },
                };
                if s.options().use_tls && s.is_connected() {
                    t += " · TLS";
                }
                t
            }
        };
        let lock = snap.as_ref().map(|s| s.keyboard_lock).unwrap_or(KeyboardLock::NotConnected);
        let lock_text = match lock {
            KeyboardLock::NotConnected => tr(l, "LockNotConnected").to_string(),
            other => other.indicator().to_string(),
        };

        // Dica traduzida quando o host usa um ecrã maior do que o modelo do perfil
        let hint = match (&snap, &self.profile) {
            (Some(s), Some(p)) if s.rows > p.model.dimensions().0 && s.rows * s.cols > 1920 => {
                let model = match s.rows {
                    32 => "3",
                    43 => "4",
                    _ => "?",
                };
                Some(trf(l, "HintScreenModel", &[&s.rows, &s.cols, &model]))
            }
            _ => None,
        };
        let toast = self.toast.as_ref().filter(|(_, t)| t.elapsed() < Duration::from_secs(6)).map(|(m, _)| m.clone());
        let raw = self.warning.lock().unwrap().clone().filter(|w| !w.contains("enlarged"));
        let warning = toast.or(raw).or(hint);

        ui.horizontal(|ui| {
            ui.label(status);
            ui.separator();
            ui.label(RichText::new(lock_text).strong().color(Color32::from_rgb(255, 96, 96))).on_hover_text(tr(l, "TipLock"));
            if let Some(w) = warning {
                ui.label(RichText::new(format!("⚠ {w}")).color(Color32::from_rgb(255, 210, 74)));
            }
            if self.recorder.is_recording() {
                ui.label(RichText::new(tr(l, "MacroRecording")).color(Color32::from_rgb(255, 96, 96)));
            }
            if let Some(t) = &self.trace {
                ui.label(RichText::new(tr(l, "LogIndicator")).color(Color32::from_rgb(255, 160, 64)))
                    .on_hover_text(t.path().display().to_string());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(s) = &snap {
                    ui.monospace(format!("R:{:02} C:{:02}", s.cursor_row() + 1, s.cursor_col() + 1));
                    if let Some(p) = &self.profile {
                        ui.label(format!("CP{:03}", p.code_page.number()));
                    }
                    ui.label(format!("{}×{}", s.rows, s.cols));
                    if s.insert_mode {
                        ui.label("INS");
                    }
                    if self.highlight_fields {
                        ui.label(tr(l, "HighlightOn"));
                    }
                }
            });
        });
    }

    // ------------------------------------------------------------------ diálogos

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else { return };
        let l = self.lang();
        let mut keep = true;
        let next = match dialog {
            Dialog::Connection(mut form) => {
                let mut connect = false;
                egui::Modal::new(egui::Id::unique("connection")).show(ctx, |ui| {
                    ui.set_width(460.0);
                    ui.heading(tr(l, "ConnectionTitle"));
                    ui.add_space(6.0);
                    egui::Grid::new("conn_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label(tr(l, "Profile"));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut form.name).desired_width(230.0));
                            egui::ComboBox::from_id_salt("profiles").selected_text("").width(20.0).show_ui(ui, |ui| {
                                for p in self.settings.profiles.clone() {
                                    if ui.selectable_label(p.name == form.name, &p.name).clicked() {
                                        form = ConnectionForm::from_profile(&p);
                                    }
                                }
                            });
                            if ui.button(tr(l, "DeleteProfile")).clicked() {
                                let name = form.name.trim().to_string();
                                self.settings.profiles.retain(|p| p.name != name);
                                self.save_settings();
                                form = ConnectionForm::from_profile(&ConnectionProfile::default());
                            }
                        });
                        ui.end_row();
                        ui.label(tr(l, "Host"));
                        ui.add(egui::TextEdit::singleline(&mut form.host).desired_width(300.0));
                        ui.end_row();
                        ui.label(tr(l, "Port"));
                        ui.add(egui::TextEdit::singleline(&mut form.port).desired_width(80.0));
                        ui.end_row();
                        ui.label(tr(l, "LuName"));
                        ui.add(egui::TextEdit::singleline(&mut form.lu).desired_width(120.0).char_limit(8));
                        ui.end_row();
                        ui.label(tr(l, "ScreenModel"));
                        egui::ComboBox::from_id_salt("model").selected_text(form.model.label()).show_ui(ui, |ui| {
                            for m in ScreenModel::ALL {
                                ui.selectable_value(&mut form.model, m, m.label());
                            }
                        });
                        ui.end_row();
                        ui.label(tr(l, "CodePage"));
                        egui::ComboBox::from_id_salt("cp").width(260.0).selected_text(form.code_page.display_name()).show_ui(ui, |ui| {
                            for cp in CodePage::ALL {
                                ui.selectable_value(&mut form.code_page, cp, cp.display_name());
                            }
                        });
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.checkbox(&mut form.color, tr(l, "TerminalColor"));
                    ui.checkbox(&mut form.tn3270e, tr(l, "EnableTn3270E"));
                    let tls_before = form.tls;
                    ui.checkbox(&mut form.tls, tr(l, "UseTls"));
                    if form.tls != tls_before {
                        // conveniência: porta habitual do TN3270 sobre TLS
                        match (form.tls, form.port.trim()) {
                            (true, "23") => form.port = "992".into(),
                            (false, "992") => form.port = "23".into(),
                            _ => {}
                        }
                    }
                    ui.add_enabled(form.tls, egui::Checkbox::new(&mut form.untrusted, tr(l, "AllowUntrusted")));
                    if let Some(e) = &form.error {
                        ui.colored_label(Color32::from_rgb(255, 120, 120), e);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(tr(l, "Cancel")).clicked() {
                            keep = false;
                        }
                        let enter = ui.input(|i| i.key_pressed(Key::Enter));
                        if ui.button(RichText::new(tr(l, "Connect")).strong()).clicked() || enter {
                            connect = true;
                        }
                    });
                });
                if connect {
                    if form.host.trim().is_empty() {
                        form.error = Some(tr(l, "HostRequired").into());
                        Some(Dialog::Connection(form))
                    } else {
                        let keepalive = self.settings.profile(form.name.trim()).map(|p| p.keepalive_secs).unwrap_or(60);
                        let profile = form.to_profile(keepalive);
                        self.settings.upsert_profile(profile.clone());
                        self.save_settings();
                        self.connect(profile);
                        None
                    }
                } else if keep {
                    Some(Dialog::Connection(form))
                } else {
                    None
                }
            }
            Dialog::Message { title, text } => {
                egui::Modal::new(egui::Id::unique("message")).show(ctx, |ui| {
                    ui.set_max_width(640.0);
                    ui.heading(&title);
                    ui.add_space(6.0);
                    ui.label(RichText::new(&text).monospace());
                    ui.add_space(8.0);
                    if ui.button(tr(l, "Close")).clicked() || ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape)) {
                        keep = false;
                    }
                });
                keep.then_some(Dialog::Message { title, text })
            }
            Dialog::About { text } => {
                egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
                    ui.set_max_width(640.0);
                    ui.heading(tr(l, "MenuAbout"));
                    ui.add_space(6.0);
                    ui.label(RichText::new(&text).monospace());
                    // Ligações do projeto, logo abaixo de "Criado por …"
                    for url in tn3270_core::art::LINKS {
                        ui.hyperlink(url);
                    }
                    ui.add_space(8.0);
                    if ui.button(tr(l, "Close")).clicked() || ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape)) {
                        keep = false;
                    }
                });
                keep.then_some(Dialog::About { text })
            }
            Dialog::Path { purpose, mut path, error } => {
                let mut confirm = false;
                let open = matches!(purpose, PathPurpose::RunMacro | PathPurpose::ImportConfig);
                egui::Modal::new(egui::Id::unique("path")).show(ctx, |ui| {
                    ui.set_width(560.0);
                    ui.heading(tr(l, "FilePath"));
                    ui.add(egui::TextEdit::singleline(&mut path).desired_width(540.0));
                    if matches!(purpose, PathPurpose::RunMacro) {
                        // atalhos para as macros existentes
                        if let Ok(entries) = std::fs::read_dir(config::macros_dir()) {
                            for e in entries.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")) {
                                if ui.link(e.file_name().to_string_lossy()).clicked() {
                                    path = e.path().display().to_string();
                                }
                            }
                        }
                    }
                    if let Some(e) = &error {
                        ui.colored_label(Color32::from_rgb(255, 120, 120), e);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(tr(l, "Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            keep = false;
                        }
                        if ui.button(RichText::new(tr(l, if open { "Open" } else { "Save" })).strong()).clicked()
                            || ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            confirm = true;
                        }
                    });
                });
                if confirm {
                    match self.complete_path(purpose, &path) {
                        Ok(()) => None,
                        Err((purpose, e)) => Some(Dialog::Path { purpose, path, error: Some(e) }),
                    }
                } else if keep {
                    Some(Dialog::Path { purpose, path, error })
                } else {
                    None
                }
            }
            Dialog::Transfer(mut form) => {
                let mut action = ft_dialog::FormAction::None;
                egui::Modal::new(egui::Id::unique("file_transfer")).show(ctx, |ui| {
                    action = form.show(ui, l);
                });
                match action {
                    ft_dialog::FormAction::Cancel => None,
                    ft_dialog::FormAction::None => Some(Dialog::Transfer(form)),
                    ft_dialog::FormAction::Start => match form.validate(l) {
                        None => Some(Dialog::Transfer(form)),
                        Some(req) => {
                            self.settings.file_transfer = req.clone();
                            self.settings.dft_buffer_size = form.buffer_size;
                            self.save_settings();
                            let result = match &self.session {
                                Some(s) => s.start_transfer(req),
                                None => Err(tn3270_core::session::TransferStartError::NotConnected),
                            };
                            match result {
                                Ok(handle) => Some(Dialog::TransferProgress(handle)),
                                Err(e) => {
                                    form.error = Some(ft_dialog::start_error_text(l, &e));
                                    Some(Dialog::Transfer(form))
                                }
                            }
                        }
                    },
                }
            }
            Dialog::TransferProgress(handle) => {
                let mut open = true;
                egui::Modal::new(egui::Id::unique("file_transfer_progress")).show(ctx, |ui| {
                    open = ft_dialog::show_progress(ui, l, &handle);
                });
                if !handle.status().is_finished() {
                    ctx.request_repaint_after(Duration::from_millis(150));
                }
                open.then_some(Dialog::TransferProgress(handle))
            }
            Dialog::ConfirmReset => {
                let mut yes = false;
                egui::Modal::new(egui::Id::unique("reset")).show(ctx, |ui| {
                    ui.label(tr(l, "ConfigResetConfirm"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(tr(l, "No")).clicked() {
                            keep = false;
                        }
                        if ui.button(tr(l, "Yes")).clicked() {
                            yes = true;
                        }
                    });
                });
                if yes {
                    self.settings = AppSettings { language: self.settings.language, ..AppSettings::default() };
                    self.save_settings();
                    None
                } else if keep {
                    Some(Dialog::ConfirmReset)
                } else {
                    None
                }
            }
        };
        if self.dialog.is_none() {
            self.dialog = next;
        }
    }
}

impl eframe::App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Título da janela
        let title = match &self.session {
            Some(s) if s.is_connected() => format!("{} – {}", s.options().host, self.t("AppTitle")),
            _ => self.t("AppTitle").to_string(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        self.deliver_pending_paste(&ctx);
        if self.dialog.is_none() && !self.popup_open && !egui::Popup::is_any_open(&ctx) {
            self.handle_keyboard(&ctx);
        }

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
        if self.settings.show_toolbar {
            egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        }
        if self.settings.show_pf_bar {
            egui::Panel::top("pfbar").show(ui, |ui| self.pf_bar(ui));
        }
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));

        let snap = self.session.as_ref().map(|s| s.snapshot());
        let l = self.lang();
        let opts = ViewOptions {
            labels: ContextLabels {
                copy: tr(l, "MenuCopy").to_string(),
                append: tr(l, "MenuAppend").to_string(),
                paste: tr(l, "MenuPaste").to_string(),
                select_all: tr(l, "MenuSelectAll").to_string(),
            },
            connected: self.session.as_ref().is_some_and(|s| s.is_connected()),
            palette: self.settings.palette,
            cross_hair: self.settings.cross_hair,
            hotspots: self.settings.hotspots,
            highlight_fields: self.highlight_fields,
            font_size: self.settings.font_size,
        };
        let events = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::BLACK))
            .show(ui, |ui| self.view.show(ui, snap.as_ref(), &opts))
            .inner;
        for e in events {
            match e {
                ViewEvent::Click(r, c) => {
                    if let Some(s) = &self.session {
                        s.with_screen(|b| b.set_cursor(r, c));
                        self.recorder.cursor(r, c);
                    }
                }
                ViewEvent::Hotspot(HotspotAction::Aid(code)) => self.send_aid(code),
                ViewEvent::Hotspot(HotspotAction::Url(url)) => ctx.open_url(egui::OpenUrl::new_tab(url)),
                ViewEvent::Wheel(d) => self.nav(None, |s| if d > 0 { s.tab() } else { s.back_tab() }),
                ViewEvent::Copy { append } => self.copy(append),
                ViewEvent::Paste(at) => {
                    // Cola onde se clicou com o botão direito, se for um campo de entrada
                    if let (Some((r, c)), Some(s)) = (at, &self.session) {
                        if s.snapshot().cell(r, c).is_input {
                            s.with_screen(|b| b.set_cursor(r, c));
                            self.recorder.cursor(r, c);
                        }
                    }
                    self.request_paste(&ctx);
                }
                ViewEvent::SelectAll => {
                    if let Some(s) = &self.session {
                        let snap = s.snapshot();
                        self.view.select_all(snap.rows, snap.cols);
                    }
                }
            }
        }

        self.show_dialog(&ctx);
        self.popup_open = ctx.any_popup_open();
        if self.toast.as_ref().is_some_and(|(_, t)| t.elapsed() < Duration::from_secs(6)) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
}

impl Drop for GuiApp {
    fn drop(&mut self) {
        self.disconnect();
        self.save_settings();
    }
}

fn function_key_number(key: Key) -> Option<u8> {
    const KEYS: [Key; 24] = [
        Key::F1,
        Key::F2,
        Key::F3,
        Key::F4,
        Key::F5,
        Key::F6,
        Key::F7,
        Key::F8,
        Key::F9,
        Key::F10,
        Key::F11,
        Key::F12,
        Key::F13,
        Key::F14,
        Key::F15,
        Key::F16,
        Key::F17,
        Key::F18,
        Key::F19,
        Key::F20,
        Key::F21,
        Key::F22,
        Key::F23,
        Key::F24,
    ];
    KEYS.iter().position(|k| *k == key).map(|i| i as u8 + 1)
}

fn open_folder(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    platform::open(&dir.display().to_string());
}
