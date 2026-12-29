#!/bin/sh
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
cargo build --release --manifest-path "$root/rust/Cargo.toml" -p loom-cli >&2
binary=${CARGO_TARGET_DIR:-$root/rust/target}/release/loomc
case "$binary" in
    /*) ;;
    *) binary=$PWD/$binary ;;
esac
cd "$root"
set -- Tests/Fixtures/demos/games/mossling.loom Sources/LoomLayoutPlans/Plans/ChromeLayout.loom \
    Sources/LoomCompiler/Docs/recipes/chat.recipe.loom Sources/LoomLayoutPlans/Plans/ModalLayout.loom \
    Sources/LoomCompiler/Docs/recipes/profile.recipe.loom Sources/LoomLayoutPlans/Plans/SplitLayout.loom \
    Tests/Fixtures/window-transition.loom Sources/LoomCompiler/Docs/recipes/media.recipe.loom \
    Tests/Fixtures/demos/showcase.loom Tests/Fixtures/demos/games/pebblemill.loom
out=$(mktemp)
ulimit -n 1024
for mode in compile check; do
    total=0
    for document; do
        if [ $mode = check ]; then valgrind --tool=callgrind --callgrind-out-file="$out" "$binary" check "$document" >/dev/null 2>&1 || { echo "$mode failed on $document" >&2; exit 1; }
        else valgrind --tool=callgrind --callgrind-out-file="$out" "$binary" "$document" >/dev/null 2>&1 || { echo "$mode failed on $document" >&2; exit 1; }
        fi
        total=$((total + $(awk '/^summary:/ { print $2 }' "$out")))
    done
    echo "$mode $total instructions"
done
rm -f "$out"
