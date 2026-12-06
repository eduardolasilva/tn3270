# Compilación e instalación – Windows y Linux

🌐 [Português](COMPILACAO.md) · [English](COMPILACAO-EN.md) · **Español** · [Français](COMPILACAO-FR.md)

El mismo código fuente genera, en cada sistema, dos programas:

| Programa | Windows | Linux |
|---|---|---|
| Versión gráfica | `tn3270-gui.exe` | `tn3270-gui` |
| Versión de terminal | `tn3270.exe` | `tn3270` |

---

## Windows 10 / 11

### 1. Requisitos previos (una sola vez)

En PowerShell:

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
winget install JRSoftware.InnoSetup          # solo para generar el instalador
```

- **Build Tools con "Desarrollo para el escritorio con C++"**: proporciona el compilador MSVC y el Windows SDK. Son necesarios para la biblioteca TLS (`ring`) y para incrustar el icono en el `.exe`.
- **Rustup**: instala Rust con el destino `x86_64-pc-windows-msvc`.

Cierre y vuelva a abrir PowerShell y compruebe:

```powershell
rustc --version     # 1.85 o superior
cargo --version
```

### 2. Compilar y probar

En la carpeta del proyecto (donde está `Cargo.toml`):

```powershell
cd C:\ruta\a\tn3270-rs
cargo test --workspace
cargo build --release
```

Los ejecutables quedan en `target\release\tn3270-gui.exe` y `target\release\tn3270.exe`. Para probarlos sin instalar:

```powershell
.\target\release\tn3270-gui.exe
.\target\release\tn3270.exe 10.102.22.104:3270 --model 3
```

La versión de terminal funciona en Windows Terminal (recomendado) y en la consola clásica.

### 3. Generar el instalador (recomendado)

Un único comando ejecuta las pruebas, compila, crea la versión portátil `.zip` y genera el instalador. Inno Setup se encuentra automáticamente, esté donde esté instalado:

```powershell
powershell -ExecutionPolicy Bypass -File .\packaging\windows\build.ps1
```

Resultado en `dist\windows\`:

| Archivo | Uso |
|---|---|
| `TN3270-Setup-1.6.0.exe` | Instalador (portugués, inglés, español, francés) |
| `tn3270-1.6.0-windows-x64.zip` | Versión portátil, sin instalación |
| `x64\` | Ejecutables sueltos |

Opciones: `-SkipTests`, `-NoInstaller`, `-Arm64` (ver más abajo).

El instalador:
- De forma predeterminada instala solo para el usuario actual, sin pedir permisos de administrador. Puede elegir "todos los usuarios".
- Crea accesos directos en el menú Inicio para la versión gráfica y para la consola.
- Con la opción "PATH", podrá escribir `tn3270` en cualquier terminal.

### 4. Instalar

- **Con el instalador:** ejecute `TN3270-Setup-1.6.0.exe`.
- **Versión portátil:** extraiga el `.zip` en una carpeta y ejecute `tn3270-gui.exe`.

### 5. Opcional

- **ARM64** (Surface Pro X, Snapdragon): requiere Clang (`winget install LLVM.LLVM`) por la biblioteca `ring`. Después:
  ```powershell
  rustup target add aarch64-pc-windows-msvc
  .\packaging\windows\build.ps1 -Arm64
  ```
  Sin este paso, el instalador x64 también funciona en Windows 11 ARM mediante emulación.
- **Firma digital** (evita el aviso de SmartScreen): firme los `.exe` de `dist\windows\x64\` antes de generar el instalador y, después, el propio instalador:
  ```powershell
  signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\windows\x64\*.exe
  .\packaging\windows\build.ps1 -SkipTests
  signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\windows\TN3270-Setup-1.6.0.exe
  ```
- **Versión de terminal en Windows:** use **Windows Terminal** (colores de 24 bits, ratón y Alt+letra en los menús). Ctrl+Z abre `cmd.exe` (o `%COMSPEC%`); `exit` vuelve al emulador. Autocompletado en PowerShell:
  ```powershell
  tn3270 --completions powershell | Out-String | Invoke-Expression   # añádalo a $PROFILE para que sea permanente
  ```
- **Motor gráfico:** en Windows la versión gráfica usa Direct3D 12, que funciona en máquinas virtuales y sesiones RDP sin OpenGL. Para forzar OpenGL: `set TN3270_RENDERER=glow`.

### Problemas habituales en Windows

| Síntoma | Solución |
|---|---|
| `link.exe not found` o error al compilar `ring` | Falta la carga de trabajo C++ de las Build Tools (paso 1) |
| `cargo` no se reconoce | Cierre y vuelva a abrir PowerShell después de instalar Rustup |
| Aviso "Windows resources not embedded" | Falta el Windows SDK. El programa funciona, solo que sin icono en el `.exe` |
| El firewall pregunta por `session-*.exe` durante `cargo test` | Son las pruebas de red en loopback (127.0.0.1); puede denegarlo |
| Script bloqueado por la directiva de ejecución | Use `powershell -ExecutionPolicy Bypass -File ...` como se indica |

---

## Linux

### 1. Requisitos previos (una sola vez)

Un compilador de C y Rust (mediante rustup):

```bash
# Debian / Ubuntu / Mint
sudo apt install build-essential curl
# Fedora / RHEL
sudo dnf install gcc curl
# Arch
sudo pacman -S base-devel curl

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustc --version     # 1.85 o superior
```

Para ejecutar la versión gráfica se necesita un entorno de escritorio (X11 o Wayland) con OpenGL (Mesa). Cualquier instalación de escritorio ya los tiene.

### 2. Compilar y probar

```bash
cd tn3270-rs
cargo test --workspace
cargo build --release
./target/release/tn3270-gui
./target/release/tn3270 10.102.22.104:3270 --model 3
```

### 3. Instalar

**Desde el código fuente (cualquier distribución):**

```bash
cargo install --path crates/tn3270-tui      # instala ~/.cargo/bin/tn3270
cargo install --path crates/tn3270-gui      # instala ~/.cargo/bin/tn3270-gui
```

Para que aparezca en el menú de aplicaciones:

```bash
install -Dm644 packaging/tn3270-gui.desktop ~/.local/share/applications/tn3270-gui.desktop
install -Dm644 packaging/tn3270-gui.svg ~/.local/share/icons/hicolor/scalable/apps/tn3270-gui.svg
```

**Con los paquetes ya generados:**

```bash
# Debian / Ubuntu / Mint (Debian 10+, Ubuntu 20.04+)
sudo apt install ./tn3270-tui_1.6.0-1_amd64.deb ./tn3270-gui_1.6.0-1_amd64.deb

