//! Ações da aplicação, barra de menus, barra de atalhos e entradas da paleta de comandos.

use crate::app::App;
use std::path::PathBuf;
use tn3270_core::config::{ConnectionProfile, Palette};
use tn3270_core::consts::aid;
use tn3270_core::i18n::{tr, trf, Language};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpTab {
    Keys,
    Menus,
    Cli,
    About,
}

impl HelpTab {
    pub const ALL: [HelpTab; 4] = [HelpTab::Keys, HelpTab::Menus, HelpTab::Cli, HelpTab::About];

    pub fn key(self) -> &'static str {
        match self {
            HelpTab::Keys => "TuiHelpTabKeys",
            HelpTab::Menus => "TuiHelpTabMenus",
            HelpTab::Cli => "TuiHelpTabCli",
            HelpTab::About => "TuiHelpTabAbout",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    // Ficheiro
    NewConnection,
    SavedConnections,
    SaveScreen,
    CopyScreen,
    PipeScreen,
    OpenShell,
    Quit,
    // Sessão
    Reconnect,
    Disconnect,
    TrafficLog,
    ToggleStrict,
    // Teclas
    Aid(u8),
    Attn,
    Reset,
    EraseEof,
    EraseInput,
    FieldExit,
    NewLine,
    ToggleInsert,
    PfKeypad,
    // Ver
    ToggleHighlight,
    ToggleHints,
    SetPalette(Palette),
    ChooseLanguage,
    // Ferramentas
    FtSend,
    FtReceive,
    StartTransfer(Box<tn3270_core::ft::TransferRequest>),
    MacroRecord,
    MacroPlay,
    CommandPalette,
    ConfigPaths,
    // Ajuda
    Help(HelpTab),
    // Ações com argumentos (diálogos e paleta)
    QuitNow,
    OpenMenu(usize),
    Connect(Box<ConnectionProfile>),
    ConnectTo(String),
    ConnectProfile(String),
    EditProfile(String),
    DeleteProfile(String),
    SaveScreenTo(String),
    SaveMacro(String),
    RunMacroFile(PathBuf),
    Pipe(String),
    Shell(String),
    SetLanguage(Language),
    OpenUrl(String),
}

pub struct MenuItem {
    pub label: String,
    pub shortcut: &'static str,
    pub action: Action,
    /// Some(true/false) = opção de marcar.
    pub check: Option<bool>,
    pub enabled: bool,
}

pub struct Menu {
    /// Título com '&' antes da letra de atalho (Alt+letra).
    pub title: &'static str,
    /// None = separador.
    pub items: Vec<Option<MenuItem>>,
}

impl Menu {
    pub fn plain_title(&self) -> String {
        self.title.replace('&', "")
    }

    /// Letra de atalho (minúscula) e o seu índice no título sem '&'.
    pub fn hotkey(&self) -> Option<(char, usize)> {
        let i = self.title.find('&')?;
        let ch = self.title[i + 1..].chars().next()?;
        Some((ch.to_lowercase().next().unwrap_or(ch), self.title[..i].chars().count()))
    }

    pub fn first_enabled(&self) -> usize {
        self.items.iter().position(|i| i.as_ref().is_some_and(|i| i.enabled)).unwrap_or(0)
    }

