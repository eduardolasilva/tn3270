//! Desenho da interface: barra de menus, ecrã 3270, OIA, barra de atalhos e menus abertos.

use crate::actions::Action;
use crate::app::App;
use crate::colors::{ColorMode, Ui};
use crate::dialogs::DHit;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;
use tn3270_core::config::Palette;
use tn3270_core::consts::highlight;
use tn3270_core::i18n::{tr, trf};
use tn3270_core::{KeyboardLock, ScreenSnapshot, SessionState};

/// Zonas clicáveis registadas durante o desenho (a última registada fica por cima).
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    MenuTitle(usize),
    MenuItem(usize, usize),
    Hint(Action),
    Screen,
    Dialog(Option<DHit>),
}

pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MenuState {
    pub menu: usize,
    pub item: usize,
}

impl App {
    pub fn st(&self, fg: Ui, bg: Ui) -> Style {
        if self.colors == ColorMode::None {
            return match fg {
                Ui::SelectedText => Style::default().add_modifier(Modifier::REVERSED),
                Ui::Accent | Ui::Error => Style::default().add_modifier(Modifier::BOLD),
                _ => Style::default(),
            };
        }
        Style::default().fg(self.colors.ui(fg)).bg(self.colors.ui(bg))
    }

    fn screen_bg(&self) -> Color {
        match self.colors {
            ColorMode::None => Color::Reset,
            _ => Color::Black,
        }
    }

    pub fn draw(&mut self, f: &mut Frame) {
        let mut hits = Vec::new();
        let area = f.area();
        let snap = self.session.as_ref().map(|s| s.snapshot());
        let (rows, cols) = match &snap {
            Some(s) => (s.rows as u16, s.cols as u16),
            None => (24, 80),
        };
        // Prioridade: ecrã + OIA > barra de menus > barra de atalhos
        let need = rows + 1;
        let show_menu = area.height > need;
        let show_hints = self.show_hints && area.height > need + 1;
        let top = area.y + show_menu as u16;
        let bottom = area.bottom() - show_hints as u16;
        let middle = Rect::new(area.x, top, area.width, bottom - top);
        f.render_widget(Block::default().style(Style::default().bg(self.screen_bg())), middle);

        // Num terminal 80×24 com modelo 2 não cabe a OIA: mostra só o ecrã
        let show_oia = middle.height >= need;
        let need = if show_oia { need } else { rows };
        if area.width < cols || middle.height < need {
            let msg = trf(self.lang, "TuiTooSmall", &[&cols, &need, &area.width, &area.height]);
            f.render_widget(Paragraph::new(msg).wrap(Wrap { trim: true }).style(self.st(Ui::Warning, Ui::Oia)), middle);
            self.screen_area = Rect::default();
        } else {
            let x0 = area.x + (area.width - cols) / 2;
            let y0 = middle.y + (middle.height - need) / 2;
            self.screen_area = Rect::new(x0, y0, cols, rows);
            hits.push((self.screen_area, Hit::Screen));
            match &snap {
                Some(s) => {
                    self.draw_screen(f, s, x0, y0);
                    if s.keyboard_lock != KeyboardLock::NotConnected && self.menu.is_none() && self.dialog.is_none() {
                        f.set_cursor_position(Position::new(x0 + s.cursor_col() as u16, y0 + s.cursor_row() as u16));
                    }
                }
                None => self.draw_welcome(f, self.screen_area),
            }
            if show_oia {
                self.draw_oia(f, snap.as_ref(), Rect::new(area.x, y0 + rows, area.width, 1));
            }
        }
        if show_menu {
            self.draw_menu_bar(f, Rect::new(area.x, area.y, area.width, 1), &mut hits);
        }
        if show_hints {
            self.draw_hints(f, Rect::new(area.x, area.bottom() - 1, area.width, 1), &mut hits);
        }
        if let Some(m) = self.menu {
            self.draw_dropdown(f, m, show_menu, &mut hits);
        }
        if let Some(d) = &self.dialog {
            d.draw(f, self, &mut hits);
        }
        self.hits = hits;
    }

    // ------------------------------------------------------------------ ecrã 3270

