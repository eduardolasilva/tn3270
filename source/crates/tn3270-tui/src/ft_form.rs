//! Transferência de ficheiros (IND$FILE) na versão de terminal: formulário e progresso.

use crate::actions::Action;
use crate::app::App;
use crate::colors::Ui;
use crate::dialogs::{buttons, frame, text_field, DHit, Outcome};
use crate::text_input::TextInput;
use crate::ui::{centered, Hit};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Gauge, Paragraph, Wrap};
use ratatui::Frame;
use std::path::PathBuf;
use tn3270_core::ft::{Direction, HostType, RecordFormat, SpaceUnits, TransferHandle, TransferOutcome, TransferPhase, TransferRequest};
use tn3270_core::i18n::{tr, trf, Language};
use tn3270_core::session::TransferStartError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum F {
    Local,
    Host,
    System,
    Mode,
    Crlf,
    Remap,
    AppendHost,
    Overwrite,
    AppendLocal,
    Recfm,
    Lrecl,
    Blksize,
    Primary,
    Secondary,
    Units,
    Avblock,
    Extra,
    Ok,
    Cancel,
}

pub struct TransferForm {
    pub req: TransferRequest,
    local: TextInput,
    host: TextInput,
    lrecl: TextInput,
    blksize: TextInput,
    primary: TextInput,
    secondary: TextInput,
    avblock: TextInput,
    extra: TextInput,
    focus: F,
    scroll: usize,
    pub error: Option<String>,
}

fn num(n: u32) -> String {
    if n == 0 {
        String::new()
    } else {
        n.to_string()
    }
}

pub fn title(l: Language, d: Direction) -> String {
    tr(l, if d == Direction::Send { "FtSend" } else { "FtReceive" }).trim_end_matches('…').to_string()
}

pub fn start_error_text(l: Language, e: &TransferStartError) -> String {
    match e {
        TransferStartError::NotConnected => tr(l, "NotConnected").to_string(),
        TransferStartError::Busy => tr(l, "FtErrBusy").to_string(),
        TransferStartError::NoDft => tr(l, "FtErrNoDft").to_string(),
        TransferStartError::KeyboardLocked => tr(l, "FtErrLocked").to_string(),
        TransferStartError::NoInputField => tr(l, "FtErrNoField").to_string(),
        TransferStartError::FieldTooSmall { needed, available } => trf(l, "FtErrFieldSmall", &[available, needed]),
        TransferStartError::Local(m) => m.clone(),
    }
}

/// (sucesso?, mensagem)
pub fn outcome_text(l: Language, o: &TransferOutcome) -> (bool, String) {
    match o {
        TransferOutcome::Success(m) => (true, trf(l, "FtHostSays", &[m])),
        TransferOutcome::HostError(m) => (false, trf(l, "FtHostSays", &[m])),
        TransferOutcome::LocalError(m) => (false, m.clone()),
        TransferOutcome::Cancelled => (false, tr(l, "FtCancelled").to_string()),
        TransferOutcome::NoResponse(lines) => {
            let mut t = tr(l, "FtNoResponse").to_string();
            if !lines.is_empty() {
                t += " ";
                t += &trf(l, "FtHostScreen", &[&lines.join(" / ")]);
            }
            (false, t)
        }
    }
}

/// Expande `~/` e torna relativo à pasta atual (como no shell).
pub fn resolve_local(p: &str) -> PathBuf {
    let p = p.trim();
    let path = match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        Some(rest) => tn3270_core::platform::home_dir().join(rest),
        None => PathBuf::from(p),
    };
    if path.is_relative() {
        std::env::current_dir().map(|d| d.join(&path)).unwrap_or(path)
    } else {
        path
    }
}

