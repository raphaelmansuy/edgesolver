set -euo pipefail
d=specs/transfer92
py=${PYTHON:-tmp/market-env/bin/python}
export PYTHONPATH=tmp/roadmap/peer
"$py" "$d/regressions.py" | diff -u "$d/regressions.txt" -
"$py" "$d/short.py" | diff -u "$d/short.txt" -
"$py" "$d/layout.py" | diff -u "$d/layout.txt" -
"$py" "$d/bench92.py" | diff -u "$d/results.txt" -
"$py" "$d/bounds.py" | diff -u "$d/bounds.txt" -
echo 'All comparisons and witnesses replayed.'
