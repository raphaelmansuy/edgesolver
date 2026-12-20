#!/bin/bash
# Four fixed cases for sensitivity to a longer wall-clock budget.
set -euo pipefail
cd "$(dirname "$0")/.."
first=1
for instance in ft10.txt la40.txt X-n101-k25.vrp X-n115-k10.vrp; do
    if [ "$first" = 1 ]; then
        python3 -B scripts/market.py --seconds 10 --seeds 1 --only "$instance"
        first=0
    else
        python3 -B scripts/market.py --seconds 10 --seeds 1 --only "$instance" | tail -n +2
    fi
done