/// Completa um caminho como o Tab do bash (prefixo comum das entradas que começam pelo texto).
pub fn complete_path(text: &str) -> Option<String> {
    let (dir_part, prefix) = match text.rfind(['/', '\\']) {
        Some(i) => (&text[..=i], &text[i + 1..]),
        None => ("", text),
    };
    let dir = if dir_part.is_empty() { resolve_local(".") } else { resolve_local(dir_part) };
    let mut matches: Vec<(String, bool)> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (name.starts_with(prefix) && (!name.starts_with('.') || prefix.starts_with('.'))).then(|| (name, e.path().is_dir()))
        })
        .collect();
    if matches.is_empty() {
        return None;
    }
    matches.sort();
    let first = &matches[0].0;
    let mut common = first.len();
    for (m, _) in &matches[1..] {
        common = common.min(first.chars().zip(m.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum());
    }
    let mut completed = format!("{dir_part}{}", &first[..common]);
    if matches.len() == 1 && matches[0].1 {
        completed.push(std::path::MAIN_SEPARATOR);
    }
    (completed != text).then_some(completed)
}

impl TransferForm {
    /// Reabre o formulário com um pedido já preenchido (p.ex. depois de um erro).
    pub fn from_request(req: TransferRequest) -> TransferForm {
        let mut f = TransferForm::new(req.clone(), req.direction);
        f.local.set(&req.local_file.display().to_string());
        f
    }

    pub fn new(mut req: TransferRequest, direction: Direction) -> TransferForm {
        req.direction = direction;
        let local = if req.local_file.as_os_str().is_empty() {
            String::new()
        } else if direction == Direction::Send {
            req.local_file.display().to_string()
        } else {
            // Receção: sugere a mesma pasta
            req.local_file.parent().map(|d| format!("{}{}", d.display(), std::path::MAIN_SEPARATOR)).unwrap_or_default()
        };
        TransferForm {
            local: TextInput::new(&local),
            host: TextInput::new(&req.host_file),
            lrecl: TextInput::new(&num(req.lrecl)),
            blksize: TextInput::new(&num(req.blksize)),
            primary: TextInput::new(&num(req.primary_space)),
            secondary: TextInput::new(&num(req.secondary_space)),
            avblock: TextInput::new(&num(req.avblock)),
            extra: TextInput::new(&req.extra),
            focus: if direction == Direction::Send { F::Local } else { F::Host },
            scroll: 0,
            error: None,
            req,
        }
    }

    fn sync(&mut self) {
        let n = |t: &TextInput| t.text().trim().parse::<u32>().unwrap_or(0);
        self.req.local_file = resolve_local(&self.local.text());
        self.req.host_file = self.host.text().trim().to_string();
        self.req.lrecl = n(&self.lrecl);
        self.req.blksize = n(&self.blksize);
        self.req.primary_space = n(&self.primary);
        self.req.secondary_space = n(&self.secondary);
        self.req.avblock = n(&self.avblock);
        self.req.extra = self.extra.text();
    }

    fn fields(&self) -> Vec<F> {
        let send = self.req.direction == Direction::Send;
        let mut v = if send { vec![F::Local, F::Host] } else { vec![F::Host, F::Local] };
        v.extend([F::System, F::Mode]);
        if self.req.ascii {
            v.extend([F::Crlf, F::Remap]);
        }
        if send {
            v.push(F::AppendHost);
            if self.req.host_type != HostType::Cics {
                v.extend([F::Recfm, F::Lrecl]);
                if self.req.host_type == HostType::Tso {
                    v.extend([F::Blksize, F::Primary, F::Secondary, F::Units]);
                    if self.req.units == SpaceUnits::Avblock {
                        v.push(F::Avblock);
                    }
                }
            }
        } else {
            v.extend([F::Overwrite, F::AppendLocal]);
        }
        v.extend([F::Extra, F::Ok, F::Cancel]);
        v
    }

