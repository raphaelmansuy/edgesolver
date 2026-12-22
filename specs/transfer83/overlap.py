"""Compare covering columns after discarding side constraints."""

from collections import Counter
import highspy
from run83 import source


def signature(name):
    h = highspy.Highs()
    h.silent()
    assert h.readModel(str(source(name))) != highspy.HighsStatus.kError
    h.ensureColwise()
    lp = h.getLp()
    m = lp.a_matrix_
    idx, val, ptr = m.index_, m.value_, m.start_
    rows = {
        i: k
        for k, i in enumerate(
            i
            for i, lo in enumerate(lp.row_lower_)
            if lo == 1 and lp.row_upper_[i] > 1e20
        )
    }
    print(name, lp.num_row_, lp.num_col_, len(rows))
    return Counter(
        (
            float(c),
            tuple(
                sorted(
                    (rows[idx[k]], float(val[k]))
                    for k in range(ptr[j], ptr[j + 1])
                    if idx[k] in rows
                )
            ),
        )
        for j, c in enumerate(lp.col_cost_)
    )


a, b = map(signature, ["fast0507", "rail507"])
print(
    "identical cost and ordered covering support", (a & b).total(), a.total(), b.total()
)
