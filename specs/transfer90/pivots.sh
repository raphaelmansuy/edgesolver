set -euo pipefail
d=specs/transfer90
scratch=$(mktemp -d tmp/90/pivots.XXXXXXXX)
cp "$d/pivots.rs" "$scratch/main.rs"
sed '/^pub enum PresolveOutcome/,$d' src/search/presolve.rs > "$scratch/presolve.rs"
for version in parent checkpoint final; do
    echo "$version"
    if [[ "$version" = parent ]]; then
        mkdir -p "$scratch/src"
        cp -R src/search "$scratch/src/"
        (cd "$scratch" && patch -s -p1 -R) <"$d/change.patch"
        cp "$scratch"/src/search/{lp,simplex,sparse_simplex}.rs "$scratch/"
    else
        cp src/search/{lp,simplex,sparse_simplex}.rs "$scratch/"
        if [[ "$version" = checkpoint ]]; then
            sed '/let update_limit = if/,/};/s/^        128$/        300/' src/search/sparse_simplex.rs > "$scratch/sparse_simplex.rs"
            grep -q '^        300$' "$scratch/sparse_simplex.rs"
        fi
    fi
    rustc --edition=2024 -O -L dependency=target/release/deps --extern edgesolver=target/release/libedgesolver.rlib "$scratch/main.rs" -o "$scratch/pivots"
    "$scratch/pivots" tmp/89/rentacar.mps
done