# Otras distribuciones (glibc 2.28+): Fedora, RHEL 8+, Arch, openSUSE
tar xzf tn3270-1.6.0-linux-x86_64.tar.gz
cd tn3270-1.6.0-linux-x86_64 && ./install.sh     # o: sudo PREFIX=/usr/local ./install.sh
```

Los paquetes también instalan el autocompletado (bash, zsh, fish) y la página de manual: `man tn3270`. Abra un terminal nuevo y pruebe `tn3270 --<Tab><Tab>`.

Si instaló con `cargo install`, genérelos a mano:

```bash
mkdir -p ~/.local/share/bash-completion/completions ~/.local/share/man/man1
tn3270 --completions bash > ~/.local/share/bash-completion/completions/tn3270
tn3270 --man | gzip > ~/.local/share/man/man1/tn3270.1.gz
```

### 4. Generar los paquetes (.deb y .tar.gz)

Los binarios compilados de la forma habitual exigen la glibc de la máquina donde se generan. El siguiente script genera binarios para glibc 2.28 o superior, los paquetes `.deb` y el `.tar.gz` portátil:

```bash
pip install ziglang                      # una sola vez
cargo install cargo-zigbuild cargo-deb   # una sola vez
./packaging/linux/build-packages.sh      # resultado en dist/linux/
ARCH=aarch64 ./packaging/linux/build-packages.sh   # ARM64 (después de: rustup target add aarch64-unknown-linux-gnu)
```

---

## Probar sin mainframe

En ambos sistemas, con Python 3:

```bash
python tools/fakehost.py 3270          # pantalla tipo ISPF en 24×80
python tools/fakehost.py 3270 --big    # simula Hercules escribiendo en 32×80
```

En otra ventana: `tn3270 127.0.0.1:3270` o `tn3270-gui 127.0.0.1:3270`.

El host simulado también responde a `IND$FILE` (TSO): escriba en la línea `Option ===>` o use **Herramientas → Transferencia de archivos**. El data set `'EDUARDO.JCL(HELLO)'` ya está listo para recibir; lo que envíe se guarda mientras el host simulado esté en ejecución.

```bash
tn3270 127.0.0.1:3270 --get "'EDUARDO.JCL(HELLO)'" hello.jcl
```

## Dónde se guarda la configuración

| | Windows | Linux |
|---|---|---|
| Perfiles y preferencias | `%APPDATA%\tn3270\settings.json` | `~/.config/tn3270/settings.json` |
| Macros | `%APPDATA%\tn3270\macros\` | `~/.config/tn3270/macros/` |
| Registros de tráfico | `%APPDATA%\tn3270\logs\` | `~/.config/tn3270/logs/` |
| Pantallas guardadas | Documentos | `~/Documents` (o `~`) |

El archivo de configuración es igual en ambos sistemas: puede exportarlo (Herramientas → Configuración → Exportar…) en uno e importarlo en el otro. Las macros JSON también son compatibles entre Windows, Linux y la versión C#/WPF.
