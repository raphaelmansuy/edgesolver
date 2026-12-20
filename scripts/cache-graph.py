"""Check the pmed40 solution from the Metal example independently."""

import hashlib
import heapq
import json
from pathlib import Path
import sys

if not __debug__:
    raise RuntimeError("Enable Python assertions")
data = Path(sys.argv[1]).read_bytes()
assert (
    hashlib.sha256(data).hexdigest()
    == "da79491cbb797eef79b4014fae77bfbd9429204cc09ec1f2b692b3e142096887"
)
result = json.loads(Path(sys.argv[2]).read_text())
n, m, p, *edges = map(int, data.split())
graph = [{} for _ in range(n)]
assert len(edges) == 3 * m
for a, b, w in zip(*[iter(edges)] * 3, strict=True):
    graph[a - 1][b - 1] = graph[b - 1][a - 1] = w
sites = result["sites"]
assert len(set(sites)) == len(sites) == p and all(1 <= s <= n for s in sites)
best = [float("inf")] * n
site_cost = []
for s in sites:
    distances = [float("inf")] * n
    distances[s - 1] = 0
    todo = [(0, s - 1)]
    while todo:
        d, i = heapq.heappop(todo)
        if d > distances[i]:
            continue
        for j, w in graph[i].items():
            if d + w < distances[j]:
                distances[j] = d + w
                heapq.heappush(todo, (d + w, j))
    site_cost.append(distances)
    best = [min(a, b) for a, b in zip(best, distances)]
assert len(result["assignments"]) == n
assert all(
    site_cost[sites.index(s)][i] == best[i] for i, s in enumerate(result["assignments"])
)
assert sum(best) == result["cost"]
print("Dijkstra check passed", n, p, sum(best))
