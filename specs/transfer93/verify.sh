set -euo pipefail
d=specs/transfer93
py=${PYTHON:-tmp/market-env/bin/python}
export PYTHONPATH=tmp/roadmap/peer
tail -n 2 "$d/freeze.txt" | shasum -a 256 -c -
"$py" "$d/freeze.py" | diff -u "$d/panel.csv" -
for script in bench93 short final layout paired exact witness; do
  case "$script" in
    bench93) result=results;;
    witness) result=bounds;;
    *) result="$script";;
  esac
  "$py" "$d/$script.py" | diff -u "$d/$result.txt" -
done
echo 'All comparisons and witnesses replayed.'
