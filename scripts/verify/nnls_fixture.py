"""Random non-negative least squares problems solved by scipy.optimize.nnls -> tests/fixtures/nnls_scipy.json"""
import json, numpy as np, scipy, sys
rng = np.random.default_rng(5)
from scipy.optimize import nnls
cases = []
for i in range(25):
    m, k = int(rng.integers(20, 120)), int(rng.integers(2, 25))
    A = rng.random((m, k)); x0 = np.where(rng.random(k) < .4, rng.random(k), 0); b = A @ x0 + rng.normal(0, .02, m)
    x, rn = nnls(A, b)
    cases.append({"A": A.round(6).tolist(), "b": b.round(6).tolist(), "x": x.tolist()})
    # re-solve on the rounded inputs so the fixture is self-consistent
    A2 = np.array(cases[-1]["A"]); b2 = np.array(cases[-1]["b"]); cases[-1]["x"] = nnls(A2, b2)[0].tolist()
json.dump({"provenance": f"scipy {scipy.__version__}, numpy {np.__version__}: scipy.optimize.nnls on random problems (seed 5)", "cases": cases}, open(sys.argv[1], "w"))
