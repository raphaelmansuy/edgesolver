set -euo pipefail
mkdir -p tmp/92
for name in nursesched-medium-hint03 nursesched-medium04; do
  curl -fLsS --retry 2 "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/92/$name.mps.gz"
  gzip -dc "tmp/92/$name.mps.gz" >"tmp/92/$name.mps"
done
