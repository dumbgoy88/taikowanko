#!/bin/bash
# Build the Windows version on Linux: a folder and a .zip that run without installing anything.
# Needs the MinGW-w64 cross compiler, Python with Pillow, zip, and: rustup target add x86_64-pc-windows-gnu
#
#   tools/windows.sh [work folder]     default: target/windows
#
# SDL3 comes ready-made from its authors. Rubber Band and a small FFmpeg, which only reads audio, are
# compiled here from the exact sources below; these go next to the .zip because their licences ask for it.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
work=${1:-$here/target/windows}
mkdir -p "$work/dl"; work=$(cd "$work" && pwd)
SDL=3.4.22 RB=4.0.0 FF=8.1.4
T=x86_64-w64-mingw32
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
name=taikowanko-$version-windows-x86_64

fetch() { # url sha256
    f=$work/dl/$(basename "$1")
    [ -f "$f" ] || curl -sSfL -o "$f" "$1"
    echo "$2  $f" | sha256sum -c --quiet
}
fetch https://github.com/libsdl-org/SDL/releases/download/release-$SDL/SDL3-devel-$SDL-mingw.tar.gz ae41d22d9ce52214e9d691415caaa1205d9e3eedd0a903a87b0202dba73975c0
fetch https://breakfastquay.com/files/releases/rubberband-$RB.tar.bz2 af050313ee63bc18b35b2e064e5dce05b276aaf6d1aa2b8a82ced1fe2f8028e9
fetch https://ffmpeg.org/releases/ffmpeg-$FF.tar.xz 8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac

cd "$work"
[ -d SDL3-$SDL ] || tar xf dl/SDL3-devel-$SDL-mingw.tar.gz
[ -d rubberband-$RB ] || tar xf dl/rubberband-$RB.tar.bz2
[ -d ffmpeg-$FF ] || tar xf dl/ffmpeg-$FF.tar.xz

mkdir -p lib
if [ ! -f lib/librubberband.a ]; then
    $T-g++ -O3 -DNDEBUG -c rubberband-$RB/single/RubberBandSingle.cpp -o lib/rubberband.o
    $T-ar rcs lib/librubberband.a lib/rubberband.o
fi

if [ ! -f ffmpeg-$FF/ffprobe.exe ]; then
    (cd ffmpeg-$FF
    ./configure --arch=x86_64 --target-os=mingw32 --cross-prefix=$T- --disable-everything --disable-autodetect \
        --disable-doc --disable-debug --disable-ffplay --disable-network --disable-avdevice --disable-swscale \
        --enable-small --disable-asm --extra-ldflags=-static --enable-protocol=file,pipe \
        --enable-demuxer=mp3,ogg,flac,wav,aac,mov,matroska,asf,ape,wv,aiff,avi,flv \
        --enable-decoder=mp3float,mp3,mp2,vorbis,opus,flac,aac,alac,ape,wavpack,wmav1,wmav2,pcm_s16le,pcm_s24le,pcm_s32le,pcm_f32le,pcm_u8,pcm_s16be,pcm_s24be,adpcm_ms,adpcm_ima_wav \
        --enable-parser=mpegaudio,aac,flac,vorbis,opus --enable-encoder=pcm_f32le --enable-muxer=pcm_f32le \
        --enable-filter=aresample,aformat,anull
    make -j"$(( ($(nproc) * 3 + 3) / 4 ))") > ffmpeg.log 2>&1 || { tail -20 ffmpeg.log; exit 1; }
fi

# Icon and file details, as Explorer shows them.
python3 -I - "$here/assets/icon.png" lib/icon.ico <<'PY'
import sys
from PIL import Image
i = Image.open(sys.argv[1]).convert("RGBA")
i.save(sys.argv[2], sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
PY
cat > lib/app.rc <<RC
1 ICON "$work/lib/icon.ico"
1 VERSIONINFO
FILEVERSION ${version//./,},0
PRODUCTVERSION ${version//./,},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Taikowanko"
      VALUE "ProductName", "Taikowanko"
      VALUE "FileVersion", "$version"
      VALUE "ProductVersion", "$version"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
RC
$T-windres lib/app.rc -O coff -o lib/app.o

# The C++ runtime goes into the program, so that no loose DLLs are needed besides SDL3.dll.
gcc=$(dirname "$($T-g++ -print-file-name=libstdc++.a)")
pthread=$(dirname "$($T-g++ -print-file-name=libwinpthread.a)")
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$T-gcc
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=$work/lib -L native=$work/SDL3-$SDL/$T/lib -C link-arg=$work/lib/app.o -L native=$gcc -L native=$pthread -C target-feature=+crt-static --remap-path-prefix=$here=taikowanko --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"
export CC_x86_64_pc_windows_gnu=$T-gcc AR_x86_64_pc_windows_gnu=$T-ar
cd "$here"
if [ -n "${TEST:-}" ]; then
    # With Wine: DLLs next to the test programs.
    out=target/x86_64-pc-windows-gnu/debug
    mkdir -p $out/deps; cp "$work/SDL3-$SDL/$T/bin/SDL3.dll" $out/deps/
    export WINEPATH="Z:$(echo "$work/SDL3-$SDL/$T/bin" | tr / '\\');Z:$(echo "$work/ffmpeg-$FF" | tr / '\\')"
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine exec cargo ${CMD:-test} --target x86_64-pc-windows-gnu ${TEST#1}
fi
cargo build --release --target x86_64-pc-windows-gnu

out=$work/$name
rm -rf "$out" "$out.zip"; mkdir -p "$out/licences"
$T-strip -o "$out/Taikowanko.exe" target/x86_64-pc-windows-gnu/release/taikowanko.exe
cp "$work/SDL3-$SDL/$T/bin/SDL3.dll" "$work/ffmpeg-$FF/ffmpeg.exe" "$work/ffmpeg-$FF/ffprobe.exe" "$out/"
sed 's/$/\r/' tools/windows-readme.txt > "$out/Read me.txt"
cp LICENSE "$out/licences/Taikowanko.txt"
cp assets/fonts/*OFL.txt "$out/licences/"
cp "$work/rubberband-$RB/COPYING" "$out/licences/Rubber Band (GPL 2 or later).txt"
cp "$work/ffmpeg-$FF/COPYING.LGPLv2.1" "$out/licences/FFmpeg (LGPL 2.1 or later).txt"
cp "$work/SDL3-$SDL/LICENSE.txt" "$out/licences/SDL3 (zlib).txt"
cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-gnu | python3 -I -c '
import json, pathlib, sys
seen = {}
for p in sorted(json.load(sys.stdin)["packages"], key=lambda p: p["name"]):
    if p["name"] == "taikowanko":
        continue
    print("== %s %s (%s)" % (p["name"], p["version"], p["license"]))
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and f.name.lower().startswith(("license", "licence", "copying", "notice", "copyright")):
            t = f.read_text(errors="replace").strip()
            print("See %s above." % seen[t] if t in seen else t)
            seen.setdefault(t, p["name"] + "/" + f.name)
    print()
' > "$out/licences/Rust libraries.txt"
(cd "$work" && zip -qr9 "$name.zip" "$name")
ls -lh "$out" "$out.zip"
