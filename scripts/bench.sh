#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --locked --release
mkdir -p tmp
for i in 1 2 3 4 5; do
    file="tmp/pmed$i.txt"
    if [ ! -f "$file" ]; then
        curl -fsSL "https://people.brunel.ac.uk/~mastjjb/jeb/orlib/files/pmed$i.txt" -o "$file"
    fi
done
shasum -a 256 -c data/checksums.txt >&2
tr ',' ' ' < data/iris.csv > tmp/iris.txt
python3 scripts/check_bench.py "$CARGO_TARGET_DIR/release/edgesolver"
