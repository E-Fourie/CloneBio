"""Extend tests/fixtures/rnafold_crosscheck.json with sequences folded by the ViennaRNA python wheel (default model, -d2)."""
import json, random, sys, RNA
path = sys.argv[1]
d = json.load(open(path))
random.seed(20261224)
have = {x["name"] for x in d}
for L, n in ((25, 4), (40, 4), (70, 4), (110, 4), (160, 4)):
    for i in range(n):
        gc = random.choice((0.35, 0.5, 0.65))
        s = "".join(random.choice("GC") if random.random() < gc else random.choice("AU") for _ in range(L))
        name = f"vienna{RNA.__version__}-random{L}-{i}"
        if name in have: continue
        st, e = RNA.fold(s)
        d.append({"name": name, "seq": s, "structure": st, "mfe": round(e, 2)})
json.dump(d, open(path, "w"), indent=0)
print(len(d), "entries; ViennaRNA", RNA.__version__)
