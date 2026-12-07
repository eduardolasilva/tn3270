# TN3270 Terminal Emulator para Linux e Windows (Rust)

🌐 **Português** · [English](README-EN.md) · [Español](README-ES.md) · [Français](README-FR.md)

Emulador de terminal IBM 3270 (TN3270 / TN3270E com TLS) para **Linux e Windows 10/11**, escrito em Rust, em duas versões:

| Versão | Binário | Tecnologia |
|---|---|---|
| Terminal (modo texto) | `tn3270` | ratatui + crossterm |
| Gráfica | `tn3270-gui` | egui / eframe (Linux: OpenGL em X11/Wayland; Windows: Direct3D 12) |

As duas partilham o mesmo núcleo (`tn3270-core`): protocolo, fluxo de dados 3270, ecrã, EBCDIC, macros, perfis e traduções. É um port da versão Windows (C#/WPF 1.2.1), com as mesmas correções e o mesmo formato de macros JSON.

Projeto: [GitHub](https://github.com/eduardolasilva/tn3270) · [SourceForge](https://sourceforge.net/projects/tn3270/)

Interface em **Português (PT e BR), Inglês, Espanhol e Francês**. Por omissão usa o idioma do sistema (`LANG`).

## Instalação

> Procedimentos completos de compilação e instalação nos dois sistemas: **[COMPILACAO.md](COMPILACAO.md)**.

**Windows 10/11:** execute `TN3270-Setup-1.6.1.exe` (gerado por `packaging\windows\build.ps1`), ou extraia `tn3270-1.6.1-windows-x64.zip`.

**Debian / Ubuntu / Mint** (Debian 10+, Ubuntu 20.04+):

```bash
sudo apt install ./tn3270-tui_1.6.1-1_amd64.deb ./tn3270-gui_1.6.1-1_amd64.deb
```

**Outras distribuições** (Fedora, Arch, openSUSE… com glibc ≥ 2.28):

```bash
tar xzf tn3270-1.6.1-linux-x86_64.tar.gz
cd tn3270-1.6.1-linux-x86_64
./install.sh                          # instala em ~/.local
sudo PREFIX=/usr/local ./install.sh   # ou para todos os utilizadores
```

A versão gráfica precisa de OpenGL e das bibliotecas X11/Wayland habituais num ambiente de trabalho (Mesa, `libxkbcommon`). Em servidores sem ambiente gráfico, use a versão de terminal.

## Utilização

### Versão de terminal

```bash
tn3270                                      # abre a lista de ligações guardadas (ou o formulário de ligação)
tn3270 mvs.empresa.pt                       # porta 23
tn3270 10.102.22.104:3270 --model 3         # host:porta, modelo 3 (32×80)
tn3270 zos.empresa.pt --tls --lu TSO00001   # TLS (porta 992) com LU
tn3270 lab --tls --insecure                 # certificado autoassinado (testes)
tn3270 --profile Hercules                   # perfil guardado (partilhado com a versão gráfica)
tn3270 10.0.0.5 --save-profile Hercules     # gravar como perfil
tn3270 --list-profiles
tn3270 --profile Hercules --macro logon.json --trace /tmp/trace.log
```

Opções: `--model 2..5`, `--codepage 37|1140|284|1145|297|1147|500|1148|1047`, `--mono` (3278), `--no-tn3270e`, `--strict`, `--palette color|green|amber|white`, `--colors true|256|16|none`, `--ascii`, `--no-mouse`, `--lang pt-PT|pt-BR|en|es|fr`. Ver `tn3270 --help` ou `man tn3270`.

**Interface:**

- **Barra de menus** no topo (Ficheiro, Sessão, Teclas, Ver, Ferramentas, Ajuda): abre com **Ctrl+A**, **Alt+letra sublinhada** ou com o rato; dentro do menu ←→ ↑↓ Enter Esc.
- **Barra de atalhos** em baixo, ao estilo do `nano` (clicável): `^A Menu  ^P Comandos  ^L Clear  Esc Reset  ^Z Shell  ^G Ajuda  ^Q Sair`.
- **Sair:** Ctrl+Q ou Ctrl+C (pede confirmação se houver sessão; Enter/S confirma, N/Esc cancela) ou Ficheiro → Sair.
- **Paleta de comandos (Ctrl+P):** escreva parte do nome de qualquer ação (`pf3`, `clear`, `macro`, `ligar`…) e Enter. Prefixos especiais:
  - `|grep -n ERRO`, `|less`, `|lp`, `|xclip -sel c` — envia o texto do ecrã para um comando do shell;
  - `!ls -l ~/macros` — corre um comando no shell e volta;
  - `mvs.empresa.pt:23` — liga a esse host.
- **Shell (Ctrl+Z):** abre o `$SHELL` sem desligar a sessão; `exit` volta ao emulador (variáveis `TN3270_SHELL` e `TN3270_HOST` disponíveis).
- **Diálogos:** ligação (perfil, host, porta, LU, modelo, página de código, TLS…), ligações guardadas (Enter liga, E edita, Del apaga), teclado PF1–PF24/PA/Clear/Attn, macros, idioma.
- **Ajuda (Ctrl+G):** separadores Teclas, Menus e comandos, Linha de comandos e Sobre (com o dinossauro, o criador, Eduardo Silva, e as ligações do projeto; clicáveis com o rato).
- Cores adaptadas ao terminal (24 bits, 256, 16 ou `NO_COLOR`); na consola Linux (`TERM=linux`) usa só símbolos ASCII. Num terminal 80×24 o ecrã 3270 ocupa tudo e a linha de estado é omitida.

**Scripts (sem ecrã):**

```bash
tn3270 --profile Hercules --batch                                # imprime o primeiro ecrã
tn3270 host --batch --macro logon.json --wait-text READY --timeout 60 > ecra.txt
tn3270 host --batch | grep -i erro
```

Códigos de saída: 0 ok · 1 falha de ligação · 2 erro de utilização · 3 tempo esgotado · 4 a macro falhou.

**Autocompletar e manual** (já incluídos no `.deb` e no `.tar.gz`):

```bash
tn3270 --completions bash > ~/.local/share/bash-completion/completions/tn3270   # também zsh, fish, powershell
tn3270 --man | man -l -
```

### Versão gráfica

```bash
tn3270-gui                 # abre o diálogo de ligação
tn3270-gui Hercules        # liga ao perfil "Hercules"
tn3270-gui 10.0.0.5:3270   # liga diretamente
```

Menus ao estilo do Mocha TN3270:
- **Ficheiro:** nova ligação, ligações recentes, desligar, guardar ecrã como texto, sair.
- **Editar:** copiar, anexar, colar, selecionar tudo.
- **Ver:** barras de ferramentas e de teclas PF, cruz, hotspots, realce de campos, cores, tamanho da letra, idioma.
- **Ferramentas:** transferência de ficheiros (enviar/receber, IND$FILE), macros (gravar, parar, executar), bloqueio estrito do teclado, registo de tráfego, configuração (exportar, importar, repor).
- **Ajuda:** mapa de teclado, sobre (criador e ligações do projeto).
- **Botão direito do rato** sobre o ecrã: Copiar (a seleção, ou o ecrã inteiro), Anexar, Colar (no campo onde clicou) e Selecionar tudo.

## Transferência de ficheiros (IND$FILE)

Menu **Ferramentas → Transferência de ficheiros** (nas duas versões):
- **Enviar ficheiro para o mainframe IBM…** (`IND$FILE PUT`)
- **Receber ficheiro do mainframe IBM…** (`IND$FILE GET`)

Funciona como no PCOMM, x3270 ou Extra!: o emulador escreve o comando `IND$FILE` na linha de comandos do host e prime ENTER; o programa IND$FILE do host troca os dados com o terminal por campos estruturados (protocolo **DFT**, Write Structured Field `0xD0`).

1. No host, vá para uma linha de comandos: **TSO READY**, **ISPF opção 6** ou **CMS Ready** (no CICS, a transação IND$FILE).
2. Escolha o ficheiro local e o ficheiro no host: TSO `'USER.DADOS'` ou `JCL(MEMBRO)`; CMS `NOME TIPO A`; CICS `NOME`. No TSO, um nome **sem plicas** recebe o prefixo do utilizador (`INEFE07.FONTES` passa a `INEFE07.INEFE07.FONTES`) — use plicas para o nome completo. Numa biblioteca (PDS) indique o membro: `'INEFE07.FONTES(PGM107)'`. Numa linha `Option ===>`/`Command ===>` do ISPF o emulador acrescenta `TSO ` ao comando automaticamente.
3. Modo **Texto** (ASCII com fins de linha CR/LF; por omissão converte com a página de código da sessão, para os acentos ficarem certos, e o ficheiro local fica em UTF-8) ou **Binário** (sem conversão).
4. No envio para TSO/CMS pode definir o novo data set: RECFM, LRECL, BLKSIZE e espaço (pistas, cilindros ou blocos). O comando gerado aparece antes de transferir.

Durante a transferência vê-se o progresso e pode cancelar (Esc na versão de terminal). No fim aparece a mensagem do host (`TRANS03 File transfer complete` = sucesso).

Na versão de terminal, Tab no campo do ficheiro local completa o caminho como no bash. Também se transfere sem ecrã, a partir de scripts:

```bash
tn3270 -P Hercules --put prog.cbl "'IBMUSER.COBOL(PROG)'"
tn3270 -P Hercules --get "'IBMUSER.JCL(TESTE)'" teste.jcl --replace
tn3270 -P Hercules --put dados.bin "'IBMUSER.BIN'" --binary --ft-options "RECFM(U)"
```

Requisitos: o host tem de pedir a *Query Reply* ao terminal (o emulador anuncia o suporte DFT/DDM; o modo CUT antigo não é suportado). O tamanho do bloco DFT (4096 por omissão) muda-se no diálogo da versão gráfica e aplica-se na ligação seguinte.

## Mapa de teclado

| Tecla | Função 3270 |
|---|---|
| Enter | ENTER |
| F1–F12 / Shift+F1–F12 | PF1–PF12 / PF13–PF24 |
| Page Up / Page Down | PF7 / PF8 |
| Alt+1 / Alt+2 / Alt+3 | PA1 / PA2 / PA3 |
| Ctrl+L (ou Pause na versão gráfica) | CLEAR |
| AltGr+tecla | Caracteres como `@ € [ ] { }` (também no Windows, onde o AltGr chega como Ctrl+Alt) |
| Esc ou Ctrl+R | RESET |
| Ctrl+T / Ctrl+Y | ATTN / SYSREQ |
| Tab / Shift+Tab | Campo seguinte / anterior |
| Home / End | Primeiro campo / fim do campo |
| Ctrl+E / Ctrl+U / Ctrl+K | Erase EOF / Erase Input / Field Exit |
| Insert | Modo de inserção |
| Ctrl+F | Realçar campos de entrada |
| Clique / roda do rato | Posicionar cursor ou hotspot (`F3=Exit`, `PF8`, `ENTER`…) / campo seguinte ou anterior |

Diferenças entre versões:
- **Gráfica:** Shift+Enter = nova linha; Ctrl+C / Ctrl+V / Ctrl+A = copiar / colar / selecionar tudo; Ctrl+S = guardar ecrã; Ctrl+N = nova ligação; arrastar o rato = seleção retangular; botão direito = menu Copiar / Colar.
- **Terminal:** Ctrl+J (ou Shift+Enter em terminais com protocolo kitty) = nova linha; Ctrl+A / Alt+letra = menus; Ctrl+P = paleta de comandos; Ctrl+N = nova ligação; Ctrl+O = copiar o ecrã (OSC 52, funciona por SSH e no tmux); Ctrl+S = guardar ecrã; Ctrl+\\ = enviar o ecrã para um comando; Ctrl+W = registo de tráfego; Ctrl+Z = shell; Ctrl+Q / Ctrl+C = sair; Shift+arrastar = selecionar texto com o próprio terminal.

## Ficheiros

| O quê | Windows | Linux |
|---|---|---|
| Perfis e preferências (partilhados entre as duas versões) | `%APPDATA%\tn3270\settings.json` | `~/.config/tn3270/settings.json` |
| Macros (mesmo formato da versão C#/WPF) | `%APPDATA%\tn3270\macros\` | `~/.config/tn3270/macros/` |
| Registos de tráfego | `%APPDATA%\tn3270\logs\` | `~/.config/tn3270/logs/` |

## Diagnóstico

- **Registo de tráfego** (versão gráfica: Ferramentas → Registar tráfego; versão de terminal: Ctrl+W ou `--trace`). Grava a negociação Telnet e cada registo 3270 em hexadecimal e descodificado: comando, WCC, `SBA(linha,coluna)`, SF/SFE, IC e texto. As passwords (campos não visíveis) são mascaradas.
- **Ecrã maior do que o modelo:** se o host escrever fora dos 24×80 (comum no Hercules), o ecrã cresce automaticamente para 32×80 ou 43×80 e a barra de estado indica que modelo escolher no perfil.
- **Bloqueio estrito:** desligado por omissão. Escrever numa zona protegida só emite um aviso, sem bloquear o teclado. Ligue-o para ter o comportamento do 3270 real (`X PROT` até Reset).

## Compilar a partir do código

Ver **[COMPILACAO.md](COMPILACAO.md)**. Em resumo:

```bash
cargo test --workspace     # 67 testes (inclui host TN3270E simulado e TLS)
cargo build --release      # target/release/tn3270[.exe] e tn3270-gui[.exe]
```

- **Windows:** `packaging\windows\build.ps1` gera o instalador e a versão portátil.
- **Linux:** `packaging/linux/build-packages.sh` gera os `.deb` e o `.tar.gz` (glibc 2.28+).

## Estrutura

```text
crates/tn3270-core/   biblioteca partilhada (sem UI)
  src/session.rs        Telnet, TN3270, TN3270E, TLS (rustls), thread de I/O
  src/datastream.rs     comandos, ordens, WSF, Query Reply, Read Modified/Buffer
  src/screen.rs         buffer, campos, edição e navegação
  src/snapshot.rs       cópia imutável para desenho
  src/ebcdic.rs         9 páginas de código (tabelas oficiais)
  src/hotspot.rs        PF/PA/ENTER/CLEAR/URLs clicáveis
  src/ft.rs             IND$FILE (DFT)
  src/macros.rs         macros JSON (compatíveis com a versão Windows)
  src/config.rs         perfis e preferências
  src/i18n.rs           traduções (gerado por tools/gen_i18n_rs.py)
  src/platform.rs       diferenças Windows/Linux/macOS (abrir URLs/pastas, pastas pessoais)
  tests/                fluxo de dados, sessão em loopback, TLS
crates/tn3270-tui/    versão de terminal
crates/tn3270-gui/    versão gráfica
packaging/            .desktop, ícones, install.sh
  windows/              build.ps1, installer.iss (Inno Setup), tn3270.ico
  linux/                build-packages.sh
tools/                host simulado, gerador de traduções
```

## Limitações conhecidas

- **IND$FILE:** só o modo DFT (campos estruturados); o modo CUT antigo (sem fluxo de dados estendido) não é suportado.
- **Impressão:** a versão gráfica guarda o ecrã como texto (Ctrl+S), que pode ser impresso (`lp` no Linux, Bloco de Notas no Windows). Não há impressão direta.
- Sem DBCS (páginas de código asiáticas), impressoras 3287 nem as funções `BIND-IMAGE`/`SYSREQ` do TN3270E.
- Na versão de terminal, Shift+F1–F12 depende de o emulador de terminal enviar essas teclas. Em alternativa, F13–F24 também funcionam.