    fn draw_screen(&self, f: &mut Frame, snap: &ScreenSnapshot, x0: u16, y0: u16) {
        let bg = self.screen_bg();
        let buf = f.buffer_mut();
        for r in 0..snap.rows {
            for c in 0..snap.cols {
                let cell = snap.cell(r, c);
                let (cr, cg, cb) = self.palette.rgb(cell.color, cell.intensified);
                let fg = self.colors.rgb(cr, cg, cb);
                let mut style = Style::default().fg(fg).bg(bg);
                match cell.highlight {
                    highlight::REVERSE => style = style.add_modifier(Modifier::REVERSED),
                    highlight::UNDERSCORE => style = style.add_modifier(Modifier::UNDERLINED),
                    highlight::BLINK => style = style.add_modifier(Modifier::SLOW_BLINK),
                    _ => {}
                }
                if self.highlight_fields && cell.is_input {
                    style = match self.colors {
                        ColorMode::None | ColorMode::Ansi16 => style.add_modifier(Modifier::UNDERLINED),
                        m => style.bg(m.rgb(0x10, 0x28, 0x50)),
                    };
                }
                if cell.intensified && (self.palette == Palette::Color3279 || matches!(self.colors, ColorMode::None | ColorMode::Ansi16)) {
                    style = style.add_modifier(Modifier::BOLD);
                }
                let ch = if cell.hidden || cell.is_fa { ' ' } else { cell.ch };
                if let Some(target) = buf.cell_mut((x0 + c as u16, y0 + r as u16)) {
                    target.set_char(ch).set_style(style);
                }
            }
        }
    }

