# Compilation et installation – Windows et Linux

🌐 [Português](COMPILACAO.md) · [English](COMPILACAO-EN.md) · [Español](COMPILACAO-ES.md) · **Français**

Le même code source produit, sur chaque système, deux programmes :

| Programme | Windows | Linux |
|---|---|---|
| Version graphique | `tn3270-gui.exe` | `tn3270-gui` |
| Version terminal | `tn3270.exe` | `tn3270` |

---

## Windows 10 / 11

### 1. Prérequis (une seule fois)

Dans PowerShell :

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
winget install JRSoftware.InnoSetup          # uniquement pour générer l'installateur
```

- **Build Tools avec « Développement Desktop en C++ »** : fournit le compilateur MSVC et le Windows SDK. Ils sont nécessaires pour la bibliothèque TLS (`ring`) et pour intégrer l'icône dans le `.exe`.
- **Rustup** : installe Rust avec la cible `x86_64-pc-windows-msvc`.

Fermez et rouvrez PowerShell, puis vérifiez :

```powershell
rustc --version     # 1.85 ou ultérieur
cargo --version
```

### 2. Compiler et tester

Dans le dossier du projet (là où se trouve `Cargo.toml`) :

```powershell
cd C:\chemin\vers\tn3270-rs
cargo test --workspace
cargo build --release
```

Les exécutables se trouvent dans `target\release\tn3270-gui.exe` et `target\release\tn3270.exe`. Pour les essayer sans les installer :

```powershell
.\target\release\tn3270-gui.exe
.\target\release\tn3270.exe 10.102.22.104:3270 --model 3
```

La version terminal fonctionne dans Windows Terminal (recommandé) et dans la console classique.

### 3. Générer l'installateur (recommandé)

Une seule commande exécute les tests, compile, crée la version portable `.zip` et génère l'installateur. Inno Setup est trouvé automatiquement, quel que soit son emplacement :

```powershell
powershell -ExecutionPolicy Bypass -File .\packaging\windows\build.ps1
```

Résultat dans `dist\windows\` :

| Fichier | Usage |
|---|---|
| `TN3270-Setup-1.6.1.exe` | Installateur (portugais, anglais, espagnol, français) |
| `tn3270-1.6.1-windows-x64.zip` | Version portable, sans installation |
| `x64\` | Exécutables seuls |

Options : `-SkipTests`, `-NoInstaller`, `-Arm64` (voir ci-dessous).

L'installateur :
- Par défaut, installe uniquement pour l'utilisateur actuel, sans demander les droits d'administrateur. Vous pouvez choisir « tous les utilisateurs ».
- Crée des raccourcis dans le menu Démarrer pour la version graphique et pour la console.
- Avec l'option « PATH », vous pouvez taper `tn3270` dans n'importe quel terminal.

### 4. Installer

- **Avec l'installateur :** lancez `TN3270-Setup-1.6.1.exe`.
- **Version portable :** décompressez le `.zip` dans un dossier et lancez `tn3270-gui.exe`.

### 5. Facultatif

- **ARM64** (Surface Pro X, Snapdragon) : nécessite Clang (`winget install LLVM.LLVM`) à cause de la bibliothèque `ring`. Ensuite :
  ```powershell
  rustup target add aarch64-pc-windows-msvc
  .\packaging\windows\build.ps1 -Arm64
  ```
  Sans cette étape, l'installateur x64 fonctionne aussi sous Windows 11 ARM grâce à l'émulation.
- **Signature numérique** (évite l'avertissement SmartScreen) : signez les `.exe` de `dist\windows\x64\` avant de générer l'installateur, puis l'installateur lui-même :
  ```powershell
  signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\windows\x64\*.exe
  .\packaging\windows\build.ps1 -SkipTests
  signtool sign /fd SHA256 /a /tr http://timestamp.digicert.com /td SHA256 dist\windows\TN3270-Setup-1.6.1.exe
  ```
- **Version terminal sous Windows :** utilisez **Windows Terminal** (couleurs 24 bits, souris et Alt+lettre pour les menus). Ctrl+Z ouvre `cmd.exe` (ou `%COMSPEC%`) ; `exit` revient à l'émulateur. Complétion dans PowerShell :
  ```powershell
  tn3270 --completions powershell | Out-String | Invoke-Expression   # ajoutez-la à $PROFILE pour la rendre permanente
  ```
- **Moteur de rendu :** sous Windows, la version graphique utilise Direct3D 12, qui fonctionne dans les machines virtuelles et les sessions RDP sans OpenGL. Pour forcer OpenGL : `set TN3270_RENDERER=glow`.

### Problèmes courants sous Windows

| Symptôme | Solution |
|---|---|
| `link.exe not found` ou erreur à la compilation de `ring` | La charge de travail C++ des Build Tools est absente (étape 1) |
| `cargo` n'est pas reconnu | Fermez et rouvrez PowerShell après l'installation de Rustup |
| Avertissement « Windows resources not embedded » | Le Windows SDK est absent. Le programme fonctionne, mais sans icône dans le `.exe` |
| Le pare-feu pose une question sur `session-*.exe` pendant `cargo test` | Ce sont les tests réseau en boucle locale (127.0.0.1) ; vous pouvez refuser |
| Script bloqué par la stratégie d'exécution | Utilisez `powershell -ExecutionPolicy Bypass -File ...` comme indiqué |

---

## Linux

### 1. Prérequis (une seule fois)

Un compilateur C et Rust (via rustup) :

```bash
# Debian / Ubuntu / Mint
sudo apt install build-essential curl
# Fedora / RHEL
sudo dnf install gcc curl
# Arch
sudo pacman -S base-devel curl

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustc --version     # 1.85 ou ultérieur
```

Pour lancer la version graphique, il faut un environnement de bureau (X11 ou Wayland) avec OpenGL (Mesa). Toute installation de bureau les fournit déjà.

### 2. Compiler et tester

```bash
cd tn3270-rs
cargo test --workspace
cargo build --release
./target/release/tn3270-gui
./target/release/tn3270 10.102.22.104:3270 --model 3
```

### 3. Installer

**Depuis les sources (toute distribution) :**

```bash
cargo install --path crates/tn3270-tui      # installe ~/.cargo/bin/tn3270
cargo install --path crates/tn3270-gui      # installe ~/.cargo/bin/tn3270-gui
```

Pour l'afficher dans le menu des applications :

```bash
install -Dm644 packaging/tn3270-gui.desktop ~/.local/share/applications/tn3270-gui.desktop
install -Dm644 packaging/tn3270-gui.svg ~/.local/share/icons/hicolor/scalable/apps/tn3270-gui.svg
```

**Avec les paquets déjà générés :**

```bash
# Debian / Ubuntu / Mint (Debian 10+, Ubuntu 20.04+)
sudo apt install ./tn3270-tui_1.6.1-1_amd64.deb ./tn3270-gui_1.6.1-1_amd64.deb

