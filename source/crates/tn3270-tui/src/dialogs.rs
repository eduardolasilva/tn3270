//! Diálogos modais: sair, ligação, listas, teclado PF, entrada de texto, visualizador, ajuda e paleta.

use crate::actions::{Action, HelpTab};
use crate::app::App;
use crate::colors::Ui;
use crate::text_input::TextInput;
use crate::ui::{centered, Hit};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;
use tn3270_core::config::ConnectionProfile;
use tn3270_core::consts::aid;
use tn3270_core::i18n::{tr, trf};
use tn3270_core::{CodePage, ScreenModel};

pub enum Outcome {
    Keep,
    Close,
    Act(Action),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DHit {
    Item(usize),
    Button(usize),
    Tab(usize),
    Link(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Profiles,
    Macros,
    Languages,
}

pub enum Dialog {
    Quit { yes: bool },
    Connect(ConnectForm),
    List { kind: ListKind, title: String, items: Vec<(String, String, Action)>, empty: String, sel: usize },
    Keypad { sel: usize },
    Input { title: String, prompt: String, input: TextInput, on_enter: fn(String) -> Action },
    Viewer { title: String, lines: Vec<String>, scroll: usize },
    Help { tab: HelpTab, scroll: usize },
    Palette { input: TextInput, sel: usize },
    Transfer(crate::ft_form::TransferForm),
    TransferProgress(tn3270_core::ft::TransferHandle),
}

fn ctrl_char(k: &KeyEvent) -> Option<char> {
    match k.code {
        KeyCode::Char(c) if k.modifiers.contains(KeyModifiers::CONTROL) && !k.modifiers.contains(KeyModifiers::ALT) => {
            Some(c.to_ascii_lowercase())
        }
        _ => None,
    }
}

const KEYPAD_COLS: usize = 6;

fn keypad_cells() -> Vec<(String, Action)> {
    let mut v: Vec<(String, Action)> = (1..=24u8).map(|n| (format!("PF{n}"), Action::Aid(aid::pf(n).unwrap_or(aid::ENTER)))).collect();
    v.push(("PA1".into(), Action::Aid(aid::PA1)));
    v.push(("PA2".into(), Action::Aid(aid::PA2)));
    v.push(("PA3".into(), Action::Aid(aid::PA3)));
    v.push(("Clear".into(), Action::Aid(aid::CLEAR)));
    v.push(("Attn".into(), Action::Attn));
    v.push(("SysReq".into(), Action::Aid(aid::SYSREQ)));
    v
}

fn list_nav(sel: &mut usize, len: usize, code: KeyCode, page: usize) {
    if len == 0 {
        return;
    }
    match code {
        KeyCode::Up => *sel = if *sel == 0 { len - 1 } else { *sel - 1 },
        KeyCode::Down => *sel = (*sel + 1) % len,
        KeyCode::PageUp => *sel = sel.saturating_sub(page),
        KeyCode::PageDown => *sel = (*sel + page).min(len - 1),
        KeyCode::Home => *sel = 0,
        KeyCode::End => *sel = len - 1,
        _ => {}
    }
}

impl Dialog {
    /// Colar (bracketed paste) no campo de texto ativo.
    pub fn paste(&mut self, text: &str) {
        let first = text.lines().next().unwrap_or("");
        match self {
            Dialog::Input { input, .. } => input.insert_str(first),
            Dialog::Palette { input, sel } => {
                input.insert_str(first);
                *sel = 0;
            }
            Dialog::Connect(form) => {
                if let Some(t) = form.text_mut() {
                    t.insert_str(first.trim());
                }
            }
            Dialog::Transfer(form) => form.paste(first),
            _ => {}
        }
    }

    pub fn handle_key(&mut self, k: &KeyEvent, app: &App) -> Outcome {
        // Ctrl+Q / Ctrl+C sai sempre (com confirmação se houver sessão)
        // Durante a transferência o Esc cancela-a (não fecha a janela)
        if let Dialog::TransferProgress(h) = self {
            if !matches!(ctrl_char(k), Some('q' | 'c')) {
                return crate::ft_form::handle_progress_key(h, k);
            }
        }
        if matches!(ctrl_char(k), Some('q' | 'c')) {
            return match self {
                Dialog::Quit { .. } => Outcome::Act(Action::QuitNow),
                _ => Outcome::Act(Action::Quit),
            };
        }
        if k.code == KeyCode::Esc {
            return Outcome::Close;
        }
        match self {
            Dialog::Quit { yes } => {
                match k.code {
                    KeyCode::Left | KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => *yes = !*yes,
                    KeyCode::Enter => return if *yes { Outcome::Act(Action::QuitNow) } else { Outcome::Close },
                    KeyCode::Char(c) if tr(app.lang, "TuiYesKeys").contains(c) => return Outcome::Act(Action::QuitNow),
                    KeyCode::Char(_) => return Outcome::Close,
                    _ => {}
                }
                Outcome::Keep
            }
            Dialog::Connect(form) => form.handle_key(k),
            Dialog::Transfer(form) => form.handle_key(k, app.lang),
            Dialog::TransferProgress(h) => crate::ft_form::handle_progress_key(h, k),
            Dialog::List { kind, items, sel, .. } => {
                match k.code {
                    KeyCode::Enter => return items.get(*sel).map_or(Outcome::Keep, |i| Outcome::Act(i.2.clone())),
                    KeyCode::Char('e' | 'E') if *kind == ListKind::Profiles => {
                        if let Some((_, _, Action::ConnectProfile(n))) = items.get(*sel) {
                            return Outcome::Act(Action::EditProfile(n.clone()));
                        }
                    }
                    KeyCode::Delete if *kind == ListKind::Profiles => {
                        if let Some((_, _, Action::ConnectProfile(n))) = items.get(*sel) {
                            return Outcome::Act(Action::DeleteProfile(n.clone()));
                        }
                    }
                    code => list_nav(sel, items.len(), code, 8),
                }
                Outcome::Keep
            }
            Dialog::Keypad { sel } => {
                let cells = keypad_cells();
                let n = cells.len();
                match k.code {
                    KeyCode::Left => *sel = (*sel + n - 1) % n,
                    KeyCode::Right | KeyCode::Tab => *sel = (*sel + 1) % n,
                    KeyCode::Up => *sel = (*sel + n - KEYPAD_COLS) % n,
                    KeyCode::Down => *sel = (*sel + KEYPAD_COLS) % n,
                    KeyCode::Enter | KeyCode::Char(' ') => return Outcome::Act(cells[*sel].1.clone()),
                    KeyCode::F(f @ 1..=12) => {
                        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
                        return Outcome::Act(Action::Aid(aid::pf(f + if shift { 12 } else { 0 }).unwrap_or(aid::ENTER)));
                    }
                    _ => {}
                }
                Outcome::Keep
            }
            Dialog::Input { input, on_enter, .. } => {
                if k.code == KeyCode::Enter {
                    let t = input.text();
                    return if t.trim().is_empty() { Outcome::Keep } else { Outcome::Act(on_enter(t.trim().to_string())) };
                }
                input.handle_key(k);
                Outcome::Keep
            }
            Dialog::Viewer { lines, scroll, .. } => {
                let max = lines.len().saturating_sub(1);
                match k.code {
                    KeyCode::Enter | KeyCode::Char('q') => return Outcome::Close,
                    KeyCode::Up => *scroll = scroll.saturating_sub(1),
                    KeyCode::Down => *scroll = (*scroll + 1).min(max),
                    KeyCode::PageUp => *scroll = scroll.saturating_sub(10),
                    KeyCode::PageDown | KeyCode::Char(' ') => *scroll = (*scroll + 10).min(max),
                    KeyCode::Home => *scroll = 0,
                    KeyCode::End => *scroll = max,
                    _ => {}
                }
                Outcome::Keep
            }
            Dialog::Help { tab, scroll } => {
                let i = HelpTab::ALL.iter().position(|t| t == tab).unwrap_or(0);
                match k.code {
                    KeyCode::Right | KeyCode::Tab => {
                        *tab = HelpTab::ALL[(i + 1) % 4];
                        *scroll = 0;
                    }
                    KeyCode::Left | KeyCode::BackTab => {
                        *tab = HelpTab::ALL[(i + 3) % 4];
                        *scroll = 0;
                    }
                    KeyCode::Char(c @ '1'..='4') => {
                        *tab = HelpTab::ALL[(c as u8 - b'1') as usize];
                        *scroll = 0;
                    }
                    KeyCode::Up => *scroll = scroll.saturating_sub(1),
                    KeyCode::Down => *scroll += 1,
                    KeyCode::PageUp => *scroll = scroll.saturating_sub(10),
                    KeyCode::PageDown | KeyCode::Char(' ') => *scroll += 10,
                    KeyCode::Home => *scroll = 0,
                    KeyCode::Enter | KeyCode::Char('q') => return Outcome::Close,
                    _ => {}
                }
                Outcome::Keep
            }
            Dialog::Palette { input, sel } => {
                let entries = app.palette_entries(&input.text());
                match k.code {
                    KeyCode::Enter => return entries.into_iter().nth(*sel).map_or(Outcome::Keep, |e| Outcome::Act(e.2)),
                    KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => list_nav(sel, entries.len(), k.code, 10),
                    _ => {
                        if input.handle_key(k) {
                            *sel = 0;
                        }
                    }
                }
                Outcome::Keep
            }
        }
    }

    pub fn handle_mouse(&mut self, hit: Option<DHit>, kind: MouseEventKind, app: &App) -> Outcome {
        match kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let code = if kind == MouseEventKind::ScrollUp { KeyCode::Up } else { KeyCode::Down };
                if matches!(self, Dialog::Viewer { .. } | Dialog::Help { .. } | Dialog::List { .. } | Dialog::Palette { .. }) {
                    return self.handle_key(&KeyEvent::new(code, KeyModifiers::NONE), app);
                }
                Outcome::Keep
            }
            MouseEventKind::Down(_) => match (self, hit) {
                (Dialog::Quit { .. }, Some(DHit::Button(0))) => Outcome::Act(Action::QuitNow),
                (Dialog::Quit { .. }, Some(DHit::Button(_))) => Outcome::Close,
                (Dialog::Connect(form), Some(h)) => form.click(h),
                (Dialog::Transfer(form), Some(h)) => form.click(h, app.lang),
                (Dialog::List { items, sel, .. }, Some(DHit::Item(i))) => {
                    if *sel == i {
                        items.get(i).map_or(Outcome::Keep, |e| Outcome::Act(e.2.clone()))
                    } else {
                        *sel = i;
                        Outcome::Keep
                    }
                }
                (Dialog::Keypad { .. }, Some(DHit::Item(i))) => keypad_cells().get(i).map_or(Outcome::Keep, |c| Outcome::Act(c.1.clone())),
                (Dialog::Help { tab, scroll }, Some(DHit::Tab(i))) => {
                    *tab = HelpTab::ALL[i.min(3)];
                    *scroll = 0;
                    Outcome::Keep
                }
                (Dialog::Help { .. }, Some(DHit::Link(i))) => Outcome::Act(Action::OpenUrl(tn3270_core::art::LINKS[i.min(1)].to_string())),
                (Dialog::Palette { input, .. }, Some(DHit::Item(i))) => {
                    app.palette_entries(&input.text()).into_iter().nth(i).map_or(Outcome::Keep, |e| Outcome::Act(e.2))
                }
                (_, Some(DHit::Button(_))) => Outcome::Close,
                _ => Outcome::Keep,
            },
            _ => Outcome::Keep,
        }
    }

