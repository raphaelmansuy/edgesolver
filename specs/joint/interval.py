"""Independent interval-flow LP for the original tr12-30 relaxation."""

import json
from pathlib import Path

import highspy as hs

from independent import digest, linear_models

path = linear_models()["tr12-30"]
expected = json.loads(Path(__file__).with_name("independent.json").read_text())
assert digest(path) == expected["tr12-30"]["sha256"]
reader = hs.Highs()
reader.silent()
assert reader.readModel(str(path)) == hs.HighsStatus.kOk
reader.ensureRowwise()
lp = reader.getLp()
a = lp.a_matrix_
products, horizon = 12, 30
size = products * horizon
assert lp.num_col_ == 3 * size and lp.num_row_ == 2 * size + horizon
q = hs.Highs()
q.silent()
q.setOptionValue("threads", 1)
supply = [1.0] * products + [0.0] * (size - products)
q.addRows(
    size + horizon,
    supply + [-hs.kHighsInf] * horizon,
    supply + list(lp.row_upper_[-horizon:]),
    0,
    [],
    [],
    [],
)
for i in range(products):
    for t in range(horizon):
        gate = i + t * products
        cap = 2 * size + t
        setup = next(
            a.value_[k]
            for k in range(a.start_[cap], a.start_[cap + 1])
            if a.index_[k] == gate
        )
        units = 0
        cost = lp.col_cost_[gate]
        for end in range(t, horizon):
            demand = lp.row_lower_[i * horizon + end]
            units += demand
            cost += lp.col_cost_[size + i] * (end - t) * demand
            flow = {gate: 1.0}
            if end + 1 < horizon:
                flow[i + (end + 1) * products] = -1.0
            if end == t and not demand:
                q.addCol(0, 0, hs.kHighsInf, len(flow), list(flow), list(flow.values()))
            flow[size + t] = units + setup
            q.addCol(cost, 0, hs.kHighsInf, len(flow), list(flow), list(flow.values()))
q.run()
assert q.getModelStatus() == hs.HighsModelStatus.kOptimal
print(q.getObjectiveValue())
