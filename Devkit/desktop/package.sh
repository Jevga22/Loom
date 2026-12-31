#!/usr/bin/env bash
set -euo pipefail
unset CDPATH
cd "$(dirname "$0")"

export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-thin}"
destination=dist/LoomDesktop

features=capture,desktop-tools
case "$(uname -s)" in
    Darwin) system=mac; name=LoomDesktop ;;
    Linux) system=linux; name=LoomDesktop ;;
    *) system=windows; name=LoomDesktop.exe ;;
esac
if [[ "$system" == linux ]] && pkg-config --atleast-version=1.0 libpipewire-0.3; then
    features+=,pipewire-camera
fi

program=$(cd ../gpui && cargo build --release --locked --bin LoomDesktop --features "$features" \
    --message-format=json-render-diagnostics | python3 ../desktop/built-program.py)
[[ "$system" == windows ]] && program=$(cygpath -u "$program")

# Build the complete replacement on the same filesystem before touching dist.
mkdir -p dist
stage=$(mktemp -d "dist/.LoomDesktop.XXXXXX")
out="$stage/LoomDesktop"
artifacts=(LoomDesktop)
[[ "$system" == windows ]] || artifacts+=(LoomDesktop.tar.gz)
publishing=0
published=0
cleanup() {
    local status=$? artifact
    trap - EXIT
    trap '' INT TERM
    if (( publishing && !published )); then
        for artifact in "${artifacts[@]}"; do
            # A missing staged artifact was already moved into dist.
            if [[ ! -e "$stage/$artifact" && ! -L "$stage/$artifact" ]]; then
                if ! mv "dist/$artifact" "$stage/$artifact"; then
                    echo "Packaging rollback failed; recovery files remain in $stage" >&2
                    exit 1
                fi
            fi
            if [[ -e "$stage/previous/$artifact" || -L "$stage/previous/$artifact" ]]; then
                if [[ -e "dist/$artifact" || -L "dist/$artifact" ]] ||
                    ! mv "$stage/previous/$artifact" "dist/$artifact"; then
                    echo "Packaging rollback failed; recovery files remain in $stage" >&2
                    exit 1
                fi
            fi
        done
    fi
    rm -rf "$stage"
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mkdir -p "$out"
cp "$program" "$out/$name"
cp -R demo fixtures README.md "$out/"
cp ../gpui/fonts/license.txt "$out/IBM-Plex-license.txt"
cp ../gpui/unicode-license.txt "$out/Unicode-license.txt"
[[ "$system" != windows ]] || cp ../gpui/fonts/flags-license.txt "$out/Flags-license.txt"
[[ "$system" == mac ]] || cp ../gpui/symbols/license.txt "$out/Phosphor-license.txt"
[[ -d assets ]] && cp -R assets "$out/"

if [[ "$system" == windows ]]; then
    for file in vcruntime140.dll vcruntime140_1.dll msvcp140.dll; do
        cp "$(cygpath -u "$SYSTEMROOT")/System32/$file" "$out/"
    done
    if [[ -n "${FFMPEG_BIN:-}" ]]; then
        media=$(cygpath -u "$FFMPEG_BIN")
        cp "$media/ffmpeg.exe" "$media"/*.dll "$out/"
        cp "$media/../LICENSE" "$out/FFmpeg-license.txt"
    fi
else
    if [[ "$system" == linux ]] && pkg-config --atleast-version=2.40 webkit2gtk-4.1; then
        (root="$PWD/$out/webkit" && cd ../webkit && cargo install --path . --locked --no-track --root "$root")
        mv "$out/webkit/bin/loom-webkit" "$out/"
        rm -r "$out/webkit"
    fi
    tar -czf "$out.tar.gz" -C "$stage" LoomDesktop
fi
mkdir "$stage/previous"
publishing=1
for artifact in "${artifacts[@]}"; do
    if [[ -e "dist/$artifact" || -L "dist/$artifact" ]]; then
        mv "dist/$artifact" "$stage/previous/"
    fi
done
for artifact in "${artifacts[@]}"; do
    mv "$stage/$artifact" "dist/$artifact"
done
published=1
echo "$destination"
