# Émulateur de terminal TN3270 pour Linux et Windows (Rust)

🌐 [Português](README.md) · [English](README-EN.md) · [Español](README-ES.md) · **Français**

Émulateur de terminal IBM 3270 (TN3270 / TN3270E avec TLS) pour **Linux et Windows 10/11**, écrit en Rust, en deux versions :

| Version | Binaire | Technologie |
|---|---|---|
| Terminal (mode texte) | `tn3270` | ratatui + crossterm |
| Graphique | `tn3270-gui` | egui / eframe (Linux : OpenGL sous X11/Wayland ; Windows : Direct3D 12) |

Les deux partagent le même noyau (`tn3270-core`) : protocole, flux de données 3270, écran, EBCDIC, macros, profils et traductions. C'est un portage de la version Windows (C#/WPF 1.2.1), avec les mêmes corrections et le même format de macros JSON.

Projet : [GitHub](https://github.com/eduardolasilva/tn3270) · [SourceForge](https://sourceforge.net/projects/tn3270/)

Interface en **portugais (PT et BR), anglais, espagnol et français**. Par défaut, la langue du système (`LANG`) est utilisée.

## Installation

> Instructions complètes de compilation et d'installation pour les deux systèmes : **[COMPILACAO-FR.md](COMPILACAO-FR.md)**.

**Windows 10/11 :** lancez `TN3270-Setup-1.6.1.exe` (généré par `packaging\windows\build.ps1`), ou décompressez `tn3270-1.6.1-windows-x64.zip`.

**Debian / Ubuntu / Mint** (Debian 10+, Ubuntu 20.04+) :

```bash
sudo apt install ./tn3270-tui_1.6.1-1_amd64.deb ./tn3270-gui_1.6.1-1_amd64.deb
```

**Autres distributions** (Fedora, Arch, openSUSE… avec glibc ≥ 2.28) :

```bash
tar xzf tn3270-1.6.1-linux-x86_64.tar.gz
cd tn3270-1.6.1-linux-x86_64
./install.sh                          # installe dans ~/.local
sudo PREFIX=/usr/local ./install.sh   # ou pour tous les utilisateurs
```

La version graphique a besoin d'OpenGL et des bibliothèques X11/Wayland présentes sur tout environnement de bureau (Mesa, `libxkbcommon`). Sur les serveurs sans environnement graphique, utilisez la version terminal.

## Utilisation

### Version terminal

```bash
tn3270                                      # ouvre la liste des connexions enregistrées (ou le formulaire de connexion)
tn3270 mvs.exemple.fr                       # port 23
tn3270 10.102.22.104:3270 --model 3         # hôte:port, modèle 3 (32×80)
tn3270 zos.exemple.fr --tls --lu TSO00001   # TLS (port 992) avec une LU
tn3270 lab --tls --insecure                 # certificat autosigné (tests)
tn3270 --profile Hercules                   # profil enregistré (partagé avec la version graphique)
tn3270 10.0.0.5 --save-profile Hercules     # enregistrer comme profil
tn3270 --list-profiles
tn3270 --profile Hercules --macro logon.json --trace /tmp/trace.log
```

Options : `--model 2..5`, `--codepage 37|1140|284|1145|297|1147|500|1148|1047`, `--mono` (3278), `--no-tn3270e`, `--strict`, `--palette color|green|amber|white`, `--colors true|256|16|none`, `--ascii`, `--no-mouse`, `--lang pt-PT|pt-BR|en|es|fr`. Voir `tn3270 --help` ou `man tn3270`.

**Interface :**

- **Barre de menus** en haut (Fichier, Session, Touches, Affichage, Outils, Aide) : s'ouvre avec **Ctrl+A**, **Alt+lettre soulignée** ou la souris ; dans un menu, utilisez ←→ ↑↓ Entrée Échap.
- **Barre de raccourcis** en bas, à la manière de `nano` (cliquable) : `^A Menu  ^P Commandes  ^L Clear  Esc Reset  ^Z Shell  ^G Aide  ^Q Quitter`.
- **Quitter :** Ctrl+Q ou Ctrl+C (demande confirmation si une session est active ; Entrée/O confirme, N/Échap annule) ou Fichier → Quitter.
- **Palette de commandes (Ctrl+P) :** tapez une partie du nom de n'importe quelle action (`pf3`, `clear`, `macro`, `connexion`…) puis Entrée. Préfixes spéciaux :
  - `|grep -n ERREUR`, `|less`, `|lp`, `|xclip -sel c` — envoie le texte de l'écran à une commande shell ;
  - `!ls -l ~/macros` — exécute une commande dans le shell puis revient ;
  - `mvs.exemple.fr:23` — se connecte à cet hôte.
- **Shell (Ctrl+Z) :** ouvre `$SHELL` sans fermer la session ; `exit` revient à l'émulateur (les variables `TN3270_SHELL` et `TN3270_HOST` sont disponibles).
- **Boîtes de dialogue :** connexion (profil, hôte, port, LU, modèle, page de codes, TLS…), connexions enregistrées (Entrée connecte, E modifie, Suppr supprime), pavé PF1–PF24/PA/Clear/Attn, macros, langue.
- **Aide (Ctrl+G) :** onglets Touches, Menus et commandes, Ligne de commande et À propos (avec le dinosaure, l'auteur, Eduardo Silva, et les liens du projet, cliquables à la souris).
- Couleurs adaptées au terminal (24 bits, 256, 16 ou `NO_COLOR`) ; sur la console Linux (`TERM=linux`), seuls des symboles ASCII sont utilisés. Dans un terminal 80×24, l'écran 3270 occupe toute la fenêtre et la ligne d'état est masquée.

**Scripts (sans écran) :**

```bash
tn3270 --profile Hercules --batch                                # affiche le premier écran
tn3270 hote --batch --macro logon.json --wait-text READY --timeout 60 > ecran.txt
tn3270 hote --batch | grep -i erreur
```

Codes de sortie : 0 ok · 1 échec de connexion · 2 erreur d'utilisation · 3 délai dépassé · 4 échec de la macro.

**Complétion et page de manuel** (déjà incluses dans le `.deb` et le `.tar.gz`) :

```bash
tn3270 --completions bash > ~/.local/share/bash-completion/completions/tn3270   # aussi zsh, fish, powershell
tn3270 --man | man -l -
```

### Version graphique

```bash
tn3270-gui                 # ouvre la boîte de connexion
tn3270-gui Hercules        # se connecte au profil « Hercules »
tn3270-gui 10.0.0.5:3270   # se connecte directement
```

Menus dans le style de Mocha TN3270 :
- **Fichier :** nouvelle connexion, connexions récentes, déconnecter, enregistrer l'écran en texte, quitter.
- **Édition :** copier, ajouter, coller, tout sélectionner.
- **Affichage :** barres d'outils et de touches PF, réticule, zones cliquables (hotspots), mise en évidence des champs, couleurs, taille de police, langue.
- **Outils :** transfert de fichiers (envoyer/recevoir, IND$FILE), macros (enregistrer, arrêter, exécuter), verrouillage strict du clavier, journal du trafic, configuration (exporter, importer, réinitialiser).
- **Aide :** plan du clavier, à propos (auteur et liens du projet).
- **Bouton droit de la souris** sur l'écran : Copier (la sélection, ou tout l'écran), Ajouter, Coller (dans le champ cliqué) et Tout sélectionner.

## Transfert de fichiers (IND$FILE)

Menu **Outils → Transfert de fichiers** (dans les deux versions) :
- **Envoyer un fichier vers le mainframe IBM…** (`IND$FILE PUT`)
- **Recevoir un fichier du mainframe IBM…** (`IND$FILE GET`)

Le fonctionnement est celui de PCOMM, x3270 ou Extra! : l'émulateur tape la commande `IND$FILE` sur la ligne de commande de l'hôte et appuie sur ENTER ; le programme IND$FILE de l'hôte échange ensuite les données avec le terminal au moyen de champs structurés (protocole **DFT**, Write Structured Field `0xD0`).

1. Sur l'hôte, allez sur une ligne de commande : **TSO READY**, **option 6 d'ISPF** ou **CMS Ready** (sous CICS, la transaction IND$FILE).
2. Choisissez le fichier local et le fichier sur l'hôte : TSO `'USER.DONNEES'` ou `JCL(MEMBRE)` ; CMS `NOM TYPE A` ; CICS `NOM`. Sous TSO, un nom **sans apostrophes** reçoit le préfixe de l'utilisateur (`INEFE07.SOURCES` devient `INEFE07.INEFE07.SOURCES`) : utilisez des apostrophes pour le nom complet. Pour une bibliothèque (PDS), indiquez le membre : `'INEFE07.SOURCES(PGM107)'`. Sur une ligne `Option ===>`/`Command ===>` d'ISPF, l'émulateur ajoute automatiquement `TSO ` à la commande.
3. Mode **Texte** (ASCII avec fins de ligne CR/LF ; par défaut, la conversion utilise la page de codes de la session pour que les accents soient corrects, et le fichier local est en UTF-8) ou **Binaire** (sans conversion).
4. Lors d'un envoi vers TSO/CMS, vous pouvez définir le nouveau data set : RECFM, LRECL, BLKSIZE et espace (pistes, cylindres ou blocs). La commande générée s'affiche avant le transfert.

La progression s'affiche pendant le transfert, qui peut être annulé (Échap dans la version terminal). À la fin, le message de l'hôte s'affiche (`TRANS03 File transfer complete` = succès).

Dans la version terminal, Tab dans le champ du fichier local complète le chemin comme dans bash. Les transferts peuvent aussi se faire sans écran, depuis des scripts :

```bash
tn3270 -P Hercules --put prog.cbl "'IBMUSER.COBOL(PROG)'"
tn3270 -P Hercules --get "'IBMUSER.JCL(TEST)'" test.jcl --replace
tn3270 -P Hercules --put donnees.bin "'IBMUSER.BIN'" --binary --ft-options "RECFM(U)"
```

Prérequis : l'hôte doit demander la *Query Reply* au terminal (l'émulateur annonce la prise en charge DFT/DDM ; l'ancien mode CUT n'est pas pris en charge). La taille du bloc DFT (4096 par défaut) se modifie dans la boîte de dialogue de la version graphique et s'applique à la connexion suivante.

