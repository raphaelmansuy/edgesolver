set -euo pipefail
mkdir -p tmp/87
git show b3df7de:src/search/mip/exchange.rs > tmp/87/old.rs
cp src/search/mip/exchange.rs tmp/87/new.rs
rustc --edition=2024 -O -A dead_code -L dependency=target/release/deps --extern edgesolver=target/release/libedgesolver.rlib specs/transfer87/kernel.rs -o tmp/87/kernel
