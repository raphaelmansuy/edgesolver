set -euo pipefail
mkdir -p tmp/94
tail -n +2 specs/assessment94/panel.csv | cut -d, -f1 | while read -r name; do
  [[ "$name" =~ ^[a-zA-Z0-9_.+-]+$ ]]
  curl -fLsS --retry 2 "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/94/$name.mps.gz"
  gzip -dc "tmp/94/$name.mps.gz" >"tmp/94/$name.mps"
done
