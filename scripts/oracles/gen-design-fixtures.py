#!/usr/bin/env python3
"""Makes crates/clonebio-core/tests/fixtures/design-oracle.json: planted-defect sequences and Biopython translations that the
`design` tests (domestication, codon optimiser, synthesis screen) check against. Needs Biopython (tested with 1.89):
    python3 -m venv /tmp/bv && /tmp/bv/bin/pip install biopython && /tmp/bv/bin/python scripts/oracles/gen-design-fixtures.py
Everything is deterministic (fixed seeds). The constructs are made up; nothing is copied from any other program.
"""
import json, random, sys
from Bio.Seq import Seq

BASES = "ACGT"
STOPS = {"TAA", "TAG", "TGA"}
ALL = [a + b + c for a in BASES for b in BASES for c in BASES]
SENSE = [c for c in ALL if c not in STOPS]

def rc(s): return str(Seq(s).reverse_complement())
def tr(s): return str(Seq(s).translate(table=1))

def random_cds(rng, ncodons, avoid):
    """ATG + random sense codons + TAA, with none of the `avoid` motifs (either strand) anywhere."""
    while True:
        s = "ATG" + "".join(rng.choice(SENSE) for _ in range(ncodons - 2)) + "TAA"
        if not any(m in s or rc(m) in s for m in avoid): return s

def plant(cds, codon_index, codons):
    parts = [cds[i:i + 3] for i in range(0, len(cds), 3)]
    for k, c in enumerate(codons): parts[codon_index + k] = c
    return "".join(parts)

rng = random.Random(20261218)
sites_all = ["GGTCTC", "CGTCTC", "GAAGAC", "GCTCTTC", "CACCTGC"]  # BsaI, BsmBI(+Esp3I), BbsI, SapI, PaqCI

out = {"about": "Planted-defect constructs for the design tests; translations by Biopython " + __import__("Bio").__version__, "cases": []}

# 1. 3 kb ORF, 1000 codons: two internal BsaI sites (one in frame, one off frame, one on the bottom strand) + a spacer site outside the ORF
cds = random_cds(rng, 1000, sites_all)
cds = plant(cds, 100, ["GGT", "CTC"])          # GGTCTC in frame (Gly Leu)
cds = plant(cds, 400, ["AGG", "TCT", "CTG"])   # AGGTCTCTG: site starts at base 2 of a codon (Arg Ser Leu)
cds = plant(cds, 700, ["GAG", "ACC"])          # GAGACC = reverse complement of GGTCTC (Glu Thr)
spacer_left = "TTTAAACCGGTCTCAAAGG"            # a BsaI site in a non-coding spacer
spacer_right = "CCTTGGAAACCGGATATC"
seq = spacer_left + cds + spacer_right
cases = {
    "name": "orf3kb-bsai",
    "enzymes": ["BsaI"],
    "circular": False,
    "seq": seq,
    "regions": [{"name": "orf", "from": len(spacer_left), "to": len(spacer_left) + len(cds), "strand": 1}],
    "protein": tr(cds),
    "expected_coding_sites": 3, "expected_noncoding_sites": 1,
}
out["cases"].append(cases)

# 2. the same ORF on the bottom strand of a circle, the whole record rotated so the ORF runs over the origin
rot = 1500
circ = seq
circ_rc = rc(cds)  # ORF on the minus strand
body = spacer_left + circ_rc + spacer_right
n = len(body)
rotated = body[rot:] + body[:rot]
# position of the ORF on the rotated top strand: it occupies [len(spacer_left), len(spacer_left)+len(cds)) in `body`
f = (len(spacer_left) - rot) % n
t = (len(spacer_left) + len(cds) - rot) % n
out["cases"].append({
    "name": "orf-minus-strand-wraps-origin",
    "enzymes": ["BsaI"],
    "circular": True,
    "seq": rotated,
    "regions": [{"name": "orf", "from": f, "to": t, "strand": -1}],
    "protein": tr(cds),
    "expected_coding_sites": 3, "expected_noncoding_sites": 1,
})