# Autres distributions (glibc 2.28+) : Fedora, RHEL 8+, Arch, openSUSE
tar xzf tn3270-1.6.1-linux-x86_64.tar.gz
cd tn3270-1.6.1-linux-x86_64 && ./install.sh     # ou : sudo PREFIX=/usr/local ./install.sh
```

Les paquets installent aussi la complétion (bash, zsh, fish) et la page de manuel : `man tn3270`. Ouvrez un nouveau terminal et essayez `tn3270 --<Tab><Tab>`.

Si vous avez installé avec `cargo install`, générez-les à la main :

```bash
mkdir -p ~/.local/share/bash-completion/completions ~/.local/share/man/man1
tn3270 --completions bash > ~/.local/share/bash-completion/completions/tn3270
tn3270 --man | gzip > ~/.local/share/man/man1/tn3270.1.gz
```

### 4. Générer les paquets (.deb et .tar.gz)

Les binaires compilés de la manière habituelle exigent la glibc de la machine sur laquelle ils sont générés. Le script suivant produit des binaires pour glibc 2.28 ou ultérieure, les paquets `.deb` et le `.tar.gz` portable :

```bash
pip install ziglang                      # une seule fois
cargo install cargo-zigbuild cargo-deb   # une seule fois
./packaging/linux/build-packages.sh      # résultat dans dist/linux/
ARCH=aarch64 ./packaging/linux/build-packages.sh   # ARM64 (après : rustup target add aarch64-unknown-linux-gnu)
```

---

## Tester sans mainframe

Sur les deux systèmes, avec Python 3 :

```bash
python tools/fakehost.py 3270          # écran de type ISPF en 24×80
python tools/fakehost.py 3270 --big    # simule Hercules écrivant en 32×80
```

Dans une autre fenêtre : `tn3270 127.0.0.1:3270` ou `tn3270-gui 127.0.0.1:3270`.

L'hôte simulé répond aussi à `IND$FILE` (TSO) : tapez sur la ligne `Option ===>` ou utilisez **Outils → Transfert de fichiers**. Le data set `'EDUARDO.JCL(HELLO)'` est prêt à être reçu ; ce que vous envoyez est conservé tant que l'hôte simulé fonctionne.

```bash
tn3270 127.0.0.1:3270 --get "'EDUARDO.JCL(HELLO)'" hello.jcl
```

## Emplacement de la configuration

| | Windows | Linux |
|---|---|---|
| Profils et préférences | `%APPDATA%\tn3270\settings.json` | `~/.config/tn3270/settings.json` |
| Macros | `%APPDATA%\tn3270\macros\` | `~/.config/tn3270/macros/` |
| Journaux du trafic | `%APPDATA%\tn3270\logs\` | `~/.config/tn3270/logs/` |
| Écrans enregistrés | Documents | `~/Documents` (ou `~`) |

Le fichier de configuration est identique sur les deux systèmes : vous pouvez l'exporter (Outils → Configuration → Exporter…) sur l'un et l'importer sur l'autre. Les macros JSON sont aussi compatibles entre Windows, Linux et la version C#/WPF.
