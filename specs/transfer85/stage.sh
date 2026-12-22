set -e
rustc --edition 2024 -O specs/transfer85/stages.rs --extern edgesolver=target/release/libedgesolver.rlib -L dependency=target/release/deps -o "tmp/85/$1"