    // ------------------------------------------------------------------ desenho

    pub fn draw(&self, f: &mut Frame, app: &App, hits: &mut Vec<(Rect, Hit)>) {
        let area = f.area();
        let l = app.lang;
        match self {
            Dialog::Quit { yes } => {
                let q = match &app.profile {
                    Some(p) if app.is_connected() => trf(l, "TuiQuitQuestion", &[&p.host]),
                    _ => tr(l, "TuiQuitQuestionIdle").to_string(),
                };
                let w = (q.chars().count() as u16 + 6).clamp(34, area.width.saturating_sub(2).max(10));
                let r = centered(area, w, 6);
                let inner = frame(f, app, r, tr(l, "TuiQuitTitle"), "", true);
                hits.push((r, Hit::Dialog(None)));
                f.render_widget(
                    Paragraph::new(q).style(app.st(Ui::DialogText, Ui::Dialog)).wrap(ratatui::widgets::Wrap { trim: true }),
                    inner,
                );
                buttons(
                    f,
                    app,
                    Rect::new(inner.x, inner.y + inner.height.saturating_sub(1), inner.width, 1),
                    &[tr(l, "Yes"), tr(l, "No")],
                    if *yes { 0 } else { 1 },
                    hits,
                );
            }
            Dialog::Connect(form) => form.draw(f, app, hits),
            Dialog::Transfer(form) => form.draw(f, app, hits),
            Dialog::TransferProgress(h) => crate::ft_form::draw_progress(f, app, h, hits),
            Dialog::List { kind, title, items, empty, sel } => {
                let hint = if *kind == ListKind::Profiles { tr(l, "TuiProfilesHint") } else { tr(l, "TuiListHint") };
                let w = items
                    .iter()
                    .map(|i| i.0.chars().count() + i.1.chars().count() + 6)
                    .chain([empty.chars().count() + 4, hint.chars().count() + 4, title.chars().count() + 6, 40])
                    .max()
                    .unwrap_or(40) as u16;
                let h = (items.len().max(1) as u16 + 2).min(area.height.saturating_sub(2));
                let r = centered(area, w.min(area.width.saturating_sub(2)), h);
                let inner = frame(f, app, r, title, hint, false);
                hits.push((r, Hit::Dialog(None)));
                if items.is_empty() {
                    f.render_widget(Paragraph::new(empty.as_str()).style(app.st(Ui::Dim, Ui::Dialog)), inner);
                    return;
                }
                list_rows(f, app, inner, items.iter().map(|i| (i.0.as_str(), i.1.as_str())), *sel, hits);
            }
            Dialog::Keypad { sel } => {
                let cells = keypad_cells();
                let rows = cells.len().div_ceil(KEYPAD_COLS) as u16;
                let cw = 9u16;
                let r = centered(area, cw * KEYPAD_COLS as u16 + 4, rows * 2 + 3);
                let title = tr(l, "TuiPfKeypad").trim_end_matches('…').to_string();
                let inner = frame(f, app, r, &title, tr(l, "TuiListHint"), false);
                hits.push((r, Hit::Dialog(None)));
                for (i, (label, _)) in cells.iter().enumerate() {
                    let (row, col) = ((i / KEYPAD_COLS) as u16, (i % KEYPAD_COLS) as u16);
                    let cell = Rect::new(inner.x + 1 + col * cw, inner.y + 1 + row * 2, cw - 1, 1);
                    let style = if i == *sel {
                        app.st(Ui::SelectedText, Ui::Selected).add_modifier(Modifier::BOLD)
                    } else {
                        app.st(Ui::BarText, Ui::Bar)
                    };
                    f.render_widget(Paragraph::new(format!("{label:^w$}", w = (cw - 1) as usize)).style(style), cell);
                    hits.push((cell, Hit::Dialog(Some(DHit::Item(i)))));
                }
            }
            Dialog::Input { title, prompt, input, .. } => {
                let w = (prompt.chars().count() as u16 + 4).clamp(50, area.width.saturating_sub(2).max(20));
                let prompt_lines = textwrap_count(prompt, w.saturating_sub(4) as usize) as u16;
                let r = centered(area, w, prompt_lines + 5);
                let inner = frame(f, app, r, title, tr(l, "TuiInputHint"), false);
                hits.push((r, Hit::Dialog(None)));
                f.render_widget(
                    Paragraph::new(prompt.as_str()).style(app.st(Ui::DialogText, Ui::Dialog)).wrap(ratatui::widgets::Wrap { trim: false }),
                    Rect::new(inner.x, inner.y, inner.width, prompt_lines),
                );
                let field = Rect::new(inner.x, inner.y + prompt_lines + 1, inner.width, 1);
                text_field(f, app, field, input, true);
            }
            Dialog::Viewer { title, lines, scroll } => {
                let w = lines.iter().map(|l| l.chars().count()).max().unwrap_or(20).max(title.chars().count() + 4).max(40) as u16 + 4;
                let h = (lines.len() as u16 + 2).min(area.height.saturating_sub(2));
                let r = centered(area, w.min(area.width.saturating_sub(2)), h);
                let inner = frame(f, app, r, title, tr(l, "TuiViewerHint"), false);
                hits.push((r, Hit::Dialog(None)));
                let text: Vec<Line> = lines.iter().skip(*scroll).map(|s| Line::raw(s.as_str())).collect();
                f.render_widget(Paragraph::new(text).style(app.st(Ui::DialogText, Ui::Dialog)), inner);
            }
            Dialog::Help { tab, scroll } => draw_help(f, app, *tab, *scroll, hits),
            Dialog::Palette { input, sel } => {
                let entries = app.palette_entries(&input.text());
                let w = (tr(l, "TuiPalettePrompt").chars().count() as u16 + 4).max(76).min(area.width.saturating_sub(2));
                let h = 18.min(area.height.saturating_sub(2));
                let r = Rect::new(area.x + (area.width - w) / 2, area.y + 2.min(area.height.saturating_sub(h)), w, h);
                let inner = frame(f, app, r, tr(l, "TuiPaletteTitle"), tr(l, "TuiListHint"), false);
                hits.push((r, Hit::Dialog(None)));
                text_field(f, app, Rect::new(inner.x, inner.y, inner.width, 1), input, true);
                f.render_widget(
                    Paragraph::new(tr(l, "TuiPalettePrompt")).style(app.st(Ui::Dim, Ui::Dialog)),
                    Rect::new(inner.x, inner.y + 1, inner.width, 1),
                );
                let list = Rect::new(inner.x, inner.y + 2, inner.width, inner.height.saturating_sub(2));
                list_rows(f, app, list, entries.iter().map(|e| (e.0.as_str(), e.1.as_str())), *sel, hits);
            }
        }
    }
}