    /// Próximo item ativo na direção `dir` (±1), com volta.
    pub fn step(&self, from: usize, dir: isize) -> usize {
        let n = self.items.len() as isize;
        let mut i = from as isize;
        for _ in 0..n {
            i = (i + dir).rem_euclid(n);
            if self.items[i as usize].as_ref().is_some_and(|it| it.enabled) {
                return i as usize;
            }
        }
        from
    }
}

fn item(lang: Language, key: &'static str, shortcut: &'static str, action: Action) -> Option<MenuItem> {
    Some(MenuItem { label: tr(lang, key).to_string(), shortcut, action, check: None, enabled: true })
}

fn raw(label: &str, shortcut: &'static str, action: Action) -> Option<MenuItem> {
    Some(MenuItem { label: label.to_string(), shortcut, action, check: None, enabled: true })
}

fn with(mut it: Option<MenuItem>, check: Option<bool>, enabled: bool) -> Option<MenuItem> {
    if let Some(i) = it.as_mut() {
        i.check = check;
        i.enabled = enabled;
    }
    it
}

impl App {
    pub fn menus(&self) -> Vec<Menu> {
        let l = self.lang;
        let connected = self.is_connected();
        let has_profile = self.profile.is_some();
        let recording = self.recorder.is_recording();
        vec![
            Menu {
                title: tr(l, "TuiMenuFile"),
                items: vec![
                    item(l, "MenuNewConnection", "Ctrl+N", Action::NewConnection),
                    item(l, "TuiSavedConnections", "", Action::SavedConnections),
                    None,
                    with(item(l, "MenuSaveScreen", "Ctrl+S", Action::SaveScreen), None, has_profile),
                    with(item(l, "TuiCopyScreen", "Ctrl+O", Action::CopyScreen), None, has_profile),
                    with(item(l, "TuiPipeScreen", "Ctrl+\\", Action::PipeScreen), None, has_profile),
                    None,
                    item(l, "TuiOpenShell", "Ctrl+Z", Action::OpenShell),
                    item(l, "MenuExit", "Ctrl+Q", Action::Quit),
                ],
            },
            Menu {
                title: tr(l, "TuiMenuSession"),
                items: vec![
                    with(item(l, "TuiReconnect", "", Action::Reconnect), None, has_profile),
                    with(item(l, "MenuDisconnect", "", Action::Disconnect), None, connected),
                    None,
                    with(item(l, "MenuTrafficLog", "Ctrl+W", Action::TrafficLog), Some(self.trace.is_some()), true),
                    with(item(l, "MenuStrictLock", "", Action::ToggleStrict), Some(self.strict), true),
                ],
            },
            Menu {
                title: tr(l, "TuiMenuKeys"),
                items: vec![
                    with(raw("Enter", "Enter", Action::Aid(aid::ENTER)), None, connected),
                    with(raw("Clear", "Ctrl+L", Action::Aid(aid::CLEAR)), None, connected),
                    with(raw("Reset", "Esc", Action::Reset), None, connected),
                    with(raw("Attn", "Ctrl+T", Action::Attn), None, connected),
                    with(raw("SysReq", "Ctrl+Y", Action::Aid(aid::SYSREQ)), None, connected),
                    None,
                    with(raw("PA1", "Alt+1", Action::Aid(aid::PA1)), None, connected),
                    with(raw("PA2", "Alt+2", Action::Aid(aid::PA2)), None, connected),
                    with(raw("PA3", "Alt+3", Action::Aid(aid::PA3)), None, connected),
                    with(item(l, "TuiPfKeypad", "", Action::PfKeypad), None, connected),
                    None,
                    with(raw("Erase EOF", "Ctrl+E", Action::EraseEof), None, connected),
                    with(raw("Erase Input", "Ctrl+U", Action::EraseInput), None, connected),
                    with(raw("Field Exit", "Ctrl+K", Action::FieldExit), None, connected),
                    with(item(l, "TuiNewLine", "Ctrl+J", Action::NewLine), None, connected),
                    with(item(l, "TuiInsertMode", "Insert", Action::ToggleInsert), Some(self.insert_mode()), connected),
                ],
            },
            Menu {
                title: tr(l, "TuiMenuView"),
                items: vec![
                    with(item(l, "MenuHighlight", "Ctrl+F", Action::ToggleHighlight), Some(self.highlight_fields), true),
                    with(item(l, "TuiShowHints", "", Action::ToggleHints), Some(self.show_hints), true),
                    None,
                    with(
                        item(l, "PaletteColor", "", Action::SetPalette(Palette::Color3279)),
                        Some(self.palette == Palette::Color3279),
                        true,
                    ),
                    with(
                        item(l, "PaletteGreen", "", Action::SetPalette(Palette::MonoGreen)),
                        Some(self.palette == Palette::MonoGreen),
                        true,
                    ),
                    with(
                        item(l, "PaletteAmber", "", Action::SetPalette(Palette::MonoAmber)),
                        Some(self.palette == Palette::MonoAmber),
                        true,
                    ),
                    with(
                        item(l, "PaletteWhite", "", Action::SetPalette(Palette::MonoWhite)),
                        Some(self.palette == Palette::MonoWhite),
                        true,
                    ),
                    None,
                    item(l, "TuiLanguageMenu", "", Action::ChooseLanguage),
                ],
            },
            Menu {
                title: tr(l, "TuiMenuTools"),
                items: vec![
                    item(l, "TuiCommandPalette", "Ctrl+P", Action::CommandPalette),
                    None,
                    with(item(l, "FtSend", "", Action::FtSend), None, connected),
                    with(item(l, "FtReceive", "", Action::FtReceive), None, connected),
                    None,
                    if recording {
                        item(l, "MenuMacroStop", "", Action::MacroRecord)
                    } else {
                        with(item(l, "MenuMacroStart", "", Action::MacroRecord), None, connected)
                    },
                    with(item(l, "MenuMacroPlay", "", Action::MacroPlay), None, connected),
                    None,
                    item(l, "TuiConfigPathsMenu", "", Action::ConfigPaths),
                ],
            },
            Menu {
                title: tr(l, "TuiMenuHelp"),
                items: vec![
                    raw(tr(l, "TuiHelpTabKeys"), "Ctrl+G", Action::Help(HelpTab::Keys)),
                    raw(tr(l, "TuiHelpTabMenus"), "", Action::Help(HelpTab::Menus)),
                    raw(tr(l, "TuiHelpTabCli"), "", Action::Help(HelpTab::Cli)),
                    None,
                    raw(tr(l, "TuiHelpTabAbout"), "", Action::Help(HelpTab::About)),
                ],
            },
        ]
    }

