# Building and installing – Windows and Linux

🌐 [Português](COMPILACAO.md) · **English** · [Español](COMPILACAO-ES.md) · [Français](COMPILACAO-FR.md)

The same source code builds two programs on each system:

| Program | Windows | Linux |
|---|---|---|
| Graphical edition | `tn3270-gui.exe` | `tn3270-gui` |
| Terminal edition | `tn3270.exe` | `tn3270` |

---

## Windows 10 / 11

### 1. Prerequisites (once)

In PowerShell:

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
winget install JRSoftware.InnoSetup          # only needed to build the installer
```

- **Build Tools with "Desktop development with C++"**: provides the MSVC compiler and the Windows SDK. They are required by the TLS library (`ring`) and to embed the icon in the `.exe`.
- **Rustup**: installs Rust with the `x86_64-pc-windows-msvc` target.

Close and reopen PowerShell, then check:

```powershell
rustc --version     # 1.85 or later
cargo --version
```

### 2. Build and test

In the project folder (where `Cargo.toml` is):

```powershell
cd C:\path\to\tn3270-rs
cargo test --workspace
cargo build --release
```

The executables are in `target\release\tn3270-gui.exe` and `target\release\tn3270.exe`. To try them without installing:

```powershell
.\target\release\tn3270-gui.exe
.\target\release\tn3270.exe 10.102.22.104:3270 --model 3
```

The terminal edition works in Windows Terminal (recommended) and in the classic console.

### 3. Build the installer (recommended)

A single command runs the tests, builds, creates the portable `.zip` and builds the installer. Inno Setup is found automatically, wherever it is installed:

```powershell
powershell -ExecutionPolicy Bypass -File .\packaging\windows\build.ps1
```

Output in `dist\windows\`:

| File | Purpose |
|---|---|
| `TN3270-Setup-1.6.1.exe` | Installer (Portuguese, English, Spanish, French) |
| `tn3270-1.6.1-windows-x64.zip` | Portable edition, no installation |
| `x64\` | Plain executables |

Options: `-SkipTests`, `-NoInstaller`, `-Arm64` (see below).

The installer:
- By default installs for the current user only, without asking for administrator rights. You can choose "all users".
- Creates Start menu shortcuts for the graphical edition and for the console.
- With the "PATH" option, you can type `tn3270` in any terminal.

### 4. Install

- **With the installer:** run `TN3270-Setup-1.6.1.exe`.
- **Portable edition:** extract the `.zip` to a folder and run `tn3270-gui.exe`.

### 5. Optional

- **ARM64** (Surface Pro X, Snapdragon): requires Clang (`winget install LLVM.LLVM`) because of the `ring` library. Then:
  ```powershell
  rustup target add aarch64-pc-windows-msvc
  .\packaging\windows\build.ps1 -Arm64
  ```
  Without this step, the x64 installer also works on Windows 11 ARM through emulation.
- **Code signing** (avoids the SmartScreen warning): sign the `.exe` files in `dist\windows\x64\` before building the installer, then sign the installer itself:
  ```powershell
  signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\windows\x64\*.exe
  .\packaging\windows\build.ps1 -SkipTests
  signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\windows\TN3270-Setup-1.6.1.exe
  ```
- **Terminal edition on Windows:** use **Windows Terminal** (24-bit colors, mouse and Alt+letter for the menus). Ctrl+Z opens `cmd.exe` (or `%COMSPEC%`); `exit` returns to the emulator. PowerShell completion:
  ```powershell
  tn3270 --completions powershell | Out-String | Invoke-Expression   # add it to $PROFILE to make it permanent
  ```
- **Graphics renderer:** on Windows the graphical edition uses Direct3D 12, which works in VMs and RDP sessions without OpenGL. To force OpenGL: `set TN3270_RENDERER=glow`.

### Common problems on Windows

| Symptom | Solution |
|---|---|
| `link.exe not found` or an error compiling `ring` | The Build Tools C++ workload is missing (step 1) |
| `cargo` is not recognized | Close and reopen PowerShell after installing Rustup |
| Warning "Windows resources not embedded" | The Windows SDK is missing. The program works, just without an icon in the `.exe` |
| The firewall asks about `session-*.exe` during `cargo test` | These are the loopback network tests (127.0.0.1); you can deny |
| Script blocked by the execution policy | Use `powershell -ExecutionPolicy Bypass -File ...` as shown |

---

## Linux

### 1. Prerequisites (once)

A C compiler and Rust (via rustup):

```bash
# Debian / Ubuntu / Mint
sudo apt install build-essential curl
# Fedora / RHEL
sudo dnf install gcc curl
# Arch
sudo pacman -S base-devel curl

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustc --version     # 1.85 or later
```

To run the graphical edition you need a desktop environment (X11 or Wayland) with OpenGL (Mesa). Any desktop installation already has them.

### 2. Build and test

```bash
cd tn3270-rs
cargo test --workspace
cargo build --release
./target/release/tn3270-gui
./target/release/tn3270 10.102.22.104:3270 --model 3
```

### 3. Install

**From source (any distribution):**

```bash
cargo install --path crates/tn3270-tui      # installs ~/.cargo/bin/tn3270
cargo install --path crates/tn3270-gui      # installs ~/.cargo/bin/tn3270-gui
```

To make it appear in the applications menu:

```bash
install -Dm644 packaging/tn3270-gui.desktop ~/.local/share/applications/tn3270-gui.desktop
install -Dm644 packaging/tn3270-gui.svg ~/.local/share/icons/hicolor/scalable/apps/tn3270-gui.svg
```

**With the prebuilt packages:**

```bash
# Debian / Ubuntu / Mint (Debian 10+, Ubuntu 20.04+)
sudo apt install ./tn3270-tui_1.6.1-1_amd64.deb ./tn3270-gui_1.6.1-1_amd64.deb