fn textwrap_count(text: &str, width: usize) -> usize {
    text.lines().map(|l| l.chars().count().max(1).div_ceil(width.max(1))).sum::<usize>().max(1)
}

/// Moldura de diálogo; devolve a área interior (com margem de 1 coluna).
pub fn frame(f: &mut Frame, app: &App, r: Rect, title: &str, footer: &str, warn: bool) -> Rect {
    f.render_widget(Clear, r);
    let border = if warn { Ui::Warning } else { Ui::Border };
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(if app.ascii { BorderType::Plain } else { BorderType::Rounded })
        .border_style(app.st(border, Ui::Dialog))
        .title(Span::styled(format!(" {title} "), app.st(Ui::Accent, Ui::Dialog).add_modifier(Modifier::BOLD)))
        .style(app.st(Ui::DialogText, Ui::Dialog));
    let fits = (footer.chars().count() as u16) + 4 <= r.width;
    if !footer.is_empty() && fits {
        block = block.title_bottom(Span::styled(format!(" {footer} "), app.st(Ui::Dim, Ui::Dialog)));
    }
    let inner = block.inner(r);
    f.render_widget(block, r);
    let mut inner = Rect::new(inner.x + 1, inner.y, inner.width.saturating_sub(2), inner.height);
    if !footer.is_empty() && !fits && inner.height > 2 {
        // Dica demasiado longa para a moldura: última linha interior
        inner.height -= 1;
        f.render_widget(
            Paragraph::new(footer.to_string()).style(app.st(Ui::Dim, Ui::Dialog)).wrap(ratatui::widgets::Wrap { trim: true }),
            Rect::new(inner.x, inner.bottom(), inner.width, 1),
        );
    }
    inner
}

