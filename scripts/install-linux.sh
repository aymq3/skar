#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN_DIR="$HOME/.local/bin"
APPS_DIR="$HOME/.local/share/applications"
ICONS_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
AUTOSTART_DIR="$HOME/.config/autostart"

if [[ -x "$SCRIPT_DIR/skar" ]]; then
  BIN_SRC="$SCRIPT_DIR/skar"
else
  echo "==> Building Skar (Linux release, native zero-Electron binary)..."
  cd "$PROJECT_DIR"
  export PATH="$HOME/.cargo/bin:$PATH"
  cargo build --release
  BIN_SRC="$PROJECT_DIR/target/release/skar"
fi

mkdir -p "$BIN_DIR" "$APPS_DIR" "$ICONS_DIR"
cp "$BIN_SRC" "$BIN_DIR/skar"
chmod +x "$BIN_DIR/skar"

cat > "$ICONS_DIR/skar.svg" <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="4" y="18" width="56" height="28" rx="14" fill="#0B0F1A" stroke="#70D6FF" stroke-width="3"/>
  <circle cx="22" cy="32" r="5" fill="#70D6FF"/>
  <rect x="32" y="29" width="18" height="6" rx="3" fill="#E2E8F0"/>
</svg>
EOF

cat > "$APPS_DIR/skar.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Skar
Comment=Lightweight native Dynamic Island-style HUD
Exec=$BIN_DIR/skar
Icon=skar
Terminal=false
Categories=Utility;DesktopUtility;
StartupNotify=false
EOF

if [[ "${1:-}" == "--autostart" ]]; then
  mkdir -p "$AUTOSTART_DIR"
  cp "$APPS_DIR/skar.desktop" "$AUTOSTART_DIR/skar.desktop"
  echo "==> Autostart enabled at $AUTOSTART_DIR/skar.desktop"
fi

echo "==> Installed Skar to $BIN_DIR/skar"
echo "==> App menu shortcut installed to $APPS_DIR/skar.desktop"
echo "Run 'skar' (or launch Skar from your application menu)."
