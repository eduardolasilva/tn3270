# TN3270 Terminal Emulator for Linux and Windows (Rust)

🌐 [Português](README.md) · **English** · [Español](README-ES.md) · [Français](README-FR.md)

IBM 3270 terminal emulator (TN3270 / TN3270E with TLS) for **Linux and Windows 10/11**, written in Rust, in two editions:

| Edition | Binary | Technology |
|---|---|---|
| Terminal (text mode) | `tn3270` | ratatui + crossterm |
| Graphical | `tn3270-gui` | egui / eframe (Linux: OpenGL on X11/Wayland; Windows: Direct3D 12) |

Both share the same core (`tn3270-core`): protocol, 3270 data stream, screen, EBCDIC, macros, profiles and translations. It is a port of the Windows edition (C#/WPF 1.2.1), with the same fixes and the same JSON macro format.

Project: [GitHub](https://github.com/eduardolasilva/tn3270) · [SourceForge](https://sourceforge.net/projects/tn3270/)

User interface in **Portuguese (PT and BR), English, Spanish and French**. By default it uses the system language (`LANG`).

## Installation

> Full build and installation instructions for both systems: **[COMPILACAO-EN.md](COMPILACAO-EN.md)**.

**Windows 10/11:** run `TN3270-Setup-1.6.1.exe` (created by `packaging\windows\build.ps1`), or extract `tn3270-1.6.1-windows-x64.zip`.

**Debian / Ubuntu / Mint** (Debian 10+, Ubuntu 20.04+):

```bash
sudo apt install ./tn3270-tui_1.6.1-1_amd64.deb ./tn3270-gui_1.6.1-1_amd64.deb
```

**Other distributions** (Fedora, Arch, openSUSE… with glibc ≥ 2.28):

```bash
tar xzf tn3270-1.6.1-linux-x86_64.tar.gz
cd tn3270-1.6.1-linux-x86_64
./install.sh                          # installs into ~/.local
sudo PREFIX=/usr/local ./install.sh   # or for all users
```

The graphical edition needs OpenGL and the X11/Wayland libraries found on any desktop (Mesa, `libxkbcommon`). On servers without a desktop, use the terminal edition.

## Usage

### Terminal edition

```bash
tn3270                                      # opens the list of saved connections (or the connection form)
tn3270 mvs.example.com                      # port 23
tn3270 10.102.22.104:3270 --model 3         # host:port, model 3 (32×80)
tn3270 zos.example.com --tls --lu TSO00001  # TLS (port 992) with an LU
tn3270 lab --tls --insecure                 # self-signed certificate (testing)
tn3270 --profile Hercules                   # saved profile (shared with the graphical edition)
tn3270 10.0.0.5 --save-profile Hercules     # save as a profile
tn3270 --list-profiles
tn3270 --profile Hercules --macro logon.json --trace /tmp/trace.log
```

Options: `--model 2..5`, `--codepage 37|1140|284|1145|297|1147|500|1148|1047`, `--mono` (3278), `--no-tn3270e`, `--strict`, `--palette color|green|amber|white`, `--colors true|256|16|none`, `--ascii`, `--no-mouse`, `--lang pt-PT|pt-BR|en|es|fr`. See `tn3270 --help` or `man tn3270`.

**Interface:**

- **Menu bar** at the top (File, Session, Keys, View, Tools, Help): opens with **Ctrl+A**, **Alt+underlined letter** or the mouse; inside a menu use ←→ ↑↓ Enter Esc.
- **Shortcut bar** at the bottom, `nano` style (clickable): `^A Menu  ^P Commands  ^L Clear  Esc Reset  ^Z Shell  ^G Help  ^Q Quit`.
- **Quit:** Ctrl+Q or Ctrl+C (asks for confirmation when a session is active; Enter/Y confirms, N/Esc cancels) or File → Exit.
- **Command palette (Ctrl+P):** type part of the name of any action (`pf3`, `clear`, `macro`, `connect`…) and press Enter. Special prefixes:
  - `|grep -n ERROR`, `|less`, `|lp`, `|xclip -sel c` — sends the screen text to a shell command;
  - `!ls -l ~/macros` — runs a command in the shell and comes back;
  - `mvs.example.com:23` — connects to that host.
- **Shell (Ctrl+Z):** opens `$SHELL` without dropping the session; `exit` returns to the emulator (the `TN3270_SHELL` and `TN3270_HOST` variables are available).
- **Dialogs:** connection (profile, host, port, LU, model, code page, TLS…), saved connections (Enter connects, E edits, Del deletes), PF1–PF24/PA/Clear/Attn keypad, macros, language.
- **Help (Ctrl+G):** tabs Keys, Menus & commands, Command line and About (with the dinosaur, the author, Eduardo Silva, and the project links, clickable with the mouse).
- Colors adapt to the terminal (24-bit, 256, 16 or `NO_COLOR`); on the Linux console (`TERM=linux`) only ASCII symbols are used. On an 80×24 terminal the 3270 screen takes the whole window and the status line is hidden.

**Scripting (no screen):**

```bash
tn3270 --profile Hercules --batch                                # prints the first screen
tn3270 host --batch --macro logon.json --wait-text READY --timeout 60 > screen.txt
tn3270 host --batch | grep -i error
```

Exit codes: 0 ok · 1 connection failed · 2 usage error · 3 timeout · 4 macro failed.

**Shell completion and manual page** (already included in the `.deb` and the `.tar.gz`):

```bash
tn3270 --completions bash > ~/.local/share/bash-completion/completions/tn3270   # also zsh, fish, powershell
tn3270 --man | man -l -
```

### Graphical edition

```bash
tn3270-gui                 # opens the connection dialog
tn3270-gui Hercules        # connects to the "Hercules" profile
tn3270-gui 10.0.0.5:3270   # connects directly
```

Menus in the style of Mocha TN3270:
- **File:** new connection, recent connections, disconnect, save screen as text, exit.
- **Edit:** copy, append, paste, select all.
- **View:** toolbar and PF key bar, crosshair, hotspots, field highlighting, colors, font size, language.
- **Tools:** file transfer (send/receive, IND$FILE), macros (record, stop, run), strict keyboard lock, traffic log, configuration (export, import, reset).
- **Help:** keyboard map, about (author and project links).
- **Right mouse button** on the screen: Copy (the selection, or the whole screen), Append, Paste (into the field you clicked) and Select all.

## File transfer (IND$FILE)

Menu **Tools → File Transfer** (in both editions):
- **Send file to IBM Mainframe…** (`IND$FILE PUT`)
- **Receive file from IBM Mainframe…** (`IND$FILE GET`)

It works like PCOMM, x3270 or Extra!: the emulator types the `IND$FILE` command on the host command line and presses ENTER; the host IND$FILE program then exchanges the data with the terminal through structured fields (**DFT** protocol, Write Structured Field `0xD0`).

1. On the host, go to a command line: **TSO READY**, **ISPF option 6** or **CMS Ready** (on CICS, the IND$FILE transaction).
2. Choose the local file and the host file: TSO `'USER.DATA'` or `JCL(MEMBER)`; CMS `NAME TYPE A`; CICS `NAME`. On TSO, a name **without quotes** gets the user prefix (`INEFE07.SOURCE` becomes `INEFE07.INEFE07.SOURCE`) — use quotes for the full name. For a library (PDS) give the member: `'INEFE07.SOURCE(PGM107)'`. On an ISPF `Option ===>`/`Command ===>` line the emulator adds `TSO ` to the command automatically.
3. **Text** mode (ASCII with CR/LF line ends; by default it converts with the session code page so accented characters are correct, and the local file is UTF-8) or **Binary** (no conversion).
4. When sending to TSO/CMS you can define the new data set: RECFM, LRECL, BLKSIZE and space (tracks, cylinders or blocks). The generated command is shown before transferring.

The progress is shown during the transfer and it can be cancelled (Esc in the terminal edition). At the end the host message is shown (`TRANS03 File transfer complete` = success).

In the terminal edition, Tab on the local file field completes the path like bash does. Transfers can also run without a screen, from scripts:

```bash
tn3270 -P Hercules --put prog.cbl "'IBMUSER.COBOL(PROG)'"
tn3270 -P Hercules --get "'IBMUSER.JCL(TEST)'" test.jcl --replace
tn3270 -P Hercules --put data.bin "'IBMUSER.BIN'" --binary --ft-options "RECFM(U)"
```

Requirements: the host must request the terminal *Query Reply* (the emulator announces DFT/DDM support; the old CUT mode is not supported). The DFT block size (4096 by default) is changed in the graphical edition dialog and applies at the next connection.

## Keyboard map

| Key | 3270 function |
|---|---|
| Enter | ENTER |
| F1–F12 / Shift+F1–F12 | PF1–PF12 / PF13–PF24 |
| Page Up / Page Down | PF7 / PF8 |
| Alt+1 / Alt+2 / Alt+3 | PA1 / PA2 / PA3 |
| Ctrl+L (or Pause in the graphical edition) | CLEAR |
| AltGr+key | Characters such as `@ € [ ] { }` (also on Windows, where AltGr arrives as Ctrl+Alt) |
| Esc or Ctrl+R | RESET |
| Ctrl+T / Ctrl+Y | ATTN / SYSREQ |
| Tab / Shift+Tab | Next / previous field |
| Home / End | First field / end of field |
| Ctrl+E / Ctrl+U / Ctrl+K | Erase EOF / Erase Input / Field Exit |
| Insert | Insert mode |
| Ctrl+F | Highlight input fields |
| Mouse click / wheel | Position the cursor or click a hotspot (`F3=Exit`, `PF8`, `ENTER`…) / next or previous field |

Differences between the editions:
- **Graphical:** Shift+Enter = new line; Ctrl+C / Ctrl+V / Ctrl+A = copy / paste / select all; Ctrl+S = save screen; Ctrl+N = new connection; mouse drag = rectangular selection; right button = Copy / Paste menu.
- **Terminal:** Ctrl+J (or Shift+Enter on terminals with the kitty keyboard protocol) = new line; Ctrl+A / Alt+letter = menus; Ctrl+P = command palette; Ctrl+N = new connection; Ctrl+O = copy the screen (OSC 52, works over SSH and inside tmux); Ctrl+S = save screen; Ctrl+\\ = send the screen to a command; Ctrl+W = traffic log; Ctrl+Z = shell; Ctrl+Q / Ctrl+C = quit; Shift+drag = select text with the terminal itself.

## Files

| What | Windows | Linux |
|---|---|---|
| Profiles and preferences (shared by both editions) | `%APPDATA%\tn3270\settings.json` | `~/.config/tn3270/settings.json` |
| Macros (same format as the C#/WPF edition) | `%APPDATA%\tn3270\macros\` | `~/.config/tn3270/macros/` |
| Traffic logs | `%APPDATA%\tn3270\logs\` | `~/.config/tn3270/logs/` |

## Troubleshooting

- **Traffic log** (graphical edition: Tools → Log traffic; terminal edition: Ctrl+W or `--trace`). Records the Telnet negotiation and every 3270 record in hexadecimal and decoded: command, WCC, `SBA(row,column)`, SF/SFE, IC and text. Passwords (non-display fields) are masked.
- **Screen larger than the model:** if the host writes outside 24×80 (common with Hercules), the screen automatically grows to 32×80 or 43×80 and the status bar tells you which model to choose in the profile.
- **Strict keyboard lock:** off by default. Typing in a protected area only shows a warning, without locking the keyboard. Turn it on for the behavior of a real 3270 (`X PROT` until Reset).

## Building from source

See **[COMPILACAO-EN.md](COMPILACAO-EN.md)**. In short:

```bash
cargo test --workspace     # 67 tests (including a simulated TN3270E host and TLS)
cargo build --release      # target/release/tn3270[.exe] and tn3270-gui[.exe]
```

- **Windows:** `packaging\windows\build.ps1` creates the installer and the portable edition.
- **Linux:** `packaging/linux/build-packages.sh` creates the `.deb` packages and the `.tar.gz` (glibc 2.28+).

## Layout

```text
crates/tn3270-core/   shared library (no UI)
  src/session.rs        Telnet, TN3270, TN3270E, TLS (rustls), I/O thread
  src/datastream.rs     commands, orders, WSF, Query Reply, Read Modified/Buffer
  src/screen.rs         buffer, fields, editing and navigation
  src/snapshot.rs       immutable copy for drawing
  src/ebcdic.rs         9 code pages (official tables)
  src/hotspot.rs        clickable PF/PA/ENTER/CLEAR/URLs
  src/ft.rs             IND$FILE (DFT)
  src/macros.rs         JSON macros (compatible with the Windows edition)
  src/config.rs         profiles and preferences
  src/i18n.rs           translations (generated by tools/gen_i18n_rs.py)
  src/platform.rs       Windows/Linux/macOS differences (opening URLs/folders, user folders)
  tests/                data stream, loopback session, TLS
crates/tn3270-tui/    terminal edition
crates/tn3270-gui/    graphical edition
packaging/            .desktop, icons, install.sh
  windows/              build.ps1, installer.iss (Inno Setup), tn3270.ico
  linux/                build-packages.sh
tools/                simulated host, translation generator
```

## Known limitations

- **IND$FILE:** DFT mode (structured fields) only; the old CUT mode (without extended data stream) is not supported.
- **Printing:** the graphical edition saves the screen as text (Ctrl+S), which can then be printed (`lp` on Linux, Notepad on Windows). There is no direct printing.
- No DBCS (Asian code pages), 3287 printers, or the TN3270E `BIND-IMAGE`/`SYSREQ` functions.
- In the terminal edition, Shift+F1–F12 depends on the terminal emulator sending those keys. F13–F24 also work as an alternative.