pub(crate) fn buttons(f: &mut Frame, app: &App, row: Rect, labels: &[&str], focus: usize, hits: &mut Vec<(Rect, Hit)>) {
    let total: u16 = labels.iter().map(|l| l.chars().count() as u16 + 6).sum();
    let mut x = row.x + row.width.saturating_sub(total) / 2;
    for (i, label) in labels.iter().enumerate() {
        let text = format!("[ {label} ]");
        let w = text.chars().count() as u16;
        let style =
            if i == focus { app.st(Ui::SelectedText, Ui::Selected).add_modifier(Modifier::BOLD) } else { app.st(Ui::DialogText, Ui::Bar) };
        let r = Rect::new(x, row.y, w.min(row.right().saturating_sub(x)), 1);
        f.render_widget(Paragraph::new(text).style(style), r);
        hits.push((r, Hit::Dialog(Some(DHit::Button(i)))));
        x += w + 2;
    }
}

pub(crate) fn text_field(f: &mut Frame, app: &App, r: Rect, input: &TextInput, focused: bool) {
    let (visible, cur) = input.view(r.width.saturating_sub(1) as usize);
    let style = if focused { app.st(Ui::BarText, Ui::Input).add_modifier(Modifier::UNDERLINED) } else { app.st(Ui::DialogText, Ui::Input) };
    f.render_widget(Paragraph::new(format!("{visible:<w$}", w = r.width as usize)).style(style), r);
    if focused {
        f.set_cursor_position(Position::new(r.x + cur as u16, r.y));
    }
}

