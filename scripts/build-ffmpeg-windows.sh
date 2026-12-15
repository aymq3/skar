#!/usr/bin/env bash
# Run on Ubuntu with gcc-mingw-w64-x86-64-win32, nasm, make, pkg-config and Python 3.
set -euo pipefail
out=$(realpath -m "$1")
recipe=$(realpath "$0")
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
jobs=${JOBS:-$(nproc)}
prefix=$work/static
cross=x86_64-w64-mingw32-
export CC=${cross}gcc-win32
export PKG_CONFIG_LIBDIR=$prefix/lib/pkgconfig

fetch() {
    local file=${1##*/}
    if [[ -f "${SKAR_SOURCE_CACHE:-$work}/$file" ]]; then
        cp "$SKAR_SOURCE_CACHE/$file" .
    else
        curl -fLSs --retry 3 "$1" -o "$file"
    fi
    echo "$2  $file" | sha256sum -c -
    mkdir "$3"
    tar xf "$file" --strip-components=1 -C "$3"
}
fetch https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz \
    1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433 ffmpeg
fetch https://deb.debian.org/debian/pool/main/x/x264/x264_0.165.3223+git20250910.0480cb0.orig.tar.xz \
    de68ca43d0c6e09baeb86a38ed5cde86b0a84a21d6babcc569804201dc9df133 x264

(
    cd x264
    ./configure --prefix="$prefix" --host=x86_64-w64-mingw32 --cross-prefix="$cross" \
        --enable-static --disable-cli --disable-opencl --bit-depth=8 --chroma-format=420
    make -j"$jobs" install
)
cd ffmpeg
./configure --arch=x86_64 --target-os=mingw32 --cross-prefix="$cross" --cc="$CC" \
    --pkg-config=pkg-config --pkg-config-flags=--static --disable-autodetect \
    --disable-network --disable-doc --disable-debug --disable-ffprobe --disable-ffplay \
    --disable-everything --enable-small --enable-gpl --enable-libx264 \
    --enable-protocol=file,pipe --enable-indev=gdigrab,lavfi \
    --enable-decoder=bmp,rawvideo,pcm_s16le,wrapped_avframe \
    --enable-demuxer=pcm_s16le --enable-muxer=mp4,null \
    --enable-encoder=libx264,aac,wrapped_avframe \
    --enable-filter=scale,format,aresample,aformat,color
make -j"$jobs" ffmpeg.exe
cp "$recipe" ../build-ffmpeg-windows.sh
cp ../x264/COPYING x264-COPYING
cp "$(dirname "$recipe")/FFmpeg-NOTICE.txt" NOTICE.txt
python3 -m zipfile -c "$out/ffmpeg.zip" ffmpeg.exe COPYING.GPLv2 LICENSE.md x264-COPYING NOTICE.txt
cd ..
cp ffmpeg/NOTICE.txt FFmpeg-NOTICE.txt
tar cf "$out/Skar-FFmpeg-source.tar" *.tar.xz build-ffmpeg-windows.sh FFmpeg-NOTICE.txt
