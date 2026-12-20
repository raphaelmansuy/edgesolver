"""Pack adjacent machine pairs from verified schedules for the Metal experiment."""

import gzip
import json
from pathlib import Path
import struct
import sys

from bottleneck import inputs, replay
from vendor import ints


def pack(problem, orders, path):
    jobs, m, raw = problem
    lines = raw.splitlines()
    duration = {}
    pred = {}
    succ = {}
    dependency = {}
    for j in range(jobs):
        prev = None
        for k, p in zip(ints(lines[4 + jobs + j]), ints(lines[3 + j])):
            node = (j, k - 1)
            pred[node] = prev
            succ[prev] = node
            duration[node] = p
            dependency[node] = [prev]
            prev = node
        succ[prev] = None
    for machine, row in enumerate(orders):
        prev = None
        for j in row:
            node = (j, machine)
            dependency[node].append(prev)
            prev = node
    children = {v: [] for v in duration}
    degree = {}
    for node, parents in dependency.items():
        degree[node] = sum(x is not None for x in parents)
        for x in parents:
            if x is not None:
                children[x].append(node)
    ready = [x for x, n in degree.items() if not n]
    finish = {None: 0}
    tail = {None: 0}
    for node in ready:
        finish[node] = max(finish[x] for x in dependency[node]) + duration[node]
        for v in children[node]:
            degree[v] -= 1
            if degree[v] == 0:
                ready.append(v)
    assert len(ready) == jobs * m and max(finish.values()) == replay(problem, orders)
    for node in reversed(ready):
        tail[node] = duration[node] + max((tail[x] for x in children[node]), default=0)
    with path.open("wb") as f:
        for machine, row in enumerate(orders):
            chain = [None] + [(j, machine) for j in row] + [None]
            for l, x, y, r in zip(chain, chain[1:], chain[2:], chain[3:]):
                f.write(
                    struct.pack(
                        "<8I",
                        finish[l],
                        finish[pred[x]],
                        duration[x],
                        tail[succ[x]],
                        tail[r],
                        finish[pred[y]],
                        duration[y],
                        tail[succ[y]],
                    )
                )


if __name__ == "__main__":
    _, data, _ = inputs()
    names = {"lta41", "lta51", "lta71"}
    with gzip.open(sys.argv[1], "rt") as g:
        for line in g:
            name, tag, orders = json.loads(line)
            if name in names and tag == "after":
                pack(data[name], orders, Path(sys.argv[2]) / (name + ".bin"))
                names.remove(name)
                if not names:
                    break
    assert not names