/// Linhas de lista com rolagem para manter a seleção visível.
fn list_rows<'a>(
    f: &mut Frame,
    app: &App,
    r: Rect,
    rows: impl Iterator<Item = (&'a str, &'a str)>,
    sel: usize,
    hits: &mut Vec<(Rect, Hit)>,
) {
    let rows: Vec<_> = rows.collect();
    let h = r.height as usize;
    if h == 0 {
        return;
    }
    let first = sel.saturating_sub(h - 1);
    for (i, (label, detail)) in rows.iter().enumerate().skip(first).take(h) {
        let y = r.y + (i - first) as u16;
        let line_r = Rect::new(r.x, y, r.width, 1);
        let selected = i == sel;
        let (fg, bg) = if selected { (Ui::SelectedText, Ui::Selected) } else { (Ui::DialogText, Ui::Dialog) };
        let marker = if selected {
            if app.ascii {
                "> "
            } else {
                "▸ "
            }
        } else {
            "  "
        };
        let left = format!("{marker}{label}");
        let pad = (r.width as usize).saturating_sub(left.chars().count() + detail.chars().count() + 1);
        let line = Line::from(vec![
            Span::styled(left, app.st(fg, bg).add_modifier(if selected { Modifier::BOLD } else { Modifier::empty() })),
            Span::styled(" ".repeat(pad), app.st(fg, bg)),
            Span::styled(format!("{detail} "), app.st(if selected { fg } else { Ui::Dim }, bg)),
        ]);
        f.render_widget(Paragraph::new(line), line_r);
        hits.push((line_r, Hit::Dialog(Some(DHit::Item(i)))));
    }
}

// ---------------------------------------------------------------------- ajuda

