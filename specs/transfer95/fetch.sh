set -euo pipefail
mkdir -p tmp/95
tail -n +2 specs/transfer95/panel.csv | cut -d, -f1 | while read -r name; do
  [[ "$name" =~ ^[a-zA-Z0-9_.+-]+$ ]]
  curl -fLsS --retry 2 "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/95/$name.mps.gz"
  gzip -dc "tmp/95/$name.mps.gz" >"tmp/95/$name.mps"
done
