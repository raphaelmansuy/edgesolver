"""Independent checks for the Rust CLI. Run scripts/bench.sh from any directory."""
import csv
import heapq
import json
import math
import statistics
import subprocess
import sys
from pathlib import Path

binary = sys.argv[1]
rows = []
points = [list(map(float, row)) for row in csv.reader(open("data/iris.csv"))]


def run(*args):
    report = json.loads(subprocess.check_output([binary, *map(str, args)]))
    assert report["status"] == "Feasible"
    return report


def graph_costs(path):
    values = iter(map(int, path.read_text().split()))
    n, m, p = next(values), next(values), next(values)
    edges = [{} for _ in range(n)]
    for _ in range(m):
        u, v, w = next(values) - 1, next(values) - 1, next(values)
        edges[u][v] = edges[v][u] = w
    distances = []
    for i in range(n):
        dist = [math.inf] * n
        dist[i] = 0
        todo = [(0, i)]
        while todo:
            length, u = heapq.heappop(todo)
            if length > dist[u]:
                continue
            for v, w in edges[u].items():
                if length + w < dist[v]:
                    dist[v] = length + w
                    heapq.heappush(todo, (length + w, v))
        distances.append(dist)
    return p, distances


def location(path, p, dist, seed, starts):
    report = run("pmedian", path, "--starts", starts, "--seed", seed)
    sites = report["sites"]
    assert len(sites) == len(set(sites)) == p
    assert all(1 <= s <= len(dist) for s in sites)
    total = 0
    for d, site in zip(dist, report["assignments"], strict=True):
        assert site in sites and d[site-1] == min(d[s-1] for s in sites)
        total += d[site-1]
    assert total == report["cost"]
    return total


def facility_model(seed, starts):
    report = run("examples/facilities.hxm", "inFileName=tmp/pmed1.matrix",
                 f"hxSeed={seed}", "--starts", starts)
    assert all(v in (0, 1) for v in report["decisions"].values())
    sites = [i for i in range(len(costs)) if report["decisions"][f"active[{i}]"]]
    assert len(sites) == count_sites
    cost = sum(min(row[j] for j in sites) for row in costs)
    assert report["objectives"] == [cost]
    return cost


def cluster(seed, starts):
    report = run("kmeans", "data/iris.csv", 3, "--seed", seed, "--starts", starts)
    labels = report["labels"]
    assert len(labels) == len(points) == 150 and set(labels) == {0, 1, 2}
    centers = []
    for j in range(3):
        group = [x for x, c in zip(points, labels) if c == j]
        assert len(group) == report["sizes"][j]
        means = [statistics.mean(column) for column in zip(*group)]
        assert math.dist(means, report["centers"][j]) < 1e-10
        centers.append(means)
    cost = sum(math.dist(x, centers[c])**2 for x, c in zip(points, labels))
    assert abs(report["sse"]-cost) < 1e-9
    return cost


def model(seed, starts):
    report = run("examples/iris.hxm", "n=150", "k=3", "inFileName=tmp/iris.txt",
                 f"hxSeed={seed}", "--starts", starts)
    centers = [[report["decisions"][f"mu[{i}][{j}]"] for j in range(4)] for i in range(3)]
    cost = sum(min(math.dist(x, c)**2 for c in centers) for x in points)
    assert abs(report["objectives"][0]-cost) < 1e-9
    return cost


def measure(label, target, starts, experiment):
    costs = [experiment(seed, starts) for seed in range(10)]
    assert min(costs) >= target - 1e-7
    hits = sum(abs(x-target) < 1e-7 for x in costs)
    print(f"{label:12s} {starts:2d}  {min(costs):12.6f}  {statistics.median(costs):12.6f}"
          f"  {max(costs):12.6f}  {hits}/10", flush=True)
    rows.extend([label, starts, seed, score] for seed, score in enumerate(costs))


print("problem    starts          best        median         worst   hits")
for index, opt in enumerate([5819, 4093, 4250, 3034, 1355], 1):
    path = Path(f"tmp/pmed{index}.txt")
    p, dist = graph_costs(path)
    for count in (1, 12):
        measure(path.stem, opt, count, lambda s, r: location(path, p, dist, s, r))
count_sites, costs = graph_costs(Path("tmp/pmed1.txt"))
Path("tmp/pmed1.matrix").write_text(
    f"{len(costs)} {count_sites}\n" + "\n".join(" ".join(map(str, row)) for row in costs)
)
for count in (1, 12):
    measure("pmed1-hxm", 5819, count, facility_model)
for label, fn in [("iris", cluster), ("iris-hxm", model)]:
    for count in (1, 12):
        measure(label, 78.851441426146, count, fn)

with open("tmp/results.csv", "w", newline="") as out:
    csv.writer(out, lineterminator="\n").writerows([["problem", "starts", "seed", "cost"], *rows])
