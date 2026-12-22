#!/bin/sh
set -eu
mkdir -p tmp/82
sed '/^\/\/!/d; /^#\[cfg(test)\]/,$d' src/search/mip/jump.rs >tmp/82/jump_body.rs
{
    cat specs/transfer82/sweep.rs
    sed -n '/^fn row_viol(/,/^}/p; /^fn push_candidate(/,/^}/p' src/search/mip.rs
} >tmp/82/sweep.rs
rustc --edition 2024 -O tmp/82/sweep.rs --extern edgesolver=target/release/libedgesolver.rlib -L dependency=target/release/deps -o tmp/82/sweep
tmp/82/sweep
