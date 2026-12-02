#!/bin/sh
# Instala os binários portáteis em ~/.local (ou em /usr/local com sudo: PREFIX=/usr/local).
set -e
PREFIX="${PREFIX:-$HOME/.local}"
HERE="$(cd "$(dirname "$0")" && pwd)"
install -Dm755 "$HERE/bin/tn3270"      "$PREFIX/bin/tn3270"
install -Dm755 "$HERE/bin/tn3270-gui"  "$PREFIX/bin/tn3270-gui"
install -Dm644 "$HERE/share/tn3270-gui.desktop" "$PREFIX/share/applications/tn3270-gui.desktop"
install -Dm644 "$HERE/share/tn3270-gui.svg"     "$PREFIX/share/icons/hicolor/scalable/apps/tn3270-gui.svg"
# Autocompletar e manual (opcionais)
[ -f "$HERE/share/tn3270.bash" ] && install -Dm644 "$HERE/share/tn3270.bash" "$PREFIX/share/bash-completion/completions/tn3270"
[ -f "$HERE/share/_tn3270" ] && install -Dm644 "$HERE/share/_tn3270" "$PREFIX/share/zsh/site-functions/_tn3270"
[ -f "$HERE/share/tn3270.fish" ] && install -Dm644 "$HERE/share/tn3270.fish" "$PREFIX/share/fish/vendor_completions.d/tn3270.fish"
[ -f "$HERE/share/tn3270.1.gz" ] && install -Dm644 "$HERE/share/tn3270.1.gz" "$PREFIX/share/man/man1/tn3270.1.gz"
echo "Instalado em $PREFIX/bin (tn3270, tn3270-gui)."
case ":$PATH:" in *":$PREFIX/bin:"*) ;; *) echo "Acrescente $PREFIX/bin ao PATH.";; esac
