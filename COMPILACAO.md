# Compilação e instalação – Windows e Linux

🌐 **Português** · [English](COMPILACAO-EN.md) · [Español](COMPILACAO-ES.md) · [Français](COMPILACAO-FR.md)

O mesmo código-fonte gera, em cada sistema, dois programas:

| Programa | Windows | Linux |
|---|---|---|
| Versão gráfica | `tn3270-gui.exe` | `tn3270-gui` |
| Versão de terminal | `tn3270.exe` | `tn3270` |

---

## Windows 10 / 11

### 1. Pré-requisitos (uma vez)

Num PowerShell:

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
winget install JRSoftware.InnoSetup          # só para gerar o instalador
```

- **Build Tools com "Desenvolvimento para desktop com C++"**: fornece o compilador MSVC e o Windows SDK. São necessários para a biblioteca TLS (`ring`) e para embutir o ícone no `.exe`.
- **Rustup**: instala o Rust com o alvo `x86_64-pc-windows-msvc`.

Feche e reabra o PowerShell e confirme:

```powershell
rustc --version     # 1.85 ou superior
cargo --version
```

### 2. Compilar e testar

Na pasta do projeto (onde está o `Cargo.toml`):

```powershell
cd C:\caminho\para\tn3270-rs
cargo test --workspace
cargo build --release
```

Os executáveis ficam em `target\release\tn3270-gui.exe` e `target\release\tn3270.exe`. Para os experimentar sem instalar:

```powershell
.\target\release\tn3270-gui.exe
.\target\release\tn3270.exe 10.102.22.104:3270 --model 3
```

A versão de terminal funciona no Windows Terminal (recomendado) e na consola clássica.

### 3. Gerar o instalador (recomendado)

Um único comando corre os testes, compila, cria a versão portátil `.zip` e gera o instalador. O Inno Setup é encontrado automaticamente, esteja onde estiver instalado:

```powershell
powershell -ExecutionPolicy Bypass -File .\packaging\windows\build.ps1
```

Resultado em `dist\windows\`:

| Ficheiro | Uso |
|---|---|
| `TN3270-Setup-1.6.1.exe` | Instalador (português, inglês, espanhol, francês) |
| `tn3270-1.6.1-windows-x64.zip` | Versão portátil, sem instalação |
| `x64\` | Executáveis soltos |

Opções: `-SkipTests`, `-NoInstaller`, `-Arm64` (ver abaixo).

O instalador:
- Por omissão instala só para o utilizador atual, sem pedir administrador. Pode escolher "todos os utilizadores".
- Cria atalhos no menu Iniciar para a versão gráfica e para a consola.
- Com a opção "PATH", passa a poder escrever `tn3270` em qualquer terminal.

### 4. Instalar

- **Com instalador:** execute `TN3270-Setup-1.6.1.exe`.
- **Versão portátil:** extraia o `.zip` para uma pasta e execute `tn3270-gui.exe`.

### 5. Opcional

- **ARM64** (Surface Pro X, Snapdragon): requer o Clang (`winget install LLVM.LLVM`), por causa da biblioteca `ring`. Depois:
  ```powershell
  rustup target add aarch64-pc-windows-msvc
  .\packaging\windows\build.ps1 -Arm64
  ```
  Sem este passo, o instalador x64 também funciona no Windows 11 ARM, por emulação.
- **Assinatura digital** (evita o aviso do SmartScreen): assine os `.exe` em `dist\windows\x64\` antes de gerar o instalador, e depois o próprio instalador:
  ```powershell
  signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\windows\x64\*.exe
  .\packaging\windows\build.ps1 -SkipTests
  signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\windows\TN3270-Setup-1.6.1.exe
  ```
- **Versão de terminal no Windows:** use o **Windows Terminal** (cores de 24 bits, rato e Alt+letra nos menus). Ctrl+Z abre o `cmd.exe` (ou o `%COMSPEC%`); `exit` volta ao emulador. Autocompletar no PowerShell:
  ```powershell
  tn3270 --completions powershell | Out-String | Invoke-Expression   # acrescente ao $PROFILE para ficar permanente
  ```
- **Renderizador gráfico:** no Windows a versão gráfica usa Direct3D 12, que funciona em VMs e sessões RDP sem OpenGL. Para forçar OpenGL: `set TN3270_RENDERER=glow`.

### Problemas comuns no Windows

| Sintoma | Solução |
|---|---|
| `link.exe not found` ou erro a compilar `ring` | Falta o workload C++ das Build Tools (passo 1) |
| `cargo` não é reconhecido | Feche e reabra o PowerShell depois de instalar o Rustup |
| Aviso "Windows resources not embedded" | Falta o Windows SDK. O programa funciona, só sem ícone no `.exe` |
| Firewall pergunta sobre `session-*.exe` durante `cargo test` | São os testes de rede em loopback (127.0.0.1); pode recusar |
| Script bloqueado pela política de execução | Use `powershell -ExecutionPolicy Bypass -File ...` como indicado |

---

## Linux

### 1. Pré-requisitos (uma vez)

Um compilador C e o Rust (via rustup):

```bash
# Debian / Ubuntu / Mint
sudo apt install build-essential curl
# Fedora / RHEL
sudo dnf install gcc curl
# Arch
sudo pacman -S base-devel curl

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustc --version     # 1.85 ou superior
```

Para correr a versão gráfica é preciso um ambiente de trabalho (X11 ou Wayland) com OpenGL (Mesa). Qualquer instalação desktop já os tem.

### 2. Compilar e testar

```bash
cd tn3270-rs
cargo test --workspace
cargo build --release
./target/release/tn3270-gui
./target/release/tn3270 10.102.22.104:3270 --model 3
```

### 3. Instalar

**A partir do código (qualquer distribuição):**

```bash
cargo install --path crates/tn3270-tui      # instala ~/.cargo/bin/tn3270
cargo install --path crates/tn3270-gui      # instala ~/.cargo/bin/tn3270-gui
```

Para aparecer no menu de aplicações:

```bash
install -Dm644 packaging/tn3270-gui.desktop ~/.local/share/applications/tn3270-gui.desktop
install -Dm644 packaging/tn3270-gui.svg ~/.local/share/icons/hicolor/scalable/apps/tn3270-gui.svg
```

**Com os pacotes já gerados:**

```bash
# Debian / Ubuntu / Mint (Debian 10+, Ubuntu 20.04+)
sudo apt install ./tn3270-tui_1.6.1-1_amd64.deb ./tn3270-gui_1.6.1-1_amd64.deb