## Plan du clavier

| Touche | Fonction 3270 |
|---|---|
| Entrée | ENTER |
| F1–F12 / Maj+F1–F12 | PF1–PF12 / PF13–PF24 |
| Page préc. / Page suiv. | PF7 / PF8 |
| Alt+1 / Alt+2 / Alt+3 | PA1 / PA2 / PA3 |
| Ctrl+L (ou Pause dans la version graphique) | CLEAR |
| AltGr+touche | Caractères comme `@ € [ ] { }` (aussi sous Windows, où AltGr arrive comme Ctrl+Alt) |
| Échap ou Ctrl+R | RESET |
| Ctrl+T / Ctrl+Y | ATTN / SYSREQ |
| Tab / Maj+Tab | Champ suivant / précédent |
| Début / Fin | Premier champ / fin du champ |
| Ctrl+E / Ctrl+U / Ctrl+K | Erase EOF / Erase Input / Field Exit |
| Inser | Mode insertion |
| Ctrl+F | Mettre en évidence les champs de saisie |
| Clic / molette de la souris | Placer le curseur ou cliquer sur une zone (`F3=Exit`, `PF8`, `ENTER`…) / champ suivant ou précédent |

Différences entre les versions :
- **Graphique :** Maj+Entrée = nouvelle ligne ; Ctrl+C / Ctrl+V / Ctrl+A = copier / coller / tout sélectionner ; Ctrl+S = enregistrer l'écran ; Ctrl+N = nouvelle connexion ; glisser la souris = sélection rectangulaire ; bouton droit = menu Copier / Coller.
- **Terminal :** Ctrl+J (ou Maj+Entrée sur les terminaux avec le protocole clavier kitty) = nouvelle ligne ; Ctrl+A / Alt+lettre = menus ; Ctrl+P = palette de commandes ; Ctrl+N = nouvelle connexion ; Ctrl+O = copier l'écran (OSC 52, fonctionne via SSH et dans tmux) ; Ctrl+S = enregistrer l'écran ; Ctrl+\\ = envoyer l'écran à une commande ; Ctrl+W = journal du trafic ; Ctrl+Z = shell ; Ctrl+Q / Ctrl+C = quitter ; Maj+glisser = sélectionner du texte avec le terminal lui-même.