    fn text_mut(&mut self, f: F) -> Option<&mut TextInput> {
        Some(match f {
            F::Local => &mut self.local,
            F::Host => &mut self.host,
            F::Lrecl => &mut self.lrecl,
            F::Blksize => &mut self.blksize,
            F::Primary => &mut self.primary,
            F::Secondary => &mut self.secondary,
            F::Avblock => &mut self.avblock,
            F::Extra => &mut self.extra,
            _ => return None,
        })
    }

    fn is_numeric(f: F) -> bool {
        matches!(f, F::Lrecl | F::Blksize | F::Primary | F::Secondary | F::Avblock)
    }

    fn cycle(&mut self, f: F, dir: isize) {
        fn step<T: Copy + PartialEq>(all: &[T], cur: T, dir: isize) -> T {
            let i = all.iter().position(|x| *x == cur).unwrap_or(0) as isize;
            all[(i + dir).rem_euclid(all.len() as isize) as usize]
        }
        match f {
            F::System => self.req.host_type = step(&HostType::ALL, self.req.host_type, dir),
            F::Mode => self.req.ascii = !self.req.ascii,
            F::Crlf => self.req.crlf = !self.req.crlf,
            F::Remap => self.req.remap = !self.req.remap,
            F::AppendHost => self.req.append = !self.req.append,
            F::Overwrite => {
                self.req.overwrite = !self.req.overwrite;
                if self.req.overwrite {
                    self.req.append = false;
                }
            }
            F::AppendLocal => {
                self.req.append = !self.req.append;
                if self.req.append {
                    self.req.overwrite = false;
                }
            }
            F::Recfm => {
                let all: Vec<RecordFormat> = RecordFormat::ALL
                    .into_iter()
                    .filter(|r| *r != RecordFormat::Undefined || self.req.host_type == HostType::Tso)
                    .collect();
                self.req.recfm = step(&all, self.req.recfm, dir);
            }
            F::Units => self.req.units = step(&SpaceUnits::ALL, self.req.units, dir),
            _ => {}
        }
    }

    fn move_focus(&mut self, dir: isize) {
        let fields = self.fields();
        let i = fields.iter().position(|f| *f == self.focus).unwrap_or(0) as isize;
        self.focus = fields[(i + dir).rem_euclid(fields.len() as isize) as usize];
    }

    fn submit(&mut self, l: Language) -> Outcome {
        self.sync();
        if self.req.host_file.is_empty() {
            self.error = Some(tr(l, "FtHostRequired").into());
            self.focus = F::Host;
            return Outcome::Keep;
        }
        if self.local.text().trim().is_empty() {
            self.error = Some(tr(l, "FtLocalRequired").into());
            self.focus = F::Local;
            return Outcome::Keep;
        }
        if self.req.direction == Direction::Receive {
            // Uma pasta: acrescenta o nome sugerido a partir do host
            if self.req.local_file.is_dir() || self.local.text().ends_with(['/', '\\']) {
                self.req.local_file = self.req.local_file.join(suggested_name(&self.req.host_file));
                self.local.set(&self.req.local_file.display().to_string());
            }
            if self.req.local_file.exists() && !self.req.append && !self.req.overwrite {
                self.error = Some(tr(l, "FtErrLocalExists").into());
                self.focus = F::Overwrite;
                return Outcome::Keep;
            }
        }
        Outcome::Act(Action::StartTransfer(Box::new(self.req.clone())))
    }