fn help_lines(app: &App, tab: HelpTab) -> Vec<Line<'static>> {
    let l = app.lang;
    let plain = |s: &str| s.lines().map(|x| Line::raw(x.to_string())).collect::<Vec<_>>();
    match tab {
        HelpTab::Keys => {
            let mut v = plain(tr(l, "KeysCommon"));
            v.push(Line::raw(""));
            v.extend(plain(tr(l, "KeysTui")));
            v
        }
        HelpTab::Menus => plain(tr(l, "TuiMenusText")),
        HelpTab::Cli => plain(tr(l, "TuiCliText")),
        HelpTab::About => {
            let mut v: Vec<Line> = tn3270_core::art::dino_lines()
                .into_iter()
                .map(|s| Line::styled(format!("  {s}"), app.st(Ui::Dino, Ui::Dialog).add_modifier(Modifier::BOLD)))
                .collect();
            v.push(Line::raw(""));
            v.push(Line::styled(
                format!("  {}  v{}", tr(l, "AppTitle"), env!("CARGO_PKG_VERSION")),
                app.st(Ui::BarText, Ui::Dialog).add_modifier(Modifier::BOLD),
            ));
            v.push(Line::styled(
                format!("  {}", trf(l, "CreatedBy", &[&tn3270_core::art::AUTHOR])),
                app.st(Ui::Accent, Ui::Dialog).add_modifier(Modifier::BOLD),
            ));
            for url in tn3270_core::art::LINKS {
                v.push(Line::styled(format!("  {url}"), app.st(Ui::Selected, Ui::Dialog).add_modifier(Modifier::UNDERLINED)));
            }
            v.push(Line::raw(""));
            v.extend(tr(l, "TuiAboutBody").lines().map(|x| Line::raw(format!("  {x}"))));
            v.push(Line::raw(""));
            v.push(Line::styled(
                format!(
                    "  {}: {}  ·  {}: {}",
                    tr(l, "TuiColorsLabel"),
                    app.colors.label(),
                    "TERM",
                    std::env::var("TERM").unwrap_or_else(|_| "-".into())
                ),
                app.st(Ui::Dim, Ui::Dialog),
            ));
            v
        }
    }
}

fn draw_help(f: &mut Frame, app: &App, tab: HelpTab, scroll: usize, hits: &mut Vec<(Rect, Hit)>) {
    let area = f.area();
    let l = app.lang;
    let w = 84.min(area.width.saturating_sub(2));
    let content = HelpTab::ALL.iter().map(|t| help_lines(app, *t).len()).max().unwrap_or(20) as u16;
    let h = (content + 5).min(area.height.saturating_sub(2));
    let r = centered(area, w, h);
    let title = tr(l, "MenuHelp").to_string();
    let inner = frame(f, app, r, &title, tr(l, "TuiHelpTabsHint"), false);
    hits.push((r, Hit::Dialog(None)));
    // Separadores
    let mut x = inner.x;
    for (i, t) in HelpTab::ALL.iter().enumerate() {
        let label = format!(" {} {} ", i + 1, tr(l, t.key()));
        let wl = label.chars().count() as u16;
        if x + wl > inner.right() {
            break;
        }
        let style =
            if *t == tab { app.st(Ui::SelectedText, Ui::Selected).add_modifier(Modifier::BOLD) } else { app.st(Ui::BarText, Ui::Bar) };
        let tr_ = Rect::new(x, inner.y, wl, 1);
        f.render_widget(Paragraph::new(label).style(style), tr_);
        hits.push((tr_, Hit::Dialog(Some(DHit::Tab(i)))));
        x += wl + 1;
    }
    let body = Rect::new(inner.x, inner.y + 2, inner.width, inner.height.saturating_sub(2));
    let lines = help_lines(app, tab);
    let max_scroll = lines.len().saturating_sub(body.height as usize);
    let text: Vec<Line> = lines.into_iter().skip(scroll.min(max_scroll)).collect();
    // Ligações clicáveis (Sobre)
    for (y, line) in text.iter().enumerate().take(body.height as usize) {
        let content: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        if let Some(i) = tn3270_core::art::LINKS.iter().position(|u| content.trim() == *u) {
            let w = (content.trim_end().chars().count() as u16).min(body.width);
            hits.push((Rect::new(body.x, body.y + y as u16, w, 1), Hit::Dialog(Some(DHit::Link(i)))));
        }
    }
    f.render_widget(Paragraph::new(text).style(app.st(Ui::DialogText, Ui::Dialog)), body);
}

// ---------------------------------------------------------------------- formulário de ligação

pub struct ConnectForm {
    pub name: TextInput,
    pub host: TextInput,
    pub port: TextInput,
    pub lu: TextInput,
    pub model: ScreenModel,
    pub code_page: CodePage,
    pub color: bool,
    pub tn3270e: bool,
    pub tls: bool,
    pub insecure: bool,
    pub keepalive: u64,
    pub focus: usize,
    pub error: Option<String>,
    pub host_required: String,
}

