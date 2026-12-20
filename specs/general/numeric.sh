#!/bin/sh
# Compare the same direct CPU solve against both release libraries.
set -eu
dir=tmp/general
for stage in base final
do
    lib=target/release/libedgesolver.rlib
    if [ "$stage" = base ]; then lib="$dir/libpre.rlib"; fi
    rustc --edition 2024 -O specs/roadmap/sparse.rs -L dependency=target/release/deps --extern "edgesolver=$lib" -o "$dir/sparse-$stage"
done
echo 'solver,pair,n,repeat,seconds,iterations,objective,lower_bound,violation'
for pair in 0 1 2 3 4 5
do
    order='base final'
    if [ $((pair % 2)) = 1 ]; then order='final base'; fi
    for stage in $order
    do
        "$dir/sparse-$stage" > "$dir/sparse-$stage.csv"
        sed "s/^/$stage,$pair,/" "$dir/sparse-$stage.csv"
    done
done