    pub fn handle_key(&mut self, k: &KeyEvent, l: Language) -> Outcome {
        self.error = None;
        let f = self.focus;
        match k.code {
            KeyCode::Tab if f == F::Local => {
                // Tab no ficheiro local completa o caminho (como no bash); sem nada a completar, muda de campo
                match complete_path(&self.local.text()) {
                    Some(c) => self.local.set(&c),
                    None => self.move_focus(1),
                }
            }
            KeyCode::Tab | KeyCode::Down => self.move_focus(1),
            KeyCode::BackTab | KeyCode::Up => self.move_focus(-1),
            KeyCode::Enter => {
                return match f {
                    F::Cancel => Outcome::Close,
                    _ => self.submit(l),
                }
            }
            KeyCode::Left if self.text_mut(f).is_none() => match f {
                F::Cancel => self.focus = F::Ok,
                F::Ok => {}
                _ => self.cycle(f, -1),
            },
            KeyCode::Right if self.text_mut(f).is_none() => match f {
                F::Ok => self.focus = F::Cancel,
                F::Cancel => {}
                _ => self.cycle(f, 1),
            },
            KeyCode::Char(' ') if self.text_mut(f).is_none() => match f {
                F::Ok => return self.submit(l),
                F::Cancel => return Outcome::Close,
                _ => self.cycle(f, 1),
            },
            KeyCode::Char(c) if Self::is_numeric(f) && !c.is_ascii_digit() && !k.modifiers.contains(KeyModifiers::CONTROL) => {}
            _ => {
                if let Some(t) = self.text_mut(f) {
                    t.handle_key(k);
                }
            }
        }
        self.sync();
        Outcome::Keep
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(t) = self.text_mut(self.focus) {
            t.insert_str(text.trim());
        }
        self.sync();
    }

    pub fn click(&mut self, h: DHit, l: Language) -> Outcome {
        self.error = None;
        match h {
            DHit::Item(i) => {
                if let Some(&f) = self.fields().get(i) {
                    let toggle = self.text_mut(f).is_none() && self.focus == f
                        || matches!(f, F::Crlf | F::Remap | F::AppendHost | F::Overwrite | F::AppendLocal);
                    self.focus = f;
                    if toggle {
                        self.cycle(f, 1);
                    }
                }
                Outcome::Keep
            }
            DHit::Button(0) => self.submit(l),
            DHit::Button(_) => Outcome::Close,
            _ => Outcome::Keep,
        }
    }

    fn label(&self, f: F, l: Language) -> String {
        match f {
            F::Local => tr(l, "FtLocalFile").into(),
            F::Host => tr(l, "FtHostFile").into(),
            F::System => tr(l, "FtHostSystem").into(),
            F::Mode => tr(l, "FtMode").into(),
            F::Recfm => tr(l, "FtRecfm").into(),
            F::Lrecl => "LRECL".into(),
            F::Blksize => "BLKSIZE".into(),
            F::Primary => format!("{} 1", tr(l, "FtSpace").split('(').next().unwrap_or("").trim()),
            F::Secondary => format!("{} 2", tr(l, "FtSpace").split('(').next().unwrap_or("").trim()),
            F::Units => tr(l, "FtUnits").into(),
            F::Avblock => "AVBLOCK".into(),
            F::Extra => tr(l, "FtExtra").into(),
            _ => String::new(),
        }
    }