const F_NAME: usize = 0;
const F_HOST: usize = 1;
const F_PORT: usize = 2;
const F_LU: usize = 3;
const F_MODEL: usize = 4;
const F_CP: usize = 5;
const F_COLOR: usize = 6;
const F_E: usize = 7;
const F_TLS: usize = 8;
const F_INSECURE: usize = 9;
const F_OK: usize = 10;
const F_CANCEL: usize = 11;
const F_COUNT: usize = 12;

impl ConnectForm {
    pub fn new(p: &ConnectionProfile, host_required: &str) -> ConnectForm {
        ConnectForm {
            name: TextInput::new(&p.name),
            host: TextInput::new(&p.host),
            port: TextInput::new(&p.port.to_string()),
            lu: TextInput::new(p.lu_name.as_deref().unwrap_or("")),
            model: p.model,
            code_page: p.code_page,
            color: p.extended_color,
            tn3270e: p.enable_tn3270e,
            tls: p.use_tls,
            insecure: p.allow_untrusted,
            keepalive: p.keepalive_secs,
            focus: if p.host.is_empty() { F_HOST } else { F_OK },
            error: None,
            host_required: host_required.to_string(),
        }
    }

    fn profile(&self) -> ConnectionProfile {
        let host = self.host.text().trim().to_string();
        let name = self.name.text().trim().to_string();
        ConnectionProfile {
            name: if name.is_empty() { host.clone() } else { name },
            port: self.port.text().trim().parse().unwrap_or(if self.tls { 992 } else { 23 }),
            host,
            use_tls: self.tls,
            allow_untrusted: self.insecure,
            lu_name: Some(self.lu.text().trim().to_string()).filter(|s| !s.is_empty()),
            model: self.model,
            code_page: self.code_page,
            extended_color: self.color,
            enable_tn3270e: self.tn3270e,
            keepalive_secs: self.keepalive,
        }
    }

    fn submit(&mut self) -> Outcome {
        if self.host.text().trim().is_empty() {
            self.error = Some(self.host_required.clone());
            self.focus = F_HOST;
            return Outcome::Keep;
        }
        Outcome::Act(Action::Connect(Box::new(self.profile())))
    }

    fn cycle(&mut self, dir: isize) {
        match self.focus {
            F_MODEL => {
                let all = ScreenModel::ALL;
                let i = all.iter().position(|m| *m == self.model).unwrap_or(0) as isize;
                self.model = all[(i + dir).rem_euclid(all.len() as isize) as usize];
            }
            F_CP => {
                let all = CodePage::ALL;
                let i = all.iter().position(|c| *c == self.code_page).unwrap_or(0) as isize;
                self.code_page = all[(i + dir).rem_euclid(all.len() as isize) as usize];
            }
            F_COLOR => self.color = !self.color,
            F_E => self.tn3270e = !self.tn3270e,
            F_TLS => {
                self.tls = !self.tls;
                // Ajusta a porta por omissão
                match (self.tls, self.port.text().trim()) {
                    (true, "23") => self.port.set("992"),
                    (false, "992") => self.port.set("23"),
                    _ => {}
                }
            }
            F_INSECURE => self.insecure = !self.insecure,
            _ => {}
        }
    }

    fn text_mut(&mut self) -> Option<&mut TextInput> {
        match self.focus {
            F_NAME => Some(&mut self.name),
            F_HOST => Some(&mut self.host),
            F_PORT => Some(&mut self.port),
            F_LU => Some(&mut self.lu),
            _ => None,
        }
    }

    fn handle_key(&mut self, k: &KeyEvent) -> Outcome {
        self.error = None;
        match k.code {
            KeyCode::Tab | KeyCode::Down => self.focus = (self.focus + 1) % F_COUNT,
            KeyCode::BackTab | KeyCode::Up => self.focus = (self.focus + F_COUNT - 1) % F_COUNT,
            KeyCode::Enter => {
                return match self.focus {
                    F_CANCEL => Outcome::Close,
                    _ => self.submit(),
                }
            }
            KeyCode::Left if self.text_mut().is_none() => {
                if self.focus == F_CANCEL {
                    self.focus = F_OK;
                } else {
                    self.cycle(-1);
                }
            }
            KeyCode::Right if self.text_mut().is_none() => {
                if self.focus == F_OK {
                    self.focus = F_CANCEL;
                } else {
                    self.cycle(1);
                }
            }
            KeyCode::Char(' ') if self.text_mut().is_none() => match self.focus {
                F_OK => return self.submit(),
                F_CANCEL => return Outcome::Close,
                _ => self.cycle(1),
            },
            KeyCode::Char(c) if self.focus == F_PORT && !c.is_ascii_digit() && !k.modifiers.contains(KeyModifiers::CONTROL) => {}
            _ => {
                if let Some(t) = self.text_mut() {
                    t.handle_key(k);
                }
            }
        }
        Outcome::Keep
    }

