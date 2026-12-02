#!/usr/bin/env bash
# Gera binários compatíveis com glibc >= 2.28, pacotes .deb e um .tar.gz portátil.
# Requisitos (uma vez): pip install ziglang && cargo install cargo-zigbuild cargo-deb
set -euo pipefail
cd "$(dirname "$0")/../.."
ARCH="${ARCH:-x86_64}"                      # ou aarch64 (requer: rustup target add aarch64-unknown-linux-gnu)
TARGET="$ARCH-unknown-linux-gnu"
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)

cargo test --workspace
cargo zigbuild --release --target "$TARGET.2.28" -p tn3270-tui -p tn3270-gui

# Autocompletar (bash/zsh/fish) e página de manual, gerados pelo próprio binário
GEN="target/$TARGET/release/generated"
mkdir -p "$GEN"
BIN="target/$TARGET/release/tn3270"
if [ "$ARCH" = "$(uname -m)" ]; then
  "$BIN" --completions bash > "$GEN/tn3270.bash"
  "$BIN" --completions zsh  > "$GEN/_tn3270"
  "$BIN" --completions fish > "$GEN/tn3270.fish"
  "$BIN" --man | gzip -9n > "$GEN/tn3270.1.gz"
else
  cargo run -q -p tn3270-tui -- --completions bash > "$GEN/tn3270.bash"
  cargo run -q -p tn3270-tui -- --completions zsh  > "$GEN/_tn3270"
  cargo run -q -p tn3270-tui -- --completions fish > "$GEN/tn3270.fish"
  cargo run -q -p tn3270-tui -- --man | gzip -9n > "$GEN/tn3270.1.gz"
fi
# (o cargo-deb ajusta target/release/... para target/$TARGET/release/... automaticamente)
cargo deb -p tn3270-tui --no-build --target "$TARGET" --no-strip
cargo deb -p tn3270-gui --no-build --target "$TARGET" --no-strip

OUT="dist/linux/tn3270-$VERSION-linux-$ARCH"
rm -rf "$OUT" && mkdir -p "$OUT/bin" "$OUT/share"
cp "target/$TARGET/release/tn3270" "target/$TARGET/release/tn3270-gui" "$OUT/bin/"
cp packaging/tn3270-gui.desktop packaging/tn3270-gui.svg "$GEN"/* "$OUT/share/"
cp packaging/install.sh README.md "$OUT/"
tar czf "dist/linux/tn3270-$VERSION-linux-$ARCH.tar.gz" -C dist/linux "tn3270-$VERSION-linux-$ARCH"
for d in target/debian "target/$TARGET/debian"; do cp "$d"/*_"$VERSION"-*.deb dist/linux/ 2>/dev/null || true; done
ls -la dist/linux
