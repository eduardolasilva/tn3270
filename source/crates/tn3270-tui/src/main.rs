//! `tn3270` – emulador TN3270/TN3270E em modo texto (ratatui + crossterm).

mod actions;
mod app;
mod batch;
mod colors;
mod dialogs;
mod ft_form;
mod term;
mod text_input;
mod ui;

use app::App;
use clap::{CommandFactory, FromArgMatches, Parser, ValueEnum};
use colors::ColorMode;
use ratatui::crossterm::event::{self, Event};
use ratatui::crossterm::terminal;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use term::TermFeatures;
use tn3270_core::config::{self, AppSettings, ConnectionProfile, Palette};
use tn3270_core::ft::{Direction, HostType, TransferRequest};
use tn3270_core::i18n::{trf, Language};
use tn3270_core::macros::MacroScript;
use tn3270_core::trace_log::TrafficLogger;
use tn3270_core::{CodePage, ScreenModel};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum HostSystemArg {
    Tso,
    Vm,
    Cics,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum PaletteArg {
    Color,
    Green,
    Amber,
    White,
}

const AFTER_HELP: &str = "\
Without HOST the connection dialog (or the list of saved connections) opens.

Inside the emulator:
  Ctrl+A / Alt+letter  menus          Ctrl+P  command palette (|cmd, !cmd, host:port)
  Ctrl+N  new connection              Ctrl+Z  shell (type 'exit' to return)
  Ctrl+G  help                        Ctrl+Q / Ctrl+C  quit

File transfer (IND$FILE, the cursor must be on a TSO/CMS command line – use --macro to get there):
  tn3270 -P Hercules --put prog.cbl \"'IBMUSER.COBOL(PROG)'\"
  tn3270 -P Hercules --get \"'IBMUSER.JCL(TESTE)'\" teste.jcl --replace
  tn3270 -P Hercules --put dados.bin \"'IBMUSER.BIN'\" --binary --ft-options \"RECFM(U)\"

Batch mode (--batch) exit codes:
  0 ok · 1 connection failed · 2 usage error · 3 timeout · 4 macro failed · 5 file transfer failed

Environment: NO_COLOR, COLORTERM, TERM, SHELL. Settings are shared with tn3270-gui.";

/// TN3270 / TN3270E terminal emulator for the console.
///
/// Examples:
///   tn3270
///   tn3270 mvs.example.com
///   tn3270 10.0.0.5:992 --tls --model 4 --lu TSO00001
///   tn3270 --profile Hercules
///   tn3270 --profile Hercules --batch --macro logon.json --wait-text READY | grep -i error
#[derive(Parser, Debug)]
#[command(name = "tn3270", version, verbatim_doc_comment, after_help = AFTER_HELP)]
struct Cli {
    /// Host, optionally with port (host:port)
    host: Option<String>,
    /// TCP port (default 23, or 992 with --tls)
    #[arg(short, long)]
    port: Option<u16>,
    /// Use TLS
    #[arg(long)]
    tls: bool,
    /// Accept untrusted/self-signed certificates (testing only)
    #[arg(long)]
    insecure: bool,
    /// Terminal model: 2 (24x80), 3 (32x80), 4 (43x80), 5 (27x132)
    #[arg(short, long, value_parser = clap::value_parser!(u8).range(2..=5))]
    model: Option<u8>,
    /// LU name to request
    #[arg(long)]
    lu: Option<String>,
    /// EBCDIC code page: 37, 1140, 284, 1145, 297, 1147, 500, 1148, 1047
    #[arg(short, long)]
    codepage: Option<u16>,
    /// Monochrome terminal type (IBM-3278) instead of color (IBM-3279)
    #[arg(long)]
    mono: bool,
    /// Do not negotiate TN3270E
    #[arg(long)]
    no_tn3270e: bool,
    /// Use a saved connection profile (shared with the graphical version)
    #[arg(short = 'P', long, value_name = "NAME")]
    profile: Option<String>,
    /// Save the resulting connection as a named profile
    #[arg(long, value_name = "NAME")]
    save_profile: Option<String>,
    /// List saved profiles and exit
    #[arg(long)]
    list_profiles: bool,
    /// Write a traffic trace to FILE (passwords are masked)
    #[arg(long, value_name = "FILE")]
    trace: Option<PathBuf>,
    /// Run a JSON macro after connecting
    #[arg(long = "macro", value_name = "FILE")]
    run_macro: Option<PathBuf>,
    /// Lock the keyboard on operator errors until Reset (strict 3270)
    #[arg(long)]
    strict: bool,
    /// Color palette of the 3270 screen
    #[arg(long, value_enum)]
    palette: Option<PaletteArg>,
    /// Terminal colors (default: detected from COLORTERM/TERM/NO_COLOR)
    #[arg(long, value_enum, value_name = "MODE")]
    colors: Option<ColorMode>,
    /// Only plain ASCII symbols (automatic on the Linux console)
    #[arg(long)]
    ascii: bool,
    /// Do not capture the mouse (keeps the terminal's own text selection)
    #[arg(long)]
    no_mouse: bool,
    /// UI language: pt-PT, pt-BR, en, es, fr
    #[arg(long)]
    lang: Option<String>,
    /// No screen: connect, run --macro, wait for --wait-text, print the screen to stdout and exit
    #[arg(long, help_heading = "Scripting")]
    batch: bool,
    /// (--batch) wait until this text appears on the screen (case-insensitive)
    #[arg(long, value_name = "TEXT", help_heading = "Scripting")]
    wait_text: Option<String>,
    /// (--batch) give up after SECONDS
    #[arg(long, value_name = "SECONDS", default_value_t = 30, help_heading = "Scripting")]
    timeout: u64,
    /// Send a local file to the host with IND$FILE PUT (implies --batch)
    #[arg(long, num_args = 2, value_names = ["LOCAL", "HOSTFILE"], help_heading = "File transfer (IND$FILE)", conflicts_with = "get")]
    put: Option<Vec<String>>,
    /// Receive a host file with IND$FILE GET (implies --batch)
    #[arg(long, num_args = 2, value_names = ["HOSTFILE", "LOCAL"], help_heading = "File transfer (IND$FILE)")]
    get: Option<Vec<String>>,
    /// Binary transfer (default: text, ASCII with CR/LF and code page conversion)
    #[arg(long, help_heading = "File transfer (IND$FILE)")]
    binary: bool,
    /// Host system
    #[arg(long, value_enum, default_value = "tso", value_name = "SYSTEM", help_heading = "File transfer (IND$FILE)")]
    host_system: HostSystemArg,
    /// Append (to the host file with --put, to the local file with --get)
    #[arg(long, help_heading = "File transfer (IND$FILE)")]
    append: bool,
    /// --get: replace the local file if it exists
    #[arg(long, help_heading = "File transfer (IND$FILE)")]
    replace: bool,
    /// Extra IND$FILE options, e.g. "RECFM(F) LRECL(80) SPACE(5,5) TRACKS"
    #[arg(long, value_name = "OPTIONS", help_heading = "File transfer (IND$FILE)")]
    ft_options: Option<String>,
    /// Print a shell completion script (bash, zsh, fish, elvish, powershell)
    #[arg(long, value_name = "SHELL", help_heading = "Scripting")]
    completions: Option<clap_complete::Shell>,
    /// Print the manual page (roff) – e.g. tn3270 --man | man -l -
    #[arg(long, help_heading = "Scripting")]
    man: bool,
}

fn command(lang: Language) -> clap::Command {
    let banner = format!(
        "{}\n\n  TN3270 v{} · {}\n  {}\n  {}",
        tn3270_core::art::DINO,
        env!("CARGO_PKG_VERSION"),
        trf(lang, "CreatedBy", &[&tn3270_core::art::AUTHOR]),
        tn3270_core::art::REPO_URL,
        tn3270_core::art::SOURCEFORGE_URL
    );
    Cli::command().before_help(banner).author(tn3270_core::art::AUTHOR)
}

// ---------------------------------------------------------------------- perfil a partir da linha de comandos

/// None = nada indicado (abre o diálogo de ligação).
fn resolve_profile(cli: &Cli, settings: &AppSettings) -> Result<Option<ConnectionProfile>, String> {
    let mut profile = match (&cli.host, &cli.profile) {
        (_, Some(name)) => settings.profile(name).cloned().ok_or_else(|| format!("profile '{name}' not found (use --list-profiles)"))?,
        (Some(h), None) => {
            let mut p = app::profile_from_target(h);
            if cli.tls && !h.contains(':') {
                p.port = 992;
            }
            p
        }
        (None, None) => return Ok(None),
    };
    if let Some(p) = cli.port {
        profile.port = p;
    }
    if cli.tls {
        profile.use_tls = true;
    }
    if cli.insecure {
        profile.allow_untrusted = true;
    }
    if let Some(m) = cli.model {
        profile.model = ScreenModel::from_number(m).unwrap_or_default();
    }
    if let Some(lu) = &cli.lu {
        profile.lu_name = Some(lu.clone());
    }
    if let Some(cp) = cli.codepage {
        profile.code_page = CodePage::from_number(cp).ok_or_else(|| format!("unsupported code page {cp}"))?;
    }
    if cli.mono {
        profile.extended_color = false;
    }
    if cli.no_tn3270e {
        profile.enable_tn3270e = false;
    }
    if let Some(name) = &cli.save_profile {
        profile.name = name.clone();
    }
    Ok(Some(profile))
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("tn3270: {msg}");
    std::process::exit(2);
}

fn main() {
    let mut settings = config::load();
    let env_lang = std::env::args().skip_while(|a| a != "--lang").nth(1).and_then(|c| Language::from_code(&c)).unwrap_or(settings.language);
    let matches = command(env_lang).get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());

    if let Some(shell) = cli.completions {
        clap_complete::generate(shell, &mut command(env_lang), "tn3270", &mut io::stdout());
        return;
    }
    if cli.man {
        if let Err(e) = clap_mangen::Man::new(command(Language::En)).render(&mut io::stdout()) {
            if e.kind() != io::ErrorKind::BrokenPipe {
                fail(e);
            }
        }
        return;
    }
    if cli.list_profiles {
        if settings.profiles.is_empty() {
            eprintln!("(no profiles in {})", config::settings_path().display());
        }
        for p in &settings.profiles {
            println!(
                "{:<20} {}:{}{}  model {}  CP{:03}{}",
                p.name,
                p.host,
                p.port,
                if p.use_tls { " TLS" } else { "" },
                p.model.number(),
                p.code_page.number(),
                p.lu_name.as_deref().map(|l| format!("  LU {l}")).unwrap_or_default()
            );
        }
        return;
    }

    let profile = resolve_profile(&cli, &settings).unwrap_or_else(|e| fail(e));
    if let (Some(p), Some(_)) = (&profile, &cli.save_profile) {
        settings.upsert_profile(p.clone());
        let _ = config::save(&settings);
    }
    let lang = cli.lang.as_deref().and_then(Language::from_code).unwrap_or(settings.language);
    let palette = match cli.palette {
        Some(PaletteArg::Color) => Palette::Color3279,
        Some(PaletteArg::Green) => Palette::MonoGreen,
        Some(PaletteArg::Amber) => Palette::MonoAmber,
        Some(PaletteArg::White) => Palette::MonoWhite,
        None => settings.palette,
    };
    let pending_macro = cli.run_macro.as_ref().map(|path| {
        std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|j| MacroScript::from_json(&j))
            .unwrap_or_else(|e| fail(format!("{}: {e}", path.display())))
    });
    let trace =
        cli.trace.as_ref().map(|path| Arc::new(TrafficLogger::create(path).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())))));
    let strict = cli.strict || settings.strict_keyboard_lock;

    let transfer = match (&cli.put, &cli.get) {
        (Some(v), _) | (_, Some(v)) => {
            let send = cli.put.is_some();
            let (local, host) = if send { (&v[0], &v[1]) } else { (&v[1], &v[0]) };
            Some(TransferRequest {
                direction: if send { Direction::Send } else { Direction::Receive },
                local_file: ft_form::resolve_local(local),
                host_file: host.clone(),
                host_type: match cli.host_system {
                    HostSystemArg::Tso => HostType::Tso,
                    HostSystemArg::Vm => HostType::Vm,
                    HostSystemArg::Cics => HostType::Cics,
                },
                ascii: !cli.binary,
                append: cli.append,
                overwrite: cli.replace,
                extra: cli.ft_options.clone().unwrap_or_default(),
                ..TransferRequest::default()
            })
        }
        _ => None,
    };

    if cli.batch || transfer.is_some() {
        let profile = profile
            .or_else(|| settings.last_profile.as_deref().and_then(|n| settings.profile(n)).cloned())
            .unwrap_or_else(|| fail("--batch needs a HOST or --profile"));
        let code = batch::run(batch::Job {
            profile,
            strict,
            script: pending_macro,
            wait_text: cli.wait_text.clone(),
            timeout: Duration::from_secs(cli.timeout),
            trace,
            transfer,
            dft_buffer_size: settings.dft_buffer_size,
        });
        std::process::exit(code);
    }

    let term_name = std::env::var("TERM").unwrap_or_default();
    let colors = cli.colors.unwrap_or_else(ColorMode::detect);
    let ascii = cli.ascii || term_name == "linux";
    let remember = cli.profile.is_some() || cli.save_profile.is_some();
    let mut app = App::new(settings, lang, palette, colors, ascii, strict);
    app.trace = trace;
    app.pending_macro = pending_macro;
    match profile {
        Some(p) => app.connect(p, remember),
        None => app.open_start_dialog(),
    }

    let mut terminal = ratatui::init();
    let feats = TermFeatures {
        mouse: !cli.no_mouse,
        enhanced_keys: terminal::supports_keyboard_enhancement().unwrap_or(false),
        titles: term_name != "linux" && term_name != "dumb",
    };
    if cfg!(unix) {
        term::push_title(feats);
    }
    term::enable_extras(feats);

    let result = run(&mut terminal, &mut app, feats);

    app.macro_cancel.store(true, Ordering::Relaxed);
    if let Some(s) = &app.session {
        s.disconnect();
    }
    term::disable_extras(feats);
    ratatui::restore();
    if cfg!(unix) {
        term::pop_title(feats);
    }
    if let Err(e) = result {
        eprintln!("tn3270: {e}");
        std::process::exit(1);
    }
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App, feats: TermFeatures) -> io::Result<()> {
    let mut tick = Instant::now();
    loop {
        if app.dirty.swap(false, Ordering::Relaxed) {
            app.start_macro_if_ready();
        }
        if let Some(t) = app.title.take() {
            term::set_title(feats, &t);
        }
        terminal.draw(|f| app.draw(f))?;

        // Espera por input, por notificação da sessão ou pelo relógio
        loop {
            if event::poll(Duration::from_millis(40))? || app.dirty.load(Ordering::Relaxed) {
                break;
            }
            let period = if matches!(app.dialog, Some(dialogs::Dialog::TransferProgress(_))) {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(1)
            };
            if tick.elapsed() >= period {
                tick = Instant::now();
                break;
            }
        }
        while event::poll(Duration::ZERO)? {
            match event::read()? {
                Event::Key(k) => app.handle_key(k),
                Event::Mouse(m) => app.handle_mouse(m),
                Event::Paste(text) => app.paste(&text),
                _ => {}
            }
            if app.quit {
                return Ok(());
            }
            if let Some(ext) = app.external.take() {
                term::suspend(feats);
                let host = app.profile.as_ref().map(|p| p.host.clone());
                term::run_external(ext, app.lang, host.as_deref());
                term::resume(terminal, feats)?;
                break;
            }
        }
    }
}
