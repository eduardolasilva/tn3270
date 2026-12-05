//! Vista do terminal: desenho da grelha 3270, cursor, cruz, realce, hotspots e seleção retangular.

use egui::{Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use tn3270_core::config::Palette;
use tn3270_core::consts::highlight;
use tn3270_core::hotspot::{self, HotspotAction};
use tn3270_core::ScreenSnapshot;

/// Textos (já traduzidos) do menu de contexto do botão direito.
pub struct ContextLabels {
    pub copy: String,
    pub append: String,
    pub paste: String,
    pub select_all: String,
}

pub struct ViewOptions {
    pub labels: ContextLabels,
    pub connected: bool,
    pub palette: Palette,
    pub cross_hair: bool,
    pub hotspots: bool,
    pub highlight_fields: bool,
    /// 0 = ajustar à janela.
    pub font_size: f32,
}

pub enum ViewEvent {
    Click(usize, usize),
    Hotspot(HotspotAction),
    /// +1 = campo seguinte, -1 = anterior.
    Wheel(i32),
    /// Menu de contexto: copiar a seleção (ou o ecrã inteiro, se não houver seleção).
    Copy {
        append: bool,
    },
    /// Menu de contexto: colar; célula onde se clicou com o botão direito.
    Paste(Option<(usize, usize)>),
    SelectAll,
}

#[derive(Default)]
pub struct TerminalView {
    drag_start: Option<(usize, usize)>,
    selection: Option<(usize, usize, usize, usize)>,
    /// Célula do último clique com o botão direito (para "Colar aqui").
    context_cell: Option<(usize, usize)>,
    scroll_acc: f32,
    origin: Pos2,
    cell: Vec2,
    rows: usize,
    cols: usize,
}

const BACKGROUND: Color32 = Color32::from_rgb(0, 0, 0);

impl TerminalView {
    pub fn select_all(&mut self, rows: usize, cols: usize) {
        if rows > 0 && cols > 0 {
            self.selection = Some((0, 0, rows - 1, cols - 1));
        }
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub fn selected_text(&self, snap: &ScreenSnapshot) -> Option<String> {
        self.selection.map(|(r1, c1, r2, c2)| snap.rect_text(r1, c1, r2, c2))
    }

    fn cell_at(&self, p: Pos2) -> Option<(usize, usize)> {
        if self.cell.x <= 0.0 || self.cell.y <= 0.0 {
            return None;
        }
        let col = ((p.x - self.origin.x) / self.cell.x).floor();
        let row = ((p.y - self.origin.y) / self.cell.y).floor();
        (row >= 0.0 && col >= 0.0 && (row as usize) < self.rows && (col as usize) < self.cols).then_some((row as usize, col as usize))
    }

    fn cell_at_clamped(&self, p: Pos2) -> (usize, usize) {
        let col = ((p.x - self.origin.x) / self.cell.x).floor().max(0.0) as usize;
        let row = ((p.y - self.origin.y) / self.cell.y).floor().max(0.0) as usize;
        (row.min(self.rows.saturating_sub(1)), col.min(self.cols.saturating_sub(1)))
    }

    fn cell_rect(&self, row: usize, col: usize, w: usize, h: usize) -> Rect {
        Rect::from_min_size(
            Pos2::new(self.origin.x + col as f32 * self.cell.x, self.origin.y + row as f32 * self.cell.y),
            Vec2::new(w as f32 * self.cell.x, h as f32 * self.cell.y),
        )
    }

    pub fn show(&mut self, ui: &mut Ui, snap: Option<&ScreenSnapshot>, opts: &ViewOptions) -> Vec<ViewEvent> {
        let mut events = Vec::new();
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BACKGROUND);
        let Some(snap) = snap else { return events };
        if snap.rows == 0 || snap.cols == 0 {
            return events;
        }

        // Métricas: tamanho fixo ou ajustado à janela
        let probe = FontId::monospace(100.0);
        let (w100, h100) = ui.ctx().fonts_mut(|f| (f.glyph_width(&probe, 'W'), f.row_height(&probe)));
        let size = if opts.font_size > 0.0 {
            opts.font_size
        } else {
            let fit_w = (rect.width() - 8.0) / snap.cols as f32 / (w100 / 100.0);
            let fit_h = (rect.height() - 8.0) / snap.rows as f32 / (h100 / 100.0);
            (fit_w.min(fit_h) * 2.0).floor() / 2.0
        }
        .clamp(6.0, 72.0);
        let font = FontId::monospace(size);
        self.cell = Vec2::new(w100 * size / 100.0, h100 * size / 100.0);
        self.rows = snap.rows;
        self.cols = snap.cols;
        let grid = Vec2::new(self.cell.x * snap.cols as f32, self.cell.y * snap.rows as f32);
        self.origin = Pos2::new(
            (rect.min.x + ((rect.width() - grid.x) / 2.0).max(0.0)).round(),
            (rect.min.y + ((rect.height() - grid.y) / 2.0).max(0.0)).round(),
        );

        // ---- rato (a seleção só se faz com o botão esquerdo; o direito abre o menu de contexto)
        if response.drag_started_by(PointerButton::Primary) {
            self.drag_start = ui.input(|i| i.pointer.press_origin()).and_then(|p| self.cell_at(p));
            self.selection = None;
        }
        if response.dragged_by(PointerButton::Primary) {
            if let (Some((r0, c0)), Some(p)) = (self.drag_start, response.interact_pointer_pos()) {
                let (r1, c1) = self.cell_at_clamped(p);
                self.selection = Some((r0, c0, r1, c1));
            }
        }
        if response.clicked() {
            self.selection = None;
            if let Some((row, col)) = response.interact_pointer_pos().and_then(|p| self.cell_at(p)) {
                let hs = opts.hotspots.then(|| hotspot::find(&snap.row_text(row), col)).flatten();
                events.push(match hs {
                    Some(h) => ViewEvent::Hotspot(h.action),
                    None => ViewEvent::Click(row, col),
                });
            }
        }
        if response.secondary_clicked() {
            self.context_cell = response.interact_pointer_pos().and_then(|p| self.cell_at(p));
        }
        response.context_menu(|ui| {
            if ui.button(format!("📋  {}", opts.labels.copy)).clicked() {
                events.push(ViewEvent::Copy { append: false });
                ui.close();
            }
            if ui.button(format!("     {}", opts.labels.append)).clicked() {
                events.push(ViewEvent::Copy { append: true });
                ui.close();
            }
            if ui.add_enabled(opts.connected, egui::Button::new(format!("📥  {}", opts.labels.paste))).clicked() {
                events.push(ViewEvent::Paste(self.context_cell));
                ui.close();
            }
            ui.separator();
            if ui.button(format!("     {}", opts.labels.select_all)).clicked() {
                events.push(ViewEvent::SelectAll);
                ui.close();
            }
        });
        if response.hovered() {
            self.scroll_acc += ui.input(|i| i.smooth_scroll_delta.y);
            while self.scroll_acc <= -30.0 {
                self.scroll_acc += 30.0;
                events.push(ViewEvent::Wheel(1));
            }
            while self.scroll_acc >= 30.0 {
                self.scroll_acc -= 30.0;
                events.push(ViewEvent::Wheel(-1));
            }
        }
        let hover = (opts.hotspots && !response.dragged())
            .then(|| response.hover_pos().and_then(|p| self.cell_at(p)))
            .flatten()
            .and_then(|(r, c)| hotspot::find(&snap.row_text(r), c).map(|h| (r, h)));
        if response.drag_stopped() {
            self.drag_start = None;
        }
        if hover.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }

        // ---- fundos
        let (cr, cc) = (snap.cursor_row(), snap.cursor_col());
        if opts.cross_hair {
            let tint = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
            painter.rect_filled(self.cell_rect(cr, 0, snap.cols, 1), 0.0, tint);
            painter.rect_filled(self.cell_rect(0, cc, 1, snap.rows), 0.0, tint);
        }
        for r in 0..snap.rows {
            for c in 0..snap.cols {
                let cell = snap.cell(r, c);
                if opts.highlight_fields && cell.is_input {
                    painter.rect_filled(self.cell_rect(r, c, 1, 1), 0.0, Color32::from_rgba_unmultiplied(0, 140, 255, 50));
                }
                if cell.highlight == highlight::REVERSE && !cell.is_fa {
                    painter.rect_filled(self.cell_rect(r, c, 1, 1), 0.0, color_of(opts.palette, cell.color, cell.intensified));
                }
            }
        }
        if let Some((r, h)) = &hover {
            painter.rect_filled(self.cell_rect(*r, h.start, h.len, 1), 2.0, Color32::from_rgba_unmultiplied(255, 255, 0, 40));
        }

        // ---- texto (por segmentos com o mesmo estilo)
        for r in 0..snap.rows {
            let mut c = 0;
            while c < snap.cols {
                let first = snap.cell(r, c);
                let color = text_color(opts.palette, first);
                let underline = first.highlight == highlight::UNDERSCORE;
                let start = c;
                let mut run = String::with_capacity(snap.cols);
                while c < snap.cols {
                    let cell = snap.cell(r, c);
                    if text_color(opts.palette, cell) != color || (cell.highlight == highlight::UNDERSCORE) != underline {
                        break;
                    }
                    run.push(if cell.hidden || cell.is_fa { ' ' } else { cell.ch });
                    c += 1;
                }
                let pos = self.cell_rect(r, start, 1, 1).min;
                if !run.trim().is_empty() {
                    painter.text(pos, Align2::LEFT_TOP, &run, font.clone(), color);
                }
                if underline {
                    let y = pos.y + self.cell.y - 1.5;
                    painter.line_segment(
                        [Pos2::new(pos.x, y), Pos2::new(pos.x + (c - start) as f32 * self.cell.x, y)],
                        Stroke::new((self.cell.y / 16.0).max(1.0), color),
                    );
                }
            }
        }

        // ---- seleção e cursor
        if let Some((r1, c1, r2, c2)) = self.selection {
            let rect = self.cell_rect(r1.min(r2), c1.min(c2), c1.abs_diff(c2) + 1, r1.abs_diff(r2) + 1);
            painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(120, 170, 255, 80));
        }
        let cursor = self.cell_rect(cr, cc, 1, 1);
        let cursor_color = Color32::from_rgba_unmultiplied(240, 240, 240, 150);
        if snap.insert_mode {
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(cursor.min.x, cursor.max.y - cursor.height() * 0.28), cursor.max),
                0.0,
                cursor_color,
            );
        } else {
            painter.rect_filled(cursor, 0.0, cursor_color);
        }
        events
    }
}

pub fn color_of(palette: Palette, color: u8, intensified: bool) -> Color32 {
    let (r, g, b) = palette.rgb(color, intensified);
    Color32::from_rgb(r, g, b)
}

fn text_color(palette: Palette, cell: &tn3270_core::DisplayCell) -> Color32 {
    if cell.highlight == highlight::REVERSE && !cell.is_fa {
        BACKGROUND
    } else {
        color_of(palette, cell.color, cell.intensified)
    }
}