# Outras distribuições (glibc 2.28+): Fedora, RHEL 8+, Arch, openSUSE
tar xzf tn3270-1.6.1-linux-x86_64.tar.gz
cd tn3270-1.6.1-linux-x86_64 && ./install.sh     # ou: sudo PREFIX=/usr/local ./install.sh
```

Os pacotes instalam também o autocompletar (bash, zsh, fish) e a página de manual: `man tn3270`. Abra um novo terminal e experimente `tn3270 --<Tab><Tab>`.

Se instalou com `cargo install`, gere-os à mão:

```bash
mkdir -p ~/.local/share/bash-completion/completions ~/.local/share/man/man1
tn3270 --completions bash > ~/.local/share/bash-completion/completions/tn3270
tn3270 --man | gzip > ~/.local/share/man/man1/tn3270.1.gz
```

### 4. Gerar os pacotes (.deb e .tar.gz)

Os binários compilados normalmente exigem a glibc da máquina onde são gerados. O script seguinte gera binários para glibc 2.28 ou superior, pacotes `.deb` e o `.tar.gz` portátil:

```bash
pip install ziglang                      # uma vez
cargo install cargo-zigbuild cargo-deb   # uma vez
./packaging/linux/build-packages.sh      # resultado em dist/linux/
ARCH=aarch64 ./packaging/linux/build-packages.sh   # ARM64 (após: rustup target add aarch64-unknown-linux-gnu)
```

---

## Testar sem mainframe

Em ambos os sistemas, com Python 3:

```bash
python tools/fakehost.py 3270          # ecrã tipo ISPF em 24×80
python tools/fakehost.py 3270 --big    # simula o Hercules a escrever em 32×80
```

Noutra janela: `tn3270 127.0.0.1:3270` ou `tn3270-gui 127.0.0.1:3270`.

O host simulado também responde ao `IND$FILE` (TSO): escreva na linha `Option ===>` ou use **Ferramentas → Transferência de ficheiros**. Já tem o data set `'EDUARDO.JCL(HELLO)'` para receber; o que enviar fica guardado enquanto o host simulado estiver a correr.

```bash
tn3270 127.0.0.1:3270 --get "'EDUARDO.JCL(HELLO)'" hello.jcl
```

## Onde ficam as configurações

| | Windows | Linux |
|---|---|---|
| Perfis e preferências | `%APPDATA%\tn3270\settings.json` | `~/.config/tn3270/settings.json` |
| Macros | `%APPDATA%\tn3270\macros\` | `~/.config/tn3270/macros/` |
| Registos de tráfego | `%APPDATA%\tn3270\logs\` | `~/.config/tn3270/logs/` |
| Ecrãs guardados | Documentos | `~/Documents` (ou `~`) |

O ficheiro de configuração é igual nos dois sistemas: pode exportá-lo (Ferramentas → Configuração → Exportar) num e importá-lo no outro. As macros JSON também são compatíveis entre Windows, Linux e a versão C#/WPF.