    pub fn draw(&self, f: &mut Frame, app: &App, hits: &mut Vec<(Rect, Hit)>) {
        let l = app.lang;
        let area = f.area();
        let fields: Vec<F> = self.fields().into_iter().filter(|x| !matches!(x, F::Ok | F::Cancel)).collect();
        let labels: Vec<String> = fields.iter().map(|x| self.label(*x, l)).collect();
        let lw = labels.iter().map(|s| s.chars().count()).max().unwrap_or(10) as u16 + 2;
        let w = (lw + 52).max(tr(l, "FtFormHint").chars().count() as u16 + 4).min(area.width.saturating_sub(2));
        // cabeçalho (2) + campos + comando (2) + botões (2) + erro (1) + molduras
        let wanted = fields.len() as u16 + 12;
        let h = wanted.min(area.height.saturating_sub(2));
        let r = centered(area, w, h);
        let inner = frame(f, app, r, &title(l, self.req.direction), tr(l, "FtFormHint"), false);
        hits.push((r, Hit::Dialog(None)));
        if inner.height < 6 {
            return;
        }
        f.render_widget(
            Paragraph::new(tr(l, "FtCursorHint")).style(app.st(Ui::Dim, Ui::Dialog)).wrap(Wrap { trim: true }),
            Rect::new(inner.x, inner.y, inner.width, 2),
        );
        let rows_h = inner.height.saturating_sub(7) as usize;
        let focus_row = fields.iter().position(|x| *x == self.focus);
        let mut scroll = self.scroll.min(fields.len().saturating_sub(rows_h));
        if let Some(fr) = focus_row {
            if fr < scroll {
                scroll = fr;
            } else if fr >= scroll + rows_h {
                scroll = fr + 1 - rows_h;
            }
        }
        let fw = inner.width.saturating_sub(lw);
        let (on, off, left, right) = if app.ascii { ("[x]", "[ ]", "<", ">") } else { ("[✓]", "[ ]", "◀", "▶") };
        let all_fields = self.fields();
        for (row, (i, fld)) in fields.iter().enumerate().skip(scroll).take(rows_h).enumerate() {
            let y = inner.y + 3 + row as u16;
            let focused = self.focus == *fld;
            let lstyle =
                if focused { app.st(Ui::Accent, Ui::Dialog).add_modifier(Modifier::BOLD) } else { app.st(Ui::DialogText, Ui::Dialog) };
            let line = Rect::new(inner.x, y, inner.width, 1);
            let idx = all_fields.iter().position(|x| x == fld).unwrap_or(i);
            hits.push((line, Hit::Dialog(Some(DHit::Item(idx)))));
            let field = Rect::new(inner.x + lw, y, fw, 1);
            let choice = |v: String| {
                let style = if focused { app.st(Ui::SelectedText, Ui::Selected) } else { app.st(Ui::DialogText, Ui::Input) };
                Paragraph::new(format!("{left} {v} {right}")).style(style)
            };
            let check = |v: bool, key: &'static str| Paragraph::new(format!("{} {}", if v { on } else { off }, tr(l, key))).style(lstyle);
            match fld {
                F::Crlf => f.render_widget(check(self.req.crlf, "FtCrlf"), line),
                F::Remap => f.render_widget(check(self.req.remap, "FtRemap"), line),
                F::AppendHost => f.render_widget(check(self.req.append, "FtAppendHost"), line),
                F::Overwrite => f.render_widget(check(self.req.overwrite, "FtOverwrite"), line),
                F::AppendLocal => f.render_widget(check(self.req.append, "FtAppendLocal"), line),
                _ => {
                    f.render_widget(Paragraph::new(labels[i].as_str()).style(lstyle), Rect::new(inner.x, y, lw, 1));
                    match fld {
                        F::System => f.render_widget(choice(self.req.host_type.label().into()), field),
                        F::Mode => f.render_widget(choice(tr(l, if self.req.ascii { "FtText" } else { "FtBinary" }).into()), field),
                        F::Recfm => {
                            let key = match self.req.recfm {
                                RecordFormat::Default => "FtRecfmDefault",
                                RecordFormat::Fixed => "FtRecfmFixed",
                                RecordFormat::Variable => "FtRecfmVariable",
                                RecordFormat::Undefined => "FtRecfmUndefined",
                            };
                            f.render_widget(choice(tr(l, key).into()), field)
                        }
                        F::Units => {
                            let key = match self.req.units {
                                SpaceUnits::Default => "FtRecfmDefault",
                                SpaceUnits::Tracks => "FtUnitsTracks",
                                SpaceUnits::Cylinders => "FtUnitsCylinders",
                                SpaceUnits::Avblock => "FtUnitsBlocks",
                            };
                            f.render_widget(choice(tr(l, key).into()), field)
                        }
                        F::Local => text_field(f, app, field, &self.local, focused),
                        F::Host => text_field(f, app, field, &self.host, focused),
                        F::Extra => text_field(f, app, field, &self.extra, focused),
                        F::Lrecl => text_field(f, app, Rect::new(field.x, y, 8.min(fw), 1), &self.lrecl, focused),
                        F::Blksize => text_field(f, app, Rect::new(field.x, y, 8.min(fw), 1), &self.blksize, focused),
                        F::Primary => text_field(f, app, Rect::new(field.x, y, 8.min(fw), 1), &self.primary, focused),
                        F::Secondary => text_field(f, app, Rect::new(field.x, y, 8.min(fw), 1), &self.secondary, focused),
                        F::Avblock => text_field(f, app, Rect::new(field.x, y, 8.min(fw), 1), &self.avblock, focused),
                        _ => {}
                    }
                }
            }
        }
        // Comando gerado
        let cy = inner.bottom().saturating_sub(6);
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(format!("{}: ", tr(l, "FtCommand")), app.st(Ui::Dim, Ui::Dialog)),
                Span::styled(self.req.command(), app.st(Ui::Ok, Ui::Dialog).add_modifier(Modifier::BOLD)),
            ])),
            Rect::new(inner.x, cy, inner.width, 1),
        );
        let focus_btn = match self.focus {
            F::Ok => 0,
            F::Cancel => 1,
            _ => usize::MAX,
        };
        buttons(f, app, Rect::new(inner.x, cy + 2, inner.width, 1), &[tr(l, "FtStart"), tr(l, "Cancel")], focus_btn, hits);
        let warning = if self.req.host_type == HostType::Tso {
            tn3270_core::ft::tso_quote_suggestion(&self.host.text(), tr(l, "FtMemberWord"))
                .map(|(full, member)| trf(l, "FtTsoQuoteHint", &[&full, &member]))
        } else {
            None
        };
        let bottom = Rect::new(inner.x, cy + 3, inner.width, 3);
        if let Some(e) = &self.error {
            f.render_widget(Paragraph::new(format!("⚠ {e}")).style(app.st(Ui::Error, Ui::Dialog)).wrap(Wrap { trim: true }), bottom);
        } else if let Some(w) = warning {
            f.render_widget(Paragraph::new(format!("⚠ {w}")).style(app.st(Ui::Warning, Ui::Dialog)).wrap(Wrap { trim: true }), bottom);
        }
    }
}

