#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --locked
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin/veloz"
install -Dm755 target/release/veloz "$bin"
install -Dm644 veloz.svg "$data/icons/hicolor/scalable/apps/veloz.svg"
mkdir -p "$data/applications"
cat >"$data/applications/veloz.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Veloz
GenericName=Calculadora
Comment=Calculadora básica
Exec="$bin"
Icon=veloz
Terminal=false
Categories=Utility;Calculator;
Keywords=calculator;cuentas;
StartupWMClass=veloz
DESKTOP