    /// Ecrã inicial sem sessão: dinossauro, nome e atalhos principais (centrados).
    fn draw_welcome(&self, f: &mut Frame, area: Rect) {
        let dino = tn3270_core::art::dino_lines();
        let dw = dino.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let mut lines: Vec<Line> = dino
            .into_iter()
            .map(|l| Line::styled(format!("{l:<dw$}"), Style::default().fg(self.colors.ui(Ui::Dino)).bg(self.screen_bg())))
            .collect();
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!("{}  v{}", tr(self.lang, "AppTitle"), env!("CARGO_PKG_VERSION")),
            Style::default().fg(self.colors.ui(Ui::BarText)).add_modifier(Modifier::BOLD),
        ));
        lines.push(Line::raw(""));
        let help: Vec<&str> = tr(self.lang, "TuiNoSession").lines().collect();
        let hw = help.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        for l in help {
            lines.push(Line::styled(format!("{l:<hw$}"), Style::default().fg(self.colors.ui(Ui::OiaText))));
        }
        let h = (lines.len() as u16).min(area.height);
        let r = Rect::new(area.x, area.y + area.height.saturating_sub(h) / 2, area.width, h);
        f.render_widget(
            Paragraph::new(lines).alignment(ratatui::layout::Alignment::Center).style(Style::default().bg(self.screen_bg())),
            r,
        );
    }

    // ------------------------------------------------------------------ barras

    pub fn status_text(&self) -> String {
        let l = self.lang;
        let Some(s) = &self.session else { return tr(l, "NotConnected").to_string() };
        let host = &s.options().host;
        match s.state() {
            SessionState::Connecting => trf(l, "StatusConnecting", &[host, &s.options().port]),
            SessionState::Negotiating => trf(l, "StatusNegotiating", &[host]),
            SessionState::Connected3270 => format!("{} · TN3270", trf(l, "StatusConnected", &[host])),
            SessionState::ConnectedTn3270E => {
                let mut t = format!("{} · TN3270E", trf(l, "StatusConnected", &[host]));
                if let Some(lu) = s.assigned_lu() {
                    t += &format!(" · LU {lu}");
                }
                t
            }
            SessionState::Disconnected => {
                let base = match s.disconnect_reason() {
                    Some(r) => trf(l, "StatusConnectionFailed", &[&r]),
                    None => tr(l, "StatusClosedByHost").to_string(),
                };
                format!("{base} · {}", tr(l, "TuiReconnectHint"))
            }
        }
    }

    fn draw_menu_bar(&self, f: &mut Frame, r: Rect, hits: &mut Vec<(Rect, Hit)>) {
        let bar = self.st(Ui::BarText, Ui::Bar);
        f.render_widget(Paragraph::new("").style(bar), r);
        let mut spans = vec![Span::styled(" TN3270 ", self.st(Ui::Bar, Ui::Accent).add_modifier(Modifier::BOLD)), Span::styled(" ", bar)];
        let mut x = r.x + 9;
        for (i, m) in self.menus().iter().enumerate() {
            let title = m.plain_title();
            let open = self.menu.is_some_and(|s| s.menu == i);
            let style = if open { self.st(Ui::SelectedText, Ui::Selected) } else { bar };
            let w = title.chars().count() as u16 + 2;
            if x + w > r.right() {
                break;
            }
            spans.push(Span::styled(" ", style));
            match m.hotkey() {
                Some((_, idx)) => {
                    for (j, ch) in title.chars().enumerate() {
                        let s = if j == idx { style.add_modifier(Modifier::UNDERLINED | Modifier::BOLD) } else { style };
                        spans.push(Span::styled(ch.to_string(), s));
                    }
                }
                None => spans.push(Span::styled(title.clone(), style)),
            }
            spans.push(Span::styled(" ", style));
            hits.push((Rect::new(x, r.y, w, 1), Hit::MenuTitle(i)));
            x += w;
        }
        f.render_widget(Paragraph::new(Line::from(spans)), r);

        // Indicadores à direita: gravação de macro, registo, relógio
        let mut right: Vec<Span> = Vec::new();
        if self.recorder.is_recording() {
            right.push(Span::styled(
                format!(" {} ", tr(self.lang, "MacroRecording")),
                self.st(Ui::Error, Ui::Bar).add_modifier(Modifier::BOLD),
            ));
        }
        if self.trace.is_some() {
            right.push(Span::styled(format!(" {} ", tr(self.lang, "LogIndicator")), self.st(Ui::Warning, Ui::Bar)));
        }
        right.push(Span::styled(format!(" {} ", chrono::Local::now().format("%H:%M")), self.st(Ui::Dim, Ui::Bar)));
        let rw: u16 = right.iter().map(|s| s.content.chars().count() as u16).sum();
        if x + rw < r.right() {
            f.render_widget(Paragraph::new(Line::from(right)), Rect::new(r.right() - rw, r.y, rw, 1));
        }
    }

    fn draw_dropdown(&self, f: &mut Frame, st: MenuState, bar_visible: bool, hits: &mut Vec<(Rect, Hit)>) {
        let menus = self.menus();
        let Some(menu) = menus.get(st.menu) else { return };
        let area = f.area();
        // Posição x do título
        let mut x = area.x + 9;
        for m in menus.iter().take(st.menu) {
            x += m.plain_title().chars().count() as u16 + 2;
        }
        let (check_on, radio_on, off) = if self.ascii { ("x", "*", " ") } else { ("✓", "●", " ") };
        let label_w = menu.items.iter().flatten().map(|i| i.label.chars().count()).max().unwrap_or(10);
        let short_w = menu.items.iter().flatten().map(|i| i.shortcut.chars().count()).max().unwrap_or(0);
        let inner_w = (2 + label_w + 3 + short_w + 1) as u16;
        let w = (inner_w + 2).min(area.width);
        let h = (menu.items.len() as u16 + 2).min(area.height.saturating_sub(bar_visible as u16));
        let x = x.min(area.right().saturating_sub(w));
        let r = Rect::new(x, area.y + bar_visible as u16, w, h);
        f.render_widget(Clear, r);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(if self.ascii { BorderType::Plain } else { BorderType::Rounded })
            .border_style(self.st(Ui::Border, Ui::Dialog))
            .style(self.st(Ui::DialogText, Ui::Dialog));
        let inner = block.inner(r);
        f.render_widget(block, r);
        hits.push((r, Hit::Dialog(None)));
        let is_radio = |a: &Action| matches!(a, Action::SetPalette(_));
        for (j, it) in menu.items.iter().enumerate().take(inner.height as usize) {
            let y = inner.y + j as u16;
            let row = Rect::new(inner.x, y, inner.width, 1);
            match it {
                None => {
                    let sep = if self.ascii { "-" } else { "─" };
                    f.render_widget(Paragraph::new(sep.repeat(inner.width as usize)).style(self.st(Ui::Border, Ui::Dialog)), row);
                }
                Some(it) => {
                    let selected = st.item == j;
                    let (fg, bg) = if selected {
                        (Ui::SelectedText, Ui::Selected)
                    } else if it.enabled {
                        (Ui::DialogText, Ui::Dialog)
                    } else {
                        (Ui::Dim, Ui::Dialog)
                    };
                    let mark = match it.check {
                        Some(true) if is_radio(&it.action) => radio_on,
                        Some(true) => check_on,
                        _ => off,
                    };
                    let label = format!("{mark} {:<lw$}", it.label, lw = label_w);
                    let line = Line::from(vec![
                        Span::styled(label, self.st(fg, bg).add_modifier(if selected { Modifier::BOLD } else { Modifier::empty() })),
                        Span::styled(format!("   {:>sw$} ", it.shortcut, sw = short_w), self.st(if selected { fg } else { Ui::Dim }, bg)),
                    ]);
                    f.render_widget(Paragraph::new(line), row);
                    if it.enabled {
                        hits.push((row, Hit::MenuItem(st.menu, j)));
                    }
                }
            }
        }
    }

    fn draw_oia(&self, f: &mut Frame, snap: Option<&ScreenSnapshot>, area: Rect) {
        let l = self.lang;
        let lock = match snap.map(|s| s.keyboard_lock) {
            None | Some(KeyboardLock::NotConnected) => tr(l, "LockNotConnected").to_string(),
            Some(other) => other.indicator().to_string(),
        };
        let hint = match (snap, &self.profile) {
            (Some(s), Some(p)) => {
                let (model_rows, _) = p.model.dimensions();
                (s.rows > model_rows && s.rows * s.cols > 1920).then(|| {
                    let model = match s.rows {
                        32 => "3",
                        43 => "4",
                        _ => "?",
                    };
                    trf(l, "HintScreenModel", &[&s.rows, &s.cols, &model])
                })
            }
            _ => None,
        };
        let raw_warning = self.warning.lock().unwrap().clone().filter(|w| !w.contains("enlarged"));
        let warning = self.message.clone().or(raw_warning).or(hint);
        let right = match snap {
            Some(s) => format!(
                "{} {}×{} CP{:03} {:02}/{:03}",
                if s.insert_mode { "INS" } else { "   " },
                s.rows,
                s.cols,
                self.profile.as_ref().map(|p| p.code_page.number()).unwrap_or(37),
                s.cursor_row() + 1,
                s.cursor_col() + 1
            ),
            None => String::new(),
        };
        let lock_style = if matches!(snap.map(|s| s.keyboard_lock), Some(KeyboardLock::Unlocked)) {
            self.st(Ui::Ok, Ui::Oia)
        } else {
            self.st(Ui::Error, Ui::Oia).add_modifier(Modifier::BOLD)
        };
        let mut spans = vec![
            Span::styled(format!(" {lock} "), lock_style),
            Span::styled(format!(" {} ", self.status_text()), self.st(Ui::OiaText, Ui::Oia)),
        ];
        if let Some(w) = warning {
            spans.push(Span::styled(format!(" ⚠ {w} "), self.st(Ui::Warning, Ui::Oia)));
        }
        // A parte direita fica sempre visível; a esquerda é truncada se preciso
        let right_len = right.chars().count();
        let budget = (area.width as usize).saturating_sub(right_len + 1);
        let mut used = 0;
        for span in spans.iter_mut() {
            let len = span.content.chars().count();
            if used + len > budget {
                let keep = budget.saturating_sub(used);
                let mut t: String = span.content.chars().take(keep.saturating_sub(1)).collect();
                if keep > 0 {
                    t.push('…');
                }
                span.content = t.into();
                used = budget;
            } else {
                used += len;
            }
        }
        spans.push(Span::styled(" ".repeat(budget - used + 1), self.st(Ui::OiaText, Ui::Oia)));
        spans.push(Span::styled(right, self.st(Ui::OiaText, Ui::Oia)));
        f.render_widget(Paragraph::new(Line::from(spans)).style(self.st(Ui::OiaText, Ui::Oia)), area);
    }

    fn draw_hints(&self, f: &mut Frame, r: Rect, hits: &mut Vec<(Rect, Hit)>) {
        f.render_widget(Paragraph::new("").style(self.st(Ui::DialogText, Ui::Dialog)), r);
        let mut x = r.x;
        let mut spans = Vec::new();
        for (key, label, action) in self.hints() {
            let w = (key.chars().count() + label.chars().count() + 3) as u16;
            if x + w > r.right() {
                break;
            }
            spans.push(Span::styled(format!(" {key}"), self.st(Ui::Accent, Ui::Dialog).add_modifier(Modifier::BOLD)));
            spans.push(Span::styled(format!(" {label} "), self.st(Ui::DialogText, Ui::Dialog)));
            hits.push((Rect::new(x, r.y, w, 1), Hit::Hint(action)));
            x += w;
        }
        f.render_widget(Paragraph::new(Line::from(spans)), r);
    }
}
