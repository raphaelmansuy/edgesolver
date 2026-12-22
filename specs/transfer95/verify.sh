set -eo pipefail
d=specs/transfer95
py=${PYTHON:-tmp/market-env/bin/python}
export PYTHONPATH=${PEER_PATH:-tmp/roadmap/peer}
for pair in bench95:results.txt proof:proof.txt transfer:transfer.txt raw:raw.txt repeat:repeat.txt witness:bounds.csv; do
  "$py" "$d/${pair%:*}.py" | diff -u "$d/${pair#*:}" -
  echo "Checked ${pair#*:}"
done
