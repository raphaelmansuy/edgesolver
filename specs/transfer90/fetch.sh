set -euo pipefail
mkdir -p tmp/90
tail -n +2 specs/transfer90/panel.csv | cut -d, -f1 | while read -r name; do
  [[ "$name" =~ ^[a-zA-Z0-9_.+-]+$ ]]
  curl -fLsS --retry 2 "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/90/$name.mps.gz"
  gzip -dc "tmp/90/$name.mps.gz" >"tmp/90/$name.mps"
done
