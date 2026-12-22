set -euo pipefail
# Reuse the old witness reader and verifier with a new pair of Rust modules.
mkdir -p tmp/88
d=specs/transfer88
git show b3df7de:src/search/mip/exchange.rs >tmp/88/old.rs
sed '/^#\[cfg(test)\]$/d' src/search/mip/exchange.rs >tmp/88/new.rs
sed 's|tmp/87/|tmp/88/|g' specs/transfer87/kernel.rs >tmp/88/kernel.rs
rustc --edition=2024 -O -A dead_code -L dependency=target/release/deps --extern edgesolver=target/release/libedgesolver.rlib tmp/88/kernel.rs -o tmp/88/kernel
sed -e 's|tmp/87/kernel|tmp/88/kernel|' specs/transfer87/kernel.py >tmp/88/kernel.py
export PYTHONPATH=specs/transfer87:tmp/roadmap/peer
py=tmp/market-env/bin/python
"$py" tmp/88/kernel.py > "$d/kernel.txt"
"$py" tmp/88/kernel.py --history > "$d/history.txt"
