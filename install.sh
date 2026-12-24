#!/bin/sh
# Build Taikowanko and add it to the application menu, for this user only.
#   ./install.sh            install or update
#   ./install.sh --remove   take the launcher out again (practice data is kept)
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
bin=$HOME/.local/bin/taikowanko
desktop=$data/applications/taikowanko.desktop
icon=$data/icons/hicolor/256x256/apps/taikowanko.png

if [ "${1:-}" = "--remove" ]; then
    rm -f "$bin" "$desktop" "$icon"
    echo "Launcher removed. Your practice data is still in $data/taikowanko"
    exit 0
fi

for t in cargo ffmpeg ffprobe pkg-config; do
    command -v "$t" >/dev/null || { echo "Missing: $t"; exit 1; }
done
pkg-config --exists sdl3 rubberband sqlite3 || { echo "Missing libraries. On Arch: sudo pacman -S sdl3 rubberband sqlite"; exit 1; }

cd "$here"
cargo build --release
mkdir -p "$(dirname "$bin")" "$(dirname "$desktop")" "$(dirname "$icon")"
install -m 755 target/release/taikowanko "$bin"
install -m 644 assets/icon.png "$icon"
cat > "$desktop" <<END
[Desktop Entry]
Type=Application
Name=Taikowanko
Name[ja]=太鼓わんこ
Comment=Taiko practice, chart analysis and coaching
Exec="$bin"
Icon=taikowanko
Terminal=false
Categories=Game;Music;Education;
Keywords=taiko;osu;rhythm;drum;practice;
StartupWMClass=taikowanko
END
command -v update-desktop-database >/dev/null && update-desktop-database "$(dirname "$desktop")" 2>/dev/null || true
echo "Installed. Start it from the application menu, or run: $bin"