    /// Barra de atalhos inferior (estilo nano): tecla, rótulo, ação.
    pub fn hints(&self) -> Vec<(&'static str, &'static str, Action)> {
        let l = self.lang;
        let mut v = vec![("^A", tr(l, "HintMenu"), Action::OpenMenu(0)), ("^P", tr(l, "HintCommands"), Action::CommandPalette)];
        if self.is_connected() {
            v.push(("^L", tr(l, "HintClear"), Action::Aid(aid::CLEAR)));
            v.push(("Esc", tr(l, "HintReset"), Action::Reset));
        } else {
            v.push(("^N", tr(l, "HintConnect"), Action::NewConnection));
        }
        v.push(("^Z", tr(l, "HintShell"), Action::OpenShell));
        v.push(("^G", tr(l, "HintHelp"), Action::Help(HelpTab::Keys)));
        v.push(("^Q", tr(l, "HintQuit"), Action::Quit));
        v
    }

    /// Entradas da paleta para o texto `query` (já filtradas e ordenadas).
    pub fn palette_entries(&self, query: &str) -> Vec<(String, String, Action)> {
        let l = self.lang;
        let q = query.trim();
        let mut out = Vec::new();
        // Prefixos especiais: |cmd, !cmd, host:porta
        if let Some(cmd) = q.strip_prefix('|').map(str::trim).filter(|c| !c.is_empty()) {
            out.push((trf(l, "TuiPipeItem", &[&cmd]), String::new(), Action::Pipe(cmd.to_string())));
            return out;
        }
        if let Some(cmd) = q.strip_prefix('!').map(str::trim).filter(|c| !c.is_empty()) {
            out.push((trf(l, "TuiShellItem", &[&cmd]), String::new(), Action::Shell(cmd.to_string())));
            return out;
        }
        if looks_like_host(q) {
            out.push((trf(l, "TuiConnectItem", &[&q]), String::new(), Action::ConnectTo(q.to_string())));
        }

        let mut all: Vec<(String, String, Action)> = Vec::new();
        for m in self.menus() {
            let title = m.plain_title();
            for it in m.items.into_iter().flatten().filter(|i| i.enabled) {
                let label = format!("{title} › {}", it.label.trim_end_matches('…'));
                all.push((label, it.shortcut.to_string(), it.action));
            }
        }
        if self.is_connected() {
            for n in 1..=24u8 {
                let key = if n <= 12 { format!("F{n}") } else { format!("Shift+F{}", n - 12) };
                all.push((format!("PF{n}"), key, Action::Aid(aid::pf(n).unwrap_or(aid::ENTER))));
            }
        }
        for p in &self.settings.profiles {
            all.push((trf(l, "TuiProfileItem", &[&p.name]), format!("{}:{}", p.host, p.port), Action::ConnectProfile(p.name.clone())));
        }
        if self.is_connected() {
            for path in crate::app::list_macros() {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                all.push((format!("{} › {name}", tr(l, "MenuMacroPlay").trim_end_matches('…')), String::new(), Action::RunMacroFile(path)));
            }
        }
        if q.is_empty() {
            out.extend(all);
            return out;
        }
        let mut scored: Vec<(i32, (String, String, Action))> =
            all.into_iter().filter_map(|e| fuzzy_score(&format!("{} {}", e.0, e.1), q).map(|s| (s, e))).collect();
        scored.sort_by_key(|e| std::cmp::Reverse(e.0));
        out.extend(scored.into_iter().map(|(_, e)| e));
        out
    }
}

fn looks_like_host(q: &str) -> bool {
    if q.is_empty() || q.contains(' ') {
        return false;
    }
    match q.rsplit_once(':') {
        Some((h, p)) => !h.is_empty() && p.parse::<u16>().is_ok(),
        None => q.contains('.') && q.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
    }
}

fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Pontuação de correspondência difusa: substring vale mais do que subsequência; None = não corresponde.
pub fn fuzzy_score(text: &str, query: &str) -> Option<i32> {
    let t = fold(text);
    let q = fold(query);
    if let Some(pos) = t.find(&q) {
        let word_start = pos == 0 || !t[..pos].chars().last().is_some_and(char::is_alphanumeric);
        return Some(1000 - pos as i32 + if word_start { 500 } else { 0 });
    }
    let mut it = t.chars();
    let mut score = 0;
    for qc in q.chars().filter(|c| !c.is_whitespace()) {
        let mut gap = 0;
        loop {
            match it.next() {
                Some(c) if c == qc => break,
                Some(_) => gap += 1,
                None => return None,
            }
        }
        score -= gap;
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_and_hosts() {
        assert!(fuzzy_score("Ficheiro › Sair", "sair").is_some());
        assert!(fuzzy_score("Sessão › Voltar a ligar", "sessao").is_some());
        assert!(fuzzy_score("Teclas › Clear", "clr").is_some());
        assert!(fuzzy_score("Teclas › Clear", "xyz").is_none());
        assert!(fuzzy_score("PF3", "pf3").unwrap() > fuzzy_score("PF13", "pf3").unwrap_or(i32::MIN));
        assert!(looks_like_host("mvs.example.com"));
        assert!(looks_like_host("localhost:3270"));
        assert!(!looks_like_host("sair"));
        assert!(!looks_like_host("pf3"));
    }
}