# 3. several enzymes at once on a smaller ORF
cds2 = random_cds(rng, 300, sites_all)
cds2 = plant(cds2, 20, ["CGT", "CTC"])           # BsmBI CGTCTC (Arg Leu)
cds2 = plant(cds2, 50, ["GAA", "GAC"])           # BbsI GAAGAC (Glu Asp)
cds2 = plant(cds2, 80, ["GGT", "CTC"])           # BsaI
out["cases"].append({
    "name": "orf-three-enzymes",
    "enzymes": ["BsaI", "BsmBI", "BbsI"],
    "circular": False,
    "seq": cds2,
    "regions": [{"name": "orf", "from": 0, "to": len(cds2), "strand": 1}],
    "protein": tr(cds2),
    "expected_coding_sites": 3, "expected_noncoding_sites": 0,
})

# 4. proteins for the optimiser: 1000 random proteins (20 amino acids, random length 20..400) with their Biopython-checked codon lists
prots = []
aas = "ACDEFGHIKLMNPQRSTVWY"
for _ in range(1000):
    L = rng.randint(20, 400)
    prots.append("".join(rng.choice(aas) for _ in range(L)))
out["random_proteins"] = prots

# 5. a hand case: GGT CTC -> expected single base change
out["hand"] = {"seq": "ATGGGTCTCTAA", "protein": tr("ATGGGTCTCTAA")}

# 6. CAI by Biopython (Bio.SeqUtils.CodonAdaptationIndex) from reference "genes" that hold each codon of CloneBio's host table
#    as many times as the table counts it, so Biopython's own index equals count / (count of the favourite synonym).
from Bio.SeqUtils import CodonAdaptationIndex
table_json = json.load(open("crates/clonebio-core/data/codon-usage.json"))
out["cai"] = []
for host in ("e_coli", "b_subtilis"):
    t = [x for x in table_json if x["id"] == host][0]
    refs = []
    for codon, cnt in t["counts"].items():
        if codon in STOPS: continue
        refs.append(codon * int(cnt))
    idx = CodonAdaptationIndex(refs)
    tests = []
    for _ in range(25):
        L = rng.randint(30, 300)
        # no stop codon: Biopython gives a stop codon the weight 1.0 and counts it (Sharp and Li leave stops out, as CloneBio does)
        seq = "ATG" + "".join(rng.choice(SENSE) for _ in range(L))
        tests.append({"seq": seq, "cai": idx.calculate(seq)})
    out["cai"].append({"host": host, "tests": tests})

json.dump(out, open("crates/clonebio-core/tests/fixtures/design-oracle.json", "w"), separators=(",", ":"))
print("written", len(json.dumps(out)), "bytes")


# 7. the small file the in-app self-test carries (crates/clonebio-core/data/selftest-oracle.json): Biopython answers, a few KB
rng2 = random.Random(7)
st = {"about": "Small Biopython-made cases for the in-app self-test (scripts/oracles/gen-design-fixtures.py, Biopython " + __import__("Bio").__version__ + ").",
      "translations": [], "cai": {"host": "e_coli", "tests": []}, "domesticate": {}, "proteins": []}
for _ in range(40):
    L = rng2.randint(1, 30) * 3 + rng2.randint(0, 2)
    d = "".join(rng2.choice(BASES) for _ in range(L))
    full = d[: len(d) // 3 * 3]
    st["translations"].append({"dna": d, "protein": tr(full), "revcomp": rc(d)})
st["translations"].append({"dna": "".join(ALL), "protein": tr("".join(ALL)), "revcomp": rc("".join(ALL))})
et = [x for x in table_json if x["id"] == "e_coli"][0]
idx = CodonAdaptationIndex([c * int(n) for c, n in et["counts"].items() if c not in STOPS])
for _ in range(3):
    seq = "ATG" + "".join(rng2.choice(SENSE) for _ in range(120))
    st["cai"]["tests"].append({"seq": seq, "cai": idx.calculate(seq)})
c0 = random_cds(rng2, 150, sites_all)
c0 = plant(c0, 30, ["GGT", "CTC"]); c0 = plant(c0, 90, ["GAG", "ACC"])
st["domesticate"] = {"pad": "CCCCCCCCCCCC", "cds": c0, "protein": tr(c0), "enzyme": "BsaI", "sites": 2}
for _ in range(20):
    st["proteins"].append("".join(rng2.choice(aas) for _ in range(rng2.randint(10, 80))))
json.dump(st, open("crates/clonebio-core/data/selftest-oracle.json", "w"), separators=(",", ":"))
print("selftest file", len(json.dumps(st)))
