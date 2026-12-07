# Emulador de terminal TN3270 para Linux y Windows (Rust)

🌐 [Português](README.md) · [English](README-EN.md) · **Español** · [Français](README-FR.md)

Emulador de terminal IBM 3270 (TN3270 / TN3270E con TLS) para **Linux y Windows 10/11**, escrito en Rust, en dos versiones:

| Versión | Binario | Tecnología |
|---|---|---|
| Terminal (modo texto) | `tn3270` | ratatui + crossterm |
| Gráfica | `tn3270-gui` | egui / eframe (Linux: OpenGL en X11/Wayland; Windows: Direct3D 12) |

Ambas comparten el mismo núcleo (`tn3270-core`): protocolo, flujo de datos 3270, pantalla, EBCDIC, macros, perfiles y traducciones. Es un port de la versión para Windows (C#/WPF 1.2.1), con las mismas correcciones y el mismo formato de macros JSON.

Proyecto: [GitHub](https://github.com/eduardolasilva/tn3270) · [SourceForge](https://sourceforge.net/projects/tn3270/)

Interfaz en **portugués (PT y BR), inglés, español y francés**. De forma predeterminada usa el idioma del sistema (`LANG`).

## Instalación

> Instrucciones completas de compilación e instalación en ambos sistemas: **[COMPILACAO-ES.md](COMPILACAO-ES.md)**.

**Windows 10/11:** ejecute `TN3270-Setup-1.6.1.exe` (generado por `packaging\windows\build.ps1`), o extraiga `tn3270-1.6.1-windows-x64.zip`.

**Debian / Ubuntu / Mint** (Debian 10+, Ubuntu 20.04+):

```bash
sudo apt install ./tn3270-tui_1.6.1-1_amd64.deb ./tn3270-gui_1.6.1-1_amd64.deb
```

**Otras distribuciones** (Fedora, Arch, openSUSE… con glibc ≥ 2.28):

```bash
tar xzf tn3270-1.6.1-linux-x86_64.tar.gz
cd tn3270-1.6.1-linux-x86_64
./install.sh                          # instala en ~/.local
sudo PREFIX=/usr/local ./install.sh   # o para todos los usuarios
```

La versión gráfica necesita OpenGL y las bibliotecas X11/Wayland habituales en un entorno de escritorio (Mesa, `libxkbcommon`). En servidores sin entorno gráfico, use la versión de terminal.

## Uso

### Versión de terminal

```bash
tn3270                                      # abre la lista de conexiones guardadas (o el formulario de conexión)
tn3270 mvs.empresa.es                       # puerto 23
tn3270 10.102.22.104:3270 --model 3         # host:puerto, modelo 3 (32×80)
tn3270 zos.empresa.es --tls --lu TSO00001   # TLS (puerto 992) con LU
tn3270 lab --tls --insecure                 # certificado autofirmado (pruebas)
tn3270 --profile Hercules                   # perfil guardado (compartido con la versión gráfica)
tn3270 10.0.0.5 --save-profile Hercules     # guardar como perfil
tn3270 --list-profiles
tn3270 --profile Hercules --macro logon.json --trace /tmp/trace.log
```

Opciones: `--model 2..5`, `--codepage 37|1140|284|1145|297|1147|500|1148|1047`, `--mono` (3278), `--no-tn3270e`, `--strict`, `--palette color|green|amber|white`, `--colors true|256|16|none`, `--ascii`, `--no-mouse`, `--lang pt-PT|pt-BR|en|es|fr`. Vea `tn3270 --help` o `man tn3270`.

**Interfaz:**

- **Barra de menús** en la parte superior (Archivo, Sesión, Teclas, Ver, Herramientas, Ayuda): se abre con **Ctrl+A**, **Alt+letra subrayada** o con el ratón; dentro del menú ←→ ↑↓ Intro Esc.
- **Barra de atajos** en la parte inferior, al estilo de `nano` (se puede pulsar): `^A Menú  ^P Comandos  ^L Clear  Esc Reset  ^Z Shell  ^G Ayuda  ^Q Salir`.
- **Salir:** Ctrl+Q o Ctrl+C (pide confirmación si hay una sesión; Intro/S confirma, N/Esc cancela) o Archivo → Salir.
- **Paleta de comandos (Ctrl+P):** escriba parte del nombre de cualquier acción (`pf3`, `clear`, `macro`, `conectar`…) y pulse Intro. Prefijos especiales:
  - `|grep -n ERROR`, `|less`, `|lp`, `|xclip -sel c` — envía el texto de la pantalla a un comando del shell;
  - `!ls -l ~/macros` — ejecuta un comando en el shell y vuelve;
  - `mvs.empresa.es:23` — conecta a ese host.
- **Shell (Ctrl+Z):** abre `$SHELL` sin cerrar la sesión; `exit` vuelve al emulador (están disponibles las variables `TN3270_SHELL` y `TN3270_HOST`).
- **Diálogos:** conexión (perfil, host, puerto, LU, modelo, página de códigos, TLS…), conexiones guardadas (Intro conecta, E edita, Supr elimina), teclado PF1–PF24/PA/Clear/Attn, macros, idioma.
- **Ayuda (Ctrl+G):** pestañas Teclas, Menús y comandos, Línea de comandos y Acerca de (con el dinosaurio, el autor, Eduardo Silva, y los enlaces del proyecto, que se pueden pulsar con el ratón).
- Colores adaptados al terminal (24 bits, 256, 16 o `NO_COLOR`); en la consola de Linux (`TERM=linux`) solo usa símbolos ASCII. En un terminal de 80×24 la pantalla 3270 ocupa todo y se omite la línea de estado.

**Scripts (sin pantalla):**

```bash
tn3270 --profile Hercules --batch                                # imprime la primera pantalla
tn3270 host --batch --macro logon.json --wait-text READY --timeout 60 > pantalla.txt
tn3270 host --batch | grep -i error
```

Códigos de salida: 0 ok · 1 fallo de conexión · 2 error de uso · 3 tiempo agotado · 4 fallo de la macro.

**Autocompletado y manual** (ya incluidos en el `.deb` y en el `.tar.gz`):

```bash
tn3270 --completions bash > ~/.local/share/bash-completion/completions/tn3270   # también zsh, fish, powershell
tn3270 --man | man -l -
```

### Versión gráfica

```bash
tn3270-gui                 # abre el diálogo de conexión
tn3270-gui Hercules        # conecta al perfil "Hercules"
tn3270-gui 10.0.0.5:3270   # conecta directamente
```

Menús al estilo de Mocha TN3270:
- **Archivo:** nueva conexión, conexiones recientes, desconectar, guardar pantalla como texto, salir.
- **Edición:** copiar, anexar, pegar, seleccionar todo.
- **Ver:** barras de herramientas y de teclas PF, cruz, hotspots, resaltado de campos, colores, tamaño de letra, idioma.
- **Herramientas:** transferencia de archivos (enviar/recibir, IND$FILE), macros (grabar, detener, ejecutar), bloqueo estricto del teclado, registro de tráfico, configuración (exportar, importar, restablecer).
- **Ayuda:** mapa de teclado, acerca de (autor y enlaces del proyecto).
- **Botón derecho del ratón** sobre la pantalla: Copiar (la selección, o toda la pantalla), Anexar, Pegar (en el campo donde se hizo clic) y Seleccionar todo.

## Transferencia de archivos (IND$FILE)

Menú **Herramientas → Transferencia de archivos** (en ambas versiones):
- **Enviar archivo al mainframe IBM…** (`IND$FILE PUT`)
- **Recibir archivo del mainframe IBM…** (`IND$FILE GET`)

Funciona como en PCOMM, x3270 o Extra!: el emulador escribe el comando `IND$FILE` en la línea de comandos del host y pulsa ENTER; el programa IND$FILE del host intercambia los datos con el terminal mediante campos estructurados (protocolo **DFT**, Write Structured Field `0xD0`).

1. En el host, vaya a una línea de comandos: **TSO READY**, **opción 6 de ISPF** o **CMS Ready** (en CICS, la transacción IND$FILE).
2. Elija el archivo local y el archivo en el host: TSO `'USER.DATOS'` o `JCL(MIEMBRO)`; CMS `NOMBRE TIPO A`; CICS `NOMBRE`. En TSO, un nombre **sin comillas** recibe el prefijo del usuario (`INEFE07.FUENTES` pasa a `INEFE07.INEFE07.FUENTES`): use comillas para el nombre completo. En una biblioteca (PDS) indique el miembro: `'INEFE07.FUENTES(PGM107)'`. En una línea `Option ===>`/`Command ===>` de ISPF el emulador añade `TSO ` al comando automáticamente.
3. Modo **Texto** (ASCII con finales de línea CR/LF; de forma predeterminada convierte con la página de códigos de la sesión para que los acentos sean correctos, y el archivo local queda en UTF-8) o **Binario** (sin conversión).
4. Al enviar a TSO/CMS puede definir el nuevo data set: RECFM, LRECL, BLKSIZE y espacio (pistas, cilindros o bloques). El comando generado se muestra antes de transferir.

Durante la transferencia se ve el progreso y se puede cancelar (Esc en la versión de terminal). Al final aparece el mensaje del host (`TRANS03 File transfer complete` = éxito).

En la versión de terminal, Tab en el campo del archivo local completa la ruta como en bash. También se puede transferir sin pantalla, desde scripts:

```bash
tn3270 -P Hercules --put prog.cbl "'IBMUSER.COBOL(PROG)'"
tn3270 -P Hercules --get "'IBMUSER.JCL(PRUEBA)'" prueba.jcl --replace
tn3270 -P Hercules --put datos.bin "'IBMUSER.BIN'" --binary --ft-options "RECFM(U)"
```

Requisitos: el host tiene que pedir la *Query Reply* al terminal (el emulador anuncia el soporte DFT/DDM; el antiguo modo CUT no está soportado). El tamaño del bloque DFT (4096 de forma predeterminada) se cambia en el diálogo de la versión gráfica y se aplica en la siguiente conexión.

## Mapa de teclado

| Tecla | Función 3270 |
|---|---|
| Intro | ENTER |
| F1–F12 / Mayús+F1–F12 | PF1–PF12 / PF13–PF24 |
| RePág / AvPág | PF7 / PF8 |
| Alt+1 / Alt+2 / Alt+3 | PA1 / PA2 / PA3 |
| Ctrl+L (o Pausa en la versión gráfica) | CLEAR |
| AltGr+tecla | Caracteres como `@ € [ ] { }` (también en Windows, donde AltGr llega como Ctrl+Alt) |
| Esc o Ctrl+R | RESET |
| Ctrl+T / Ctrl+Y | ATTN / SYSREQ |
| Tab / Mayús+Tab | Campo siguiente / anterior |
| Inicio / Fin | Primer campo / fin del campo |
| Ctrl+E / Ctrl+U / Ctrl+K | Erase EOF / Erase Input / Field Exit |
| Insert | Modo de inserción |
| Ctrl+F | Resaltar campos de entrada |
| Clic / rueda del ratón | Situar el cursor o pulsar un hotspot (`F3=Exit`, `PF8`, `ENTER`…) / campo siguiente o anterior |

Diferencias entre versiones:
- **Gráfica:** Mayús+Intro = nueva línea; Ctrl+C / Ctrl+V / Ctrl+A = copiar / pegar / seleccionar todo; Ctrl+S = guardar pantalla; Ctrl+N = nueva conexión; arrastrar el ratón = selección rectangular; botón derecho = menú Copiar / Pegar.
- **Terminal:** Ctrl+J (o Mayús+Intro en terminales con el protocolo kitty) = nueva línea; Ctrl+A / Alt+letra = menús; Ctrl+P = paleta de comandos; Ctrl+N = nueva conexión; Ctrl+O = copiar la pantalla (OSC 52, funciona por SSH y en tmux); Ctrl+S = guardar pantalla; Ctrl+\\ = enviar la pantalla a un comando; Ctrl+W = registro de tráfico; Ctrl+Z = shell; Ctrl+Q / Ctrl+C = salir; Mayús+arrastrar = seleccionar texto con el propio terminal.

## Archivos

| Qué | Windows | Linux |
|---|---|---|
| Perfiles y preferencias (compartidos entre ambas versiones) | `%APPDATA%\tn3270\settings.json` | `~/.config/tn3270/settings.json` |
| Macros (mismo formato que la versión C#/WPF) | `%APPDATA%\tn3270\macros\` | `~/.config/tn3270/macros/` |
| Registros de tráfico | `%APPDATA%\tn3270\logs\` | `~/.config/tn3270/logs/` |

## Diagnóstico

- **Registro de tráfico** (versión gráfica: Herramientas → Registrar tráfico; versión de terminal: Ctrl+W o `--trace`). Graba la negociación Telnet y cada registro 3270 en hexadecimal y decodificado: comando, WCC, `SBA(fila,columna)`, SF/SFE, IC y texto. Las contraseñas (campos no visibles) se enmascaran.
- **Pantalla mayor que el modelo:** si el host escribe fuera de 24×80 (habitual en Hercules), la pantalla crece automáticamente a 32×80 o 43×80 y la barra de estado indica qué modelo elegir en el perfil.
- **Bloqueo estricto:** desactivado de forma predeterminada. Escribir en una zona protegida solo muestra un aviso, sin bloquear el teclado. Actívelo para tener el comportamiento de un 3270 real (`X PROT` hasta Reset).

## Compilar desde el código fuente

Vea **[COMPILACAO-ES.md](COMPILACAO-ES.md)**. En resumen:

```bash
cargo test --workspace     # 67 pruebas (incluye un host TN3270E simulado y TLS)
cargo build --release      # target/release/tn3270[.exe] y tn3270-gui[.exe]
```

- **Windows:** `packaging\windows\build.ps1` genera el instalador y la versión portátil.
- **Linux:** `packaging/linux/build-packages.sh` genera los `.deb` y el `.tar.gz` (glibc 2.28+).

## Estructura

```text
crates/tn3270-core/   biblioteca compartida (sin interfaz)
  src/session.rs        Telnet, TN3270, TN3270E, TLS (rustls), hilo de E/S
  src/datastream.rs     comandos, órdenes, WSF, Query Reply, Read Modified/Buffer
  src/screen.rs         búfer, campos, edición y navegación
  src/snapshot.rs       copia inmutable para dibujar
  src/ebcdic.rs         9 páginas de códigos (tablas oficiales)
  src/hotspot.rs        PF/PA/ENTER/CLEAR/URLs pulsables
  src/ft.rs             IND$FILE (DFT)
  src/macros.rs         macros JSON (compatibles con la versión Windows)
  src/config.rs         perfiles y preferencias
  src/i18n.rs           traducciones (generado por tools/gen_i18n_rs.py)
  src/platform.rs       diferencias Windows/Linux/macOS (abrir URLs/carpetas, carpetas personales)
  tests/                flujo de datos, sesión en loopback, TLS
crates/tn3270-tui/    versión de terminal
crates/tn3270-gui/    versión gráfica
packaging/            .desktop, iconos, install.sh
  windows/              build.ps1, installer.iss (Inno Setup), tn3270.ico
  linux/                build-packages.sh
tools/                host simulado, generador de traducciones
```

## Limitaciones conocidas

- **IND$FILE:** solo el modo DFT (campos estructurados); el antiguo modo CUT (sin flujo de datos extendido) no está soportado.
- **Impresión:** la versión gráfica guarda la pantalla como texto (Ctrl+S), que se puede imprimir (`lp` en Linux, Bloc de notas en Windows). No hay impresión directa.
- Sin DBCS (páginas de códigos asiáticas), impresoras 3287 ni las funciones `BIND-IMAGE`/`SYSREQ` de TN3270E.
- En la versión de terminal, Mayús+F1–F12 depende de que el emulador de terminal envíe esas teclas. Como alternativa, también funcionan F13–F24.