    fn click(&mut self, h: DHit) -> Outcome {
        self.error = None;
        match h {
            DHit::Item(i) => {
                let toggles = (F_MODEL..=F_INSECURE).contains(&i);
                let same = self.focus == i;
                self.focus = i;
                if toggles && (same || i >= F_COLOR) {
                    self.cycle(1);
                }
                Outcome::Keep
            }
            DHit::Button(0) => self.submit(),
            DHit::Button(_) => Outcome::Close,
            DHit::Tab(_) | DHit::Link(_) => Outcome::Keep,
        }
    }

    fn draw(&self, f: &mut Frame, app: &App, hits: &mut Vec<(Rect, Hit)>) {
        let l = app.lang;
        let area = f.area();
        let labels = [tr(l, "ProfileName"), tr(l, "Host"), tr(l, "Port"), tr(l, "LuName"), tr(l, "ScreenModel"), tr(l, "CodePage")];
        let lw = labels.iter().map(|s| s.chars().count()).max().unwrap_or(10) as u16 + 2;
        let w = (lw + 36).max(tr(l, "TuiFormHint").chars().count() as u16 + 4).min(area.width.saturating_sub(2));
        let r = centered(area, w, 16);
        let inner = frame(f, app, r, tr(l, "ConnectionTitle"), tr(l, "TuiFormHint"), false);
        hits.push((r, Hit::Dialog(None)));
        let fw = inner.width.saturating_sub(lw);
        let (chk_on, chk_off, left, right) = if app.ascii { ("[x]", "[ ]", "<", ">") } else { ("[✓]", "[ ]", "◀", "▶") };
        let label_style = |i: usize| {
            if self.focus == i {
                app.st(Ui::Accent, Ui::Dialog).add_modifier(Modifier::BOLD)
            } else {
                app.st(Ui::DialogText, Ui::Dialog)
            }
        };
        for (i, label) in labels.iter().enumerate() {
            let y = inner.y + i as u16;
            f.render_widget(Paragraph::new(*label).style(label_style(i)), Rect::new(inner.x, y, lw, 1));
            let field = Rect::new(inner.x + lw, y, fw, 1);
            hits.push((Rect::new(inner.x, y, inner.width, 1), Hit::Dialog(Some(DHit::Item(i)))));
            match i {
                F_NAME => text_field(f, app, field, &self.name, self.focus == i),
                F_HOST => text_field(f, app, field, &self.host, self.focus == i),
                F_PORT => text_field(f, app, Rect::new(field.x, y, 7.min(fw), 1), &self.port, self.focus == i),
                F_LU => text_field(f, app, Rect::new(field.x, y, 12.min(fw), 1), &self.lu, self.focus == i),
                _ => {
                    let value = if i == F_MODEL { self.model.label() } else { self.code_page.display_name().to_string() };
                    let style = if self.focus == i { app.st(Ui::SelectedText, Ui::Selected) } else { app.st(Ui::DialogText, Ui::Input) };
                    f.render_widget(Paragraph::new(format!("{left} {value} {right}")).style(style), field);
                }
            }
        }
        let checks = [
            (F_COLOR, self.color, "TerminalColor"),
            (F_E, self.tn3270e, "EnableTn3270E"),
            (F_TLS, self.tls, "UseTls"),
            (F_INSECURE, self.insecure, "AllowUntrusted"),
        ];
        for (n, (i, on, key)) in checks.iter().enumerate() {
            let y = inner.y + 7 + n as u16;
            let disabled = *i == F_INSECURE && !self.tls;
            let mut style = label_style(*i);
            if disabled && self.focus != *i {
                style = app.st(Ui::Dim, Ui::Dialog);
            }
            let row = Rect::new(inner.x, y, inner.width, 1);
            f.render_widget(Paragraph::new(format!("{} {}", if *on { chk_on } else { chk_off }, tr(l, key))).style(style), row);
            hits.push((row, Hit::Dialog(Some(DHit::Item(*i)))));
        }
        let focus_btn = match self.focus {
            F_OK => 0,
            F_CANCEL => 1,
            _ => usize::MAX,
        };
        buttons(f, app, Rect::new(inner.x, inner.y + 12, inner.width, 1), &[tr(l, "Connect"), tr(l, "Cancel")], focus_btn, hits);
        if let Some(e) = &self.error {
            f.render_widget(
                Paragraph::new(format!("⚠ {e}")).style(app.st(Ui::Error, Ui::Dialog)),
                Rect::new(inner.x, inner.y + 13, inner.width, 1),
            );
        }
    }
}