/// Nome local sugerido a partir do nome no host.
pub fn suggested_name(host: &str) -> String {
    let h = host.trim().trim_matches('\'');
    if let (Some(a), Some(b)) = (h.find('('), h.find(')')) {
        if b > a + 1 {
            return format!("{}.txt", h[a + 1..b].to_lowercase());
        }
    }
    let parts: Vec<&str> = h.split_whitespace().collect();
    let name = match parts.as_slice() {
        [] => "download".to_string(),
        [one] => one.to_lowercase(),
        [fname, ftype, ..] => format!("{}.{}", fname.to_lowercase(), ftype.to_lowercase()),
    };
    name.replace(['/', '\\', ':'], "_")
}

// ---------------------------------------------------------------------- progresso

pub fn handle_progress_key(handle: &TransferHandle, k: &KeyEvent) -> Outcome {
    let finished = handle.status().is_finished();
    match k.code {
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') if finished => Outcome::Close,
        KeyCode::Esc => {
            handle.cancel();
            Outcome::Keep
        }
        _ => Outcome::Keep,
    }
}

pub fn draw_progress(f: &mut Frame, app: &App, handle: &TransferHandle, hits: &mut Vec<(Rect, Hit)>) {
    let l = app.lang;
    let st = handle.status();
    let area = f.area();
    let w = 74.min(area.width.saturating_sub(2));
    let r = centered(area, w, 12);
    let finished = st.is_finished();
    let close_hint = format!("Enter/Esc · {}", tr(l, "Close"));
    let hint = if finished { close_hint.as_str() } else { tr(l, "FtProgressHint") };
    let inner = frame(
        f,
        app,
        r,
        &title(l, st.direction),
        hint,
        matches!(&st.phase, TransferPhase::Finished(o) if !matches!(o, TransferOutcome::Success(_))),
    );
    hits.push((r, Hit::Dialog(None)));
    let (from, to) = match st.direction {
        Direction::Send => (st.local_file.display().to_string(), st.host_file.clone()),
        Direction::Receive => (st.host_file.clone(), st.local_file.display().to_string()),
    };
    let mut lines = vec![
        Line::styled(from, app.st(Ui::DialogText, Ui::Dialog)),
        Line::styled(format!("→ {to}"), app.st(Ui::DialogText, Ui::Dialog)),
        Line::styled(st.command.clone(), app.st(Ui::Dim, Ui::Dialog)),
        Line::raw(""),
    ];
    let gauge_y = inner.y + 4;
    match &st.phase {
        TransferPhase::Finished(o) => {
            let (ok, text) = outcome_text(l, o);
            let (head, style) =
                if ok { (tr(l, "FtDone"), app.st(Ui::Ok, Ui::Dialog)) } else { (tr(l, "FtFailed"), app.st(Ui::Error, Ui::Dialog)) };
            lines.push(Line::styled(format!("{} {head}", if ok { "✔" } else { "✖" }), style.add_modifier(Modifier::BOLD)));
            lines.push(Line::styled(text, app.st(Ui::DialogText, Ui::Dialog)));
            lines.push(Line::styled(trf(l, "FtBytes", &[&st.bytes]), app.st(Ui::Dim, Ui::Dialog)));
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
        }
        phase => {
            f.render_widget(Paragraph::new(lines), inner);
            let secs = st.started.elapsed().as_secs_f32();
            let label = match phase {
                TransferPhase::Starting => tr(l, "FtStarting").to_string(),
                TransferPhase::Cancelling => tr(l, "FtCancelling").to_string(),
                _ => trf(l, "FtBytes", &[&st.bytes]),
            };
            let gauge_area = Rect::new(inner.x, gauge_y, inner.width, 1);
            match st.total.filter(|t| *t > 0 && *phase == TransferPhase::Running) {
                Some(total) => {
                    let ratio = (st.bytes as f64 / total as f64).clamp(0.0, 1.0);
                    f.render_widget(
                        Gauge::default().ratio(ratio).label(format!("{:.0}%", ratio * 100.0)).gauge_style(app.st(Ui::Selected, Ui::Input)),
                        gauge_area,
                    );
                }
                None => {
                    const SPIN: [&str; 4] = ["|", "/", "-", "\\"];
                    let s = SPIN[(secs * 6.0) as usize % 4];
                    f.render_widget(Paragraph::new(format!("{s} {label}")).style(app.st(Ui::Accent, Ui::Dialog)), gauge_area);
                }
            }
            f.render_widget(
                Paragraph::new(format!("{label}   ({secs:.0} s)")).style(app.st(Ui::DialogText, Ui::Dialog)),
                Rect::new(inner.x, gauge_y + 2, inner.width, 1),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_names_and_completion() {
        assert_eq!(suggested_name("'IBMUSER.JCL(TESTE)'"), "teste.txt");
        assert_eq!(suggested_name("PROFILE EXEC A"), "profile.exec");
        let dir = std::env::temp_dir().join(format!("tn3270-complete-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("relatorios")).unwrap();
        std::fs::write(dir.join("relatorio-2026.txt"), "x").unwrap();
        let base = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
        assert_eq!(complete_path(&format!("{base}rel")).as_deref(), Some(format!("{base}relatorio").as_str()));
        assert_eq!(
            complete_path(&format!("{base}relatorios")).as_deref(),
            Some(format!("{base}relatorios{}", std::path::MAIN_SEPARATOR).as_str())
        );
        assert!(complete_path(&format!("{base}zzz")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