# Other distributions (glibc 2.28+): Fedora, RHEL 8+, Arch, openSUSE
tar xzf tn3270-1.6.1-linux-x86_64.tar.gz
cd tn3270-1.6.1-linux-x86_64 && ./install.sh     # or: sudo PREFIX=/usr/local ./install.sh
```

The packages also install shell completion (bash, zsh, fish) and the manual page: `man tn3270`. Open a new terminal and try `tn3270 --<Tab><Tab>`.

If you installed with `cargo install`, generate them by hand:

```bash
mkdir -p ~/.local/share/bash-completion/completions ~/.local/share/man/man1
tn3270 --completions bash > ~/.local/share/bash-completion/completions/tn3270
tn3270 --man | gzip > ~/.local/share/man/man1/tn3270.1.gz
```

### 4. Build the packages (.deb and .tar.gz)

Binaries built the usual way require the glibc of the machine they were built on. The following script builds binaries for glibc 2.28 or later, the `.deb` packages and the portable `.tar.gz`:

```bash
pip install ziglang                      # once
cargo install cargo-zigbuild cargo-deb   # once
./packaging/linux/build-packages.sh      # output in dist/linux/
ARCH=aarch64 ./packaging/linux/build-packages.sh   # ARM64 (after: rustup target add aarch64-unknown-linux-gnu)
```

---

## Testing without a mainframe

On both systems, with Python 3:

```bash
python tools/fakehost.py 3270          # ISPF-like screen at 24×80
python tools/fakehost.py 3270 --big    # simulates Hercules writing at 32×80
```

In another window: `tn3270 127.0.0.1:3270` or `tn3270-gui 127.0.0.1:3270`.

The simulated host also answers `IND$FILE` (TSO): type on the `Option ===>` line or use **Tools → File Transfer**. The data set `'EDUARDO.JCL(HELLO)'` is ready to be received; whatever you send is kept while the simulated host is running.

```bash
tn3270 127.0.0.1:3270 --get "'EDUARDO.JCL(HELLO)'" hello.jcl
```

## Where the settings are stored

| | Windows | Linux |
|---|---|---|
| Profiles and preferences | `%APPDATA%\tn3270\settings.json` | `~/.config/tn3270/settings.json` |
| Macros | `%APPDATA%\tn3270\macros\` | `~/.config/tn3270/macros/` |
| Traffic logs | `%APPDATA%\tn3270\logs\` | `~/.config/tn3270/logs/` |
| Saved screens | Documents | `~/Documents` (or `~`) |

The settings file is the same on both systems: you can export it (Tools → Configuration → Export…) on one and import it on the other. JSON macros are also compatible between Windows, Linux and the C#/WPF edition.