## Fichiers

| Quoi | Windows | Linux |
|---|---|---|
| Profils et préférences (partagés entre les deux versions) | `%APPDATA%\tn3270\settings.json` | `~/.config/tn3270/settings.json` |
| Macros (même format que la version C#/WPF) | `%APPDATA%\tn3270\macros\` | `~/.config/tn3270/macros/` |
| Journaux du trafic | `%APPDATA%\tn3270\logs\` | `~/.config/tn3270/logs/` |

## Diagnostic

- **Journal du trafic** (version graphique : Outils → Journaliser le trafic ; version terminal : Ctrl+W ou `--trace`). Enregistre la négociation Telnet et chaque enregistrement 3270 en hexadécimal et décodé : commande, WCC, `SBA(ligne,colonne)`, SF/SFE, IC et texte. Les mots de passe (champs non affichés) sont masqués.
- **Écran plus grand que le modèle :** si l'hôte écrit hors de 24×80 (fréquent avec Hercules), l'écran passe automatiquement à 32×80 ou 43×80 et la barre d'état indique quel modèle choisir dans le profil.
- **Verrouillage strict :** désactivé par défaut. Taper dans une zone protégée affiche seulement un avertissement, sans verrouiller le clavier. Activez-le pour retrouver le comportement d'un vrai 3270 (`X PROT` jusqu'à Reset).

## Compiler depuis les sources

Voir **[COMPILACAO-FR.md](COMPILACAO-FR.md)**. En résumé :

```bash
cargo test --workspace     # 67 tests (dont un hôte TN3270E simulé et TLS)
cargo build --release      # target/release/tn3270[.exe] et tn3270-gui[.exe]
```

- **Windows :** `packaging\windows\build.ps1` génère l'installateur et la version portable.
- **Linux :** `packaging/linux/build-packages.sh` génère les `.deb` et le `.tar.gz` (glibc 2.28+).

## Structure

```text
crates/tn3270-core/   bibliothèque partagée (sans interface)
  src/session.rs        Telnet, TN3270, TN3270E, TLS (rustls), thread d'E/S
  src/datastream.rs     commandes, ordres, WSF, Query Reply, Read Modified/Buffer
  src/screen.rs         tampon, champs, édition et navigation
  src/snapshot.rs       copie immuable pour l'affichage
  src/ebcdic.rs         9 pages de codes (tables officielles)
  src/hotspot.rs        PF/PA/ENTER/CLEAR/URL cliquables
  src/ft.rs             IND$FILE (DFT)
  src/macros.rs         macros JSON (compatibles avec la version Windows)
  src/config.rs         profils et préférences
  src/i18n.rs           traductions (généré par tools/gen_i18n_rs.py)
  src/platform.rs       différences Windows/Linux/macOS (ouvrir URL/dossiers, dossiers personnels)
  tests/                flux de données, session en boucle locale, TLS
crates/tn3270-tui/    version terminal
crates/tn3270-gui/    version graphique
packaging/            .desktop, icônes, install.sh
  windows/              build.ps1, installer.iss (Inno Setup), tn3270.ico
  linux/                build-packages.sh
tools/                hôte simulé, générateur de traductions
```

## Limitations connues

- **IND$FILE :** mode DFT (champs structurés) uniquement ; l'ancien mode CUT (sans flux de données étendu) n'est pas pris en charge.
- **Impression :** la version graphique enregistre l'écran en texte (Ctrl+S), qui peut ensuite être imprimé (`lp` sous Linux, Bloc-notes sous Windows). Il n'y a pas d'impression directe.
- Pas de DBCS (pages de codes asiatiques), d'imprimantes 3287 ni des fonctions `BIND-IMAGE`/`SYSREQ` de TN3270E.
- Dans la version terminal, Maj+F1–F12 dépend de l'envoi de ces touches par l'émulateur de terminal. F13–F24 fonctionnent aussi comme alternative.
