"""Generate a split tree in an isolated probe and independently replay its integer prices."""

import gzip
import json
from probe import probe, C
import sys
import numpy as np
from run79 import HERE, source
from model import model

NAME = "csched007"
ARCHIVE = HERE / "schedule.json.gz"
SCALE = 100000


def export():
    module = (C / "cumulative.rs").read_text()
    price = (
        (C / "cumulative/price.rs")
        .read_text()
        .replace("((inherited, _),", "((inherited, id),")
    )
    price = price.replace(
        "if !self.propagate(&mut node, &mut grad) {",
        """if !self.propagate(&mut node, &mut grad) {
        println!("[{id}]");""",
    )
    price = price.replace(
        "let split = (0..n)",
        """if best>292*SCALE {
        println!("[{id},{:?}]",node.rent);
        continue
    }
    let split = (0..n)""",
    ).replace(
        "let mut other = node.clone();",
        """println!("[{id},{i},{mid},{}]",2*count);
        let mut other = node.clone();""",
    )
    data = probe(
        NAME,
        module.replace("mod price;", "mod price{" + price + "}"),
        """
pub fn probe(lp:&LinearProgram) {
    let m=Schedule::read(lp).unwrap();
    for j in &m.jobs{println!("{:?}",lp.var_names[j.start]);}
    m.price(Instant::now()+std::time::Duration::from_secs(120));
}""",
    )
    return gzip.compress(data.replace(b", ", b","), mtime=0)


def jobs(names):
    # Recover all pulses from named starts and check the whole telescoping
    # balance, with a different ordering from the production recognizer.
    rows, c, bits, _ = model(NAME)
    assert len(names) == len(set(names)) == 50
    assert {j: w for j, w in c.items() if w} == {f"delay#{i}": 1 for i in range(1, 51)}
    assert rows[0] == (0, 0, {"z#0": 1})
    assert all(row[:2] == (0, 0) for row in rows[1:201])
    import highspy as hs

    h = hs.Highs()
    h.silent()
    h.readModel(str(source(NAME)))
    lp = h.getLp()
    assert all(
        w == 25 for v, w in zip(lp.col_names_, lp.col_upper_) if v.startswith("z#")
    )
    pulses = [{f"z#{t}": 1, f"z#{t - 1}": -1} for t in range(1, 201)]
    tasks = []
    for name in names:
        j = int(name.split("#")[1])
        assert 1 <= j <= 50 and name == f"s#{j}"
        a, b, r = rows[300 + j]
        assert a == b == 1 and set(r) <= bits and set(r.values()) == {1}
        times = sorted(int(v.split("#")[2]) for v in r)
        first, last = times[0], times[-1]
        assert times == list(range(first, last + 1))
        terms = {f"x#{j}#{t}": -t for t in times}
        assert set(terms) == r.keys() and rows[200 + j] == (0, 0, {name: 1, **terms})
        assert rows[250 + j][0] == -first and rows[250 + j][2] == {
            f"delay#{j}": 1,
            name: -1,
        }
        v = f"x#{j}#{first}"
        start, stop = [t for t in range(1, 201) if v in rows[t][2]]
        height = -rows[start][2][v]
        assert start == first and 0 < height <= 5 and height.is_integer()
        d = stop - start
        for t in times:
            pulses[t - 1][f"x#{j}#{t}"] = -height
            pulses[t + d - 1][f"x#{j}#{t}"] = height
        tasks.append((first, last, d, int(height)))
    assert all(r == rows[i + 1][2] for i, r in enumerate(pulses))
    return tasks


def verify(data=None):
    records = list(
        map(json.loads, gzip.decompress(data or ARCHIVE.read_bytes()).splitlines())
    )
    tasks = jobs(records[:50])
    release, last, d, w = map(np.array, zip(*tasks))
    ranges = {0: (release, last)}
    leaves = 0
    options = np.arange(201)

    def reduce_bounds(lower, r):
        # Directly test every candidate start against the compulsory
        # usage of the other jobs, iterating to a fixed point.
        for _ in range(3000):
            mandatory = (options >= r[:, None]) & (options < (lower + d)[:, None])
            load = w @ mandatory
            if max(load) > 25:
                return None
            diff = load + (~mandatory) * w[:, None] > 25
            prefix = np.pad(np.cumsum(diff, axis=1), ((0, 0), (1, 0)))
            idx = np.arange(len(lower))
            valid = (
                (options >= lower[:, None])
                & (options <= r[:, None])
                & (
                    prefix[idx[:, None], np.minimum(201, options + d[:, None])]
                    == prefix[:, :-1]
                )
            )
            if not valid.any(axis=1).all():
                return None
            left = valid.argmax(axis=1)
            right = 200 - valid[:, ::-1].argmax(axis=1)
            if np.array_equal(lower, left) and np.array_equal(r, right):
                return lower, r
            lower, r = left, right
        raise AssertionError("no fixed point")

    # Restrict directly to the recorded child box. Its excluded ends
    # are checked independently against mandatory loads.
    seen = set()
    for ident, *entry in records[50:]:
        assert ident not in seen
        seen.add(ident)
        limits = ranges.pop(ident)
        box = reduce_bounds(*limits) if limits is not None else None
        if len(entry) == 3:
            k, split, child = entry
            assert all(type(v) is int for v in entry) and 0 <= split <= 200
            assert (
                0 <= k < len(tasks) and child not in ranges and child + 1 not in ranges
            )
            if box is None:
                ranges[child] = ranges[child + 1] = None
                continue
            lower, r = box
            left, right = r.copy(), lower.copy()
            left[k] = min(r[k], split)
            right[k] = max(lower[k], split + 1)
            ranges[child] = (lower, left) if left[k] >= lower[k] else None
            ranges[child + 1] = (right, r) if right[k] <= r[k] else None
        elif box is not None:
            lower, r = box
            (rent,) = entry
            assert len(rent) == 201 and all(
                type(v) is int and 0 <= v <= 10**8 for v in rent
            )
            prefix = np.r_[0, np.cumsum(rent)]
            value = -25 * sum(rent)
            for a, b, start, length, height in zip(lower, r, release, d, w):
                value += int(
                    np.min(
                        (options[a : b + 1] - start) * SCALE
                        + height
                        * (prefix[a + length : b + length + 1] - prefix[a : b + 1])
                    )
                )
            assert value > 292 * SCALE
            leaves += 1
    assert not ranges
    print("schedule tree", len(seen), "nodes", leaves, "priced leaves")
    return 293


if __name__ == "__main__":
    if "--export" in sys.argv:
        raw = export()
        verify(raw)
        ARCHIVE.write_bytes(raw)
    else:
        verify()
