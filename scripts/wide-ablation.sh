#!/bin/sh
# Run from the repository root. Pass a fresh output directory.
set -eu
out=${1:?supply an output directory}
mkdir -p tmp "$out"
control=$(mktemp -d tmp/dispatch.XXXXXX)
mkdir "$control/examples"
cp -R Cargo.toml Cargo.lock src "$control/"
cp examples/market.rs "$control/examples/"
python3 - "$control" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1])/"src/search/shop.rs"
s = p.read_text()
call = "r.attempt(&shop, &mut plan, run)?;"
assert s.count(call)==1
p.write_text(s.replace(call, "let _ = r;"))
PY
cargo build --offline --locked --release --example market --target-dir target
cargo build --offline --locked --release --manifest-path "$control/Cargo.toml" --target-dir "$control/target" --example market 2>"$control/build.log" || { cat "$control/build.log" >&2; exit 1; }
if cmp -s target/release/examples/market "$control/target/release/examples/market"
then
    echo "identical binaries, refusing the comparison" >&2
    exit 1
fi
for seed in 2 3 4
do
    mkdir "$out/$seed"
    python3 -B scripts/wide.py "$out/$seed" --before "$control/target/release/examples/market" \
        --wide-only --seed "$seed" > "$out/$seed/summary.csv"
done
