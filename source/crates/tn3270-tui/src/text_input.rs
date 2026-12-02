//! Campo de texto de uma linha (estilo readline: Ctrl+A/E, Ctrl+U/K, Ctrl+W, Home/End, ←→).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Clone, Debug, Default)]
pub struct TextInput {
    chars: Vec<char>,
    cursor: usize,
}

impl TextInput {
    pub fn new(text: &str) -> TextInput {
        let chars: Vec<char> = text.chars().collect();
        TextInput { cursor: chars.len(), chars }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn set(&mut self, text: &str) {
        *self = TextInput::new(text);
    }

    pub fn insert_str(&mut self, s: &str) {
        for ch in s.chars().filter(|c| !c.is_control()) {
            self.chars.insert(self.cursor, ch);
            self.cursor += 1;
        }
    }

    /// Devolve true se a tecla foi consumida (alterou ou moveu).
    pub fn handle_key(&mut self, k: &KeyEvent) -> bool {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        match k.code {
            KeyCode::Char(c) if ctrl && !alt => match c.to_ascii_lowercase() {
                'a' => self.cursor = 0,
                'e' => self.cursor = self.chars.len(),
                'u' => {
                    self.chars.drain(..self.cursor);
                    self.cursor = 0;
                }
                'k' => self.chars.truncate(self.cursor),
                'w' => {
                    let mut start = self.cursor;
                    while start > 0 && self.chars[start - 1] == ' ' {
                        start -= 1;
                    }
                    while start > 0 && self.chars[start - 1] != ' ' {
                        start -= 1;
                    }
                    self.chars.drain(start..self.cursor);
                    self.cursor = start;
                }
                'b' => self.cursor = self.cursor.saturating_sub(1),
                'f' => self.cursor = (self.cursor + 1).min(self.chars.len()),
                _ => return false,
            },
            KeyCode::Char(c) => {
                self.chars.insert(self.cursor, c);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.chars.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.chars.len() => {
                self.chars.remove(self.cursor);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.chars.len()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.chars.len(),
            KeyCode::Backspace | KeyCode::Delete => {}
            _ => return false,
        }
        true
    }

    /// Texto visível numa largura `width` e posição do cursor dentro dele.
    pub fn view(&self, width: usize) -> (String, usize) {
        if width == 0 {
            return (String::new(), 0);
        }
        let start = self.cursor.saturating_sub(width - 1);
        let visible: String = self.chars.iter().skip(start).take(width).collect();
        (visible, self.cursor - start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, m: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, m)
    }

    #[test]
    fn readline_editing() {
        let mut t = TextInput::new("grep ERROR");
        t.handle_key(&key(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(t.text(), "grep ");
        t.handle_key(&key(KeyCode::Char('a'), KeyModifiers::CONTROL));
        t.handle_key(&key(KeyCode::Char('|'), KeyModifiers::NONE));
        assert_eq!(t.text(), "|grep ");
        t.handle_key(&key(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert_eq!(t.text(), "|");
        let (v, c) = TextInput::new("abcdefgh").view(4);
        assert_eq!((v.as_str(), c), ("fgh", 3));
    }
}
