set -eo pipefail
d=specs/transfer90
py=tmp/market-env/bin/python
export PYTHONPATH=tmp/roadmap/peer
shasum -a 256 -c "$d/paired/lock.txt"
"$py" "$d/repeat.py" | diff -u "$d/trial/results.txt" -
"$py" "$d/repeat.py" --losses | diff -u "$d/trial/regressions.txt" -
"$py" "$d/repeat.py" --middle | diff -u "$d/middle/results.txt" -
"$py" "$d/repeat.py" --middle --losses | diff -u "$d/middle/regressions.txt" -
"$py" "$d/recheck.py" --middle | diff -u "$d/middle/recheck.txt" -
"$py" "$d/certify.py" --middle | diff -u "$d/middle/proof.txt" -
"$py" "$d/bench90.py" | diff -u "$d/results.txt" -
for name in regressions recheck additional capacity; do
  "$py" "$d/$name.py" | diff -u "$d/$name.txt" -
done
"$py" "$d/certify.py" | diff -u "$d/proof.txt" -
"$py" "$d/paired.py" --join | diff -u "$d/paired/runs.csv" -
"$py" "$d/paired.py" | diff -u "$d/paired/results.txt" -
for name in regressions additional; do
    "$py" "$d/paired.py" "$name" | diff -u "$d/paired/$name.txt" -
done
"$py" "$d/paired.py" certify | diff -u "$d/paired/proof.txt" -
"$py" "$d/sensitivity.py" | diff -u "$d/paired/sensitivity.txt" -
