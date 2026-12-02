//! Deteção da capacidade de cor do terminal e conversão RGB → cor suportada.

use ratatui::style::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum ColorMode {
    /// 24 bits (COLORTERM=truecolor)
    True,
    /// 256 cores (TERM=*-256color)
    #[value(name = "256")]
    Indexed256,
    /// 16 cores ANSI (consola Linux, terminais antigos)
    #[value(name = "16")]
    Ansi16,
    /// Sem cores (NO_COLOR)
    None,
}

impl ColorMode {
    /// Deteta pelas variáveis de ambiente, como fazem as ferramentas GNU.
    pub fn detect() -> ColorMode {
        if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
            return ColorMode::None;
        }
        let colorterm = std::env::var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        if colorterm.contains("truecolor") || colorterm.contains("24bit") {
            return ColorMode::True;
        }
        if cfg!(windows) {
            // Windows Terminal e a consola do Windows 10+ suportam 24 bits
            return ColorMode::True;
        }
        let term = std::env::var("TERM").unwrap_or_default();
        if term.contains("direct") {
            ColorMode::True
        } else if term.contains("256") || term.starts_with("xterm") || term.starts_with("tmux") || term.starts_with("screen") {
            ColorMode::Indexed256
        } else if term == "dumb" {
            ColorMode::None
        } else {
            ColorMode::Ansi16
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ColorMode::True => "24-bit",
            ColorMode::Indexed256 => "256",
            ColorMode::Ansi16 => "16",
            ColorMode::None => "mono",
        }
    }

    /// Converte uma cor RGB para o que o terminal suporta.
    pub fn rgb(self, r: u8, g: u8, b: u8) -> Color {
        match self {
            ColorMode::True => Color::Rgb(r, g, b),
            ColorMode::Indexed256 => Color::Indexed(nearest_256(r, g, b)),
            ColorMode::Ansi16 => nearest_16(r, g, b),
            ColorMode::None => Color::Reset,
        }
    }

    /// Cores da interface (menus, diálogos), com alternativas para 16 cores.
    pub fn ui(self, role: Ui) -> Color {
        if self == ColorMode::None {
            return Color::Reset;
        }
        let (rgb, fallback) = match role {
            Ui::Bar => ((0x1f, 0x2a, 0x44), Color::Blue),
            Ui::BarText => ((0xe6, 0xea, 0xf2), Color::White),
            Ui::Accent => ((0xff, 0xc8, 0x3d), Color::Yellow),
            Ui::Selected => ((0x3d, 0x7e, 0xd6), Color::Cyan),
            Ui::SelectedText => ((0xff, 0xff, 0xff), Color::Black),
            Ui::Dialog => ((0x16, 0x1d, 0x2e), Color::Black),
            Ui::DialogText => ((0xd8, 0xde, 0xe9), Color::White),
            Ui::Border => ((0x5e, 0x81, 0xac), Color::Cyan),
            Ui::Dim => ((0x7a, 0x84, 0x99), Color::DarkGray),
            Ui::Oia => ((0x20, 0x20, 0x20), Color::Black),
            Ui::OiaText => ((0xb0, 0xb0, 0xb0), Color::Gray),
            Ui::Error => ((0xff, 0x6b, 0x6b), Color::LightRed),
            Ui::Warning => ((0xff, 0xd8, 0x6b), Color::LightYellow),
            Ui::Ok => ((0x7c, 0xd9, 0x92), Color::LightGreen),
            Ui::Input => ((0x0d, 0x12, 0x1e), Color::Black),
            Ui::Dino => ((0x7c, 0xd9, 0x92), Color::LightGreen),
        };
        match self {
            ColorMode::Ansi16 => fallback,
            m => m.rgb(rgb.0, rgb.1, rgb.2),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Ui {
    Bar,
    BarText,
    Accent,
    Selected,
    SelectedText,
    Dialog,
    DialogText,
    Border,
    Dim,
    Oia,
    OiaText,
    Error,
    Warning,
    Ok,
    Input,
    Dino,
}

fn dist(a: (u8, u8, u8), b: (u8, u8, u8)) -> u32 {
    let d = |x: u8, y: u8| (x as i32 - y as i32).pow(2) as u32;
    // Pesos aproximados da perceção humana
    2 * d(a.0, b.0) + 4 * d(a.1, b.1) + 3 * d(a.2, b.2)
}

fn nearest_256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let idx = |v: u8| LEVELS.iter().enumerate().min_by_key(|(_, &l)| (l as i32 - v as i32).abs()).map(|(i, _)| i).unwrap_or(0);
    let (ri, gi, bi) = (idx(r), idx(g), idx(b));
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let cube_index = 16 + 36 * ri + 6 * gi + bi;
    let avg = ((r as u32 + g as u32 + b as u32) / 3) as u8;
    let gi2 = (avg.saturating_sub(8) as u32 / 10).min(23) as u8;
    let gray = 8 + 10 * gi2;
    if dist((gray, gray, gray), (r, g, b)) < dist(cube, (r, g, b)) {
        232 + gi2
    } else {
        cube_index as u8
    }
}

fn nearest_16(r: u8, g: u8, b: u8) -> Color {
    const TABLE: [((u8, u8, u8), Color); 16] = [
        ((0, 0, 0), Color::Black),
        ((205, 0, 0), Color::Red),
        ((0, 205, 0), Color::Green),
        ((205, 205, 0), Color::Yellow),
        ((0, 0, 238), Color::Blue),
        ((205, 0, 205), Color::Magenta),
        ((0, 205, 205), Color::Cyan),
        ((229, 229, 229), Color::Gray),
        ((127, 127, 127), Color::DarkGray),
        ((255, 0, 0), Color::LightRed),
        ((0, 255, 0), Color::LightGreen),
        ((255, 255, 0), Color::LightYellow),
        ((92, 92, 255), Color::LightBlue),
        ((255, 0, 255), Color::LightMagenta),
        ((0, 255, 255), Color::LightCyan),
        ((255, 255, 255), Color::White),
    ];
    TABLE.iter().min_by_key(|(c, _)| dist(*c, (r, g, b))).map(|(_, c)| *c).unwrap_or(Color::White)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_3270_colors() {
        assert_eq!(nearest_256(0, 0, 0), 16);
        assert_eq!(nearest_256(255, 255, 255), 231);
        assert_eq!(nearest_16(0x40, 0xff, 0x40), Color::LightGreen);
        assert_eq!(nearest_16(0x00, 0xff, 0xff), Color::LightCyan);
        assert_eq!(ColorMode::None.rgb(1, 2, 3), Color::Reset);
    }
}
