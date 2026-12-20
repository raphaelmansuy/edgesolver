#!/bin/sh
# Build exactly the current portfolio with the endpoint splice disabled.
# Use the same optimized crate and a separate Cargo target directory.
set -eu
out=${1:?supply a directory with the main paired runs}
control=$(mktemp -d tmp/no-splice.XXXXXX)
mkdir "$control/examples"
cp -R Cargo.toml Cargo.lock src "$control/"
cp examples/market.rs "$control/examples/"
python3 - "$control" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]) / "src/search/shop.rs"
s = p.read_text()
call = "if matches!(mode, Start::Head | Start::Tail) {"
assert s.count(call) == 1
p.write_text(s.replace(call, "if false {"))
PY
cargo build --offline --locked --release --example market
cargo build --offline --locked --release --manifest-path "$control/Cargo.toml" \
    --target-dir "$control/target" --example market
python3 -B scripts/bottleneck.py "$out" --ablation \
    --before "$control/target/release/examples/market" > "$out/ablation-summary.csv"
