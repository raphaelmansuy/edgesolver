#!/bin/sh
set -eu
for build in tmp/79/base/release target/release
do
  rustc --edition 2024 -O specs/transfer79/work.rs --extern edgesolver="$build/libedgesolver.rlib" -L "dependency=$build/deps" -o "$build/work79"
done
echo 'instance,build,limit,nodes,lp_iters,fj_moves,status,primal,dual,violation,seconds'
for b in p c c p
do
  if [ "$b" = p ]; then exe=tmp/79/base/release/work79; else exe=target/release/work79; fi
  "$exe" "$b"
done
