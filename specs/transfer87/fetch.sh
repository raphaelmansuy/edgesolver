set -euo pipefail
mkdir -p tmp/87
tail -n +2 specs/transfer87/panel.csv | cut -d, -f1 | while read -r name; do
  [[ "$name" =~ ^[a-zA-Z0-9_.+-]+$ ]]
  curl -fLsS --retry 2 "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/87/$name.mps.gz"
  gzip -dc "tmp/87/$name.mps.gz" >"tmp/87/$name.mps"
done
