#!/bin/sh
set -eu
dir=tmp/roadmap
echo 'solver,n,repeat,seconds,iterations,objective,lower_bound,violation' > "$dir/sparse.csv"
echo 'solver,n,reverse,repeat,seconds' > "$dir/differences.csv"
for stage in before after
do
    lib=target/release/libedgesolver.rlib
    if [ "$stage" = before ]; then lib="$dir/libbefore.rlib"; fi
    for name in exact sparse differences
    do
        rustc --edition 2024 -O "specs/roadmap/$name.rs" -L dependency=target/release/deps --extern "edgesolver=$lib" -o "$dir/$name-$stage"
    done
    for name in sparse differences
    do
        "$dir/$name-$stage" > "$dir/$name-$stage.csv"
        sed "s/^/$stage,/" "$dir/$name-$stage.csv" >> "$dir/$name.csv"
    done
done
tmp/market-env/bin/python specs/roadmap/exact.py > "$dir/exact.csv"
