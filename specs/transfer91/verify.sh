set -euo pipefail
d=specs/transfer91
py=${PYTHON:-tmp/market-env/bin/python}
export PYTHONPATH=tmp/roadmap/peer
"$py" "$d/freeze.py" | diff -u "$d/panel.csv" -
"$py" "$d/repeat.py" | diff -u "$d/runs.csv" -
"$py" "$d/historical.py" runs.csv reverse.csv | diff -u "$d/historical.txt" -
"$py" "$d/regressions.py" | diff -u "$d/regressions.txt" -
"$py" "$d/bench91.py" --trial | diff -u "$d/trial/results.txt" -
"$py" "$d/bench91.py" | diff -u "$d/results.txt" -
"$py" "$d/repeat.py" --reverse | diff -u "$d/reverse.txt" -
for check in proof bounds components integer rounding; do
    "$py" "$d/$check.py" | diff -u "$d/$check.txt" -
done
echo "Replayed both comparisons and the extra target runs. All 42 final Edge bounds covered."
