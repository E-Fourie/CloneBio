"""Independent Sanger-mixture generator (own ABIF writer, physical peak model) -> clonebio crispr-ice -> compare with truth.
The generated files are also parsed by Biopython's ABI reader to prove they are valid ABIF.
usage: ice_check.py <clonebio-binary> <outdir>"""
import json, math, random, struct, subprocess, sys, os
import numpy as np
from Bio import SeqIO
from Bio.Seq import Seq
B, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)
rc = lambda s: str(Seq(s).reverse_complement())
FWO = "GATC"; SP = 12  # scan points per base

def write_abif(path, called, ploc, chans, qual=None, name="sample"):
    ents = []  # (tag, num, type, elsize, count, bytes)
    def add(tag, num, typ, elsize, count, data): ents.append((tag, num, typ, elsize, count, data))
    for i, c in enumerate(FWO): add("DATA", 9 + i, 4, 2, len(chans[c]), struct.pack(f">{len(chans[c])}h", *[int(min(32000, v)) for v in chans[c]]))
    add("PLOC", 2, 4, 2, len(ploc), struct.pack(f">{len(ploc)}h", *ploc))
    add("PBAS", 2, 2, 1, len(called), called.encode())
    q = qual or [40] * len(called)
    add("PCON", 2, 2, 1, len(q), bytes(q))
    add("FWO_", 1, 2, 1, 4, FWO.encode())
    add("SMPL", 1, 18, 1, len(name) + 1, bytes([len(name)]) + name.encode())
    off = 128; body = b""; dirs = []
    for tag, num, typ, es, cnt, data in ents:
        size = len(data)
        if size <= 4: dirs.append(struct.pack(">4siHhii", tag.encode(), num, typ, es, cnt, size) + data.ljust(4, b"\0") + struct.pack(">i", 0))
        else:
            dirs.append(struct.pack(">4siHhiii", tag.encode(), num, typ, es, cnt, size, off + len(body)) + struct.pack(">i", 0)); body += data + (b"\0" if size % 2 else b"")
    diroff = off + len(body)
    head = b"ABIF" + struct.pack(">h", 101) + struct.pack(">4siHhiii", b"tdir", 1, 1023, 28, len(ents), 28 * len(ents), diroff) + struct.pack(">i", 0)
    head = head.ljust(128, b"\0")
    open(path, "wb").write(head + body + b"".join(dirs))

def render(seq_mix, rng, noise, n):
    """seq_mix: [(weight, sequence)] -> called bases, peak positions, four channels. Peak p of each allele is the base at read index p (all alleles are read at the same elution time)."""
    L = n; T = L * SP + 40
    ch = {c: np.zeros(T) for c in FWO}
    x = np.arange(T)
    ploc = [int(20 + i * SP + rng.randint(-1, 1)) for i in range(L)]
    height = [rng.lognormvariate(0, noise) * 1000 for _ in range(L)]   # per-peak height factor shared by alleles at that position
    for w, s in seq_mix:
        for i in range(min(L, len(s))):
            if s[i] in ch:
                ch[s[i]] += w * height[i] * np.exp(-0.5 * ((x - ploc[i]) / 2.2) ** 2)
    for c in FWO: ch[c] += np.abs(np.random.default_rng(rng.randint(0, 10**6)).normal(0, 6, T)) + 5  # baseline noise
    called = ""
    for i in range(L):
        v = {c: ch[c][ploc[i]] for c in "ACGT"}
        called += max(v, key=v.get)
    return called, ploc, {c: ch[c] for c in FWO}

def run(tag, eff, alleles_spec, reverse, noise, seed):
    rng = random.Random(seed)
    up = "".join(rng.choice("ACGT") for _ in range(130))
    guide = "".join(rng.choice("ACGT") for _ in range(20)); pam = "CGG"
    down = "".join(rng.choice("ACGT") for _ in range(140))
    wt = up + guide + pam + down
    cut = len(up) + 17
    def mk(kind, n):  # deletions span the cut symmetric-ish; insertions at the cut with random bases
        if kind > 0:
            ins = "".join(rng.choice("ACGT") for _ in range(kind)) if kind > 1 else "A"
            return wt[:cut] + ins + wt[cut:]
        a = -kind // 2; b = -kind - a
        return wt[:cut - a] + wt[cut + b:]
    alle = [(1 - eff, wt, 0)] + [(eff * f, mk(k, k), k) for k, f in alleles_spec]
    L = 230
    seqs = [(w, s) for w, s, _ in alle]
    n = L
    if reverse:  # the trace is of the other strand, the guide is given as it is on the read's strand? (we give the guide as on the reference top strand)
        seqs = [(w, rc(s)) for w, s in seqs]
    cb, cp, cc = render([(1.0, seqs[0][1])], rng, noise, n)
    write_abif(f"{OUT}/{tag}_control.ab1", cb, cp, cc, name="control")
    eb, ep, ec = render(seqs, rng, noise, n)
    write_abif(f"{OUT}/{tag}_edited.ab1", eb, ep, ec, name="edited")
    for fn, expect in ((f"{OUT}/{tag}_control.ab1", cb), (f"{OUT}/{tag}_edited.ab1", eb)):
        r = SeqIO.read(fn, "abi")
        assert str(r.seq) == expect, "Biopython read different bases"
    o = json.loads(subprocess.run([B, "crispr-ice", f"{OUT}/{tag}_control.ab1", f"{OUT}/{tag}_edited.ab1", "--guide", guide], capture_output=True, text=True).stdout)
    if not o["ok"]: return tag, eff, None, o["error"]["message"]
    r = o["result"]
    return tag, eff, r, dict((k, eff * f) for k, f in alleles_spec)

spec = [(-1, .22), (1, .28), (-2, .10), (-4, .12), (-7, .08), (-12, .05), (2, .10), (-3, .05)]
fs_truth = lambda eff: 100 * sum(f for k, f in spec if (k % 3) != 0) / 1.0
rows = []
print(f"{'case':22s} {'true indel%':>11s} {'ICE indel%':>10s} {'d':>6s} {'R2':>5s} {'true KO':>7s} {'ICE KO':>7s} {'max size d (pts)':>16s}")
for eff in (0.0, 0.1, 0.3, 0.6, 0.9):
    for reverse in (False, True):
        for noise in (0.15, 0.35):
            tag = f"e{int(eff*100)}_{'rev' if reverse else 'fwd'}_n{int(noise*100)}"
            tag, eff, r, truth = run(tag, eff, spec, reverse, noise, seed=hash(tag) % 10**6 if False else sum(map(ord, tag)))
            if r is None: print(tag, "ERROR", truth); continue
            true_indel = eff * 100
            true_ko = 100 * eff * sum(f for k, f in spec if (k % 3) != 0 or abs(k) >= 21)
            got = {c["size"]: c["percent"] for c in r["contributions"]}
            worst = max(abs(got.get(k, 0) - v * 100) for k, v in truth.items()) if truth else 0
            print(f"{tag:22s} {true_indel:11.1f} {r['indel_percent']:10.1f} {r['indel_percent']-true_indel:+6.1f} {r['r_squared']:5.2f} {true_ko:7.1f} {r['knockout_score']:7.1f} {worst:16.1f}")
            rows.append(dict(tag=tag, true=true_indel, ice=r["indel_percent"], r2=r["r_squared"], ko_true=true_ko, ko=r["knockout_score"], worst=worst, strand=r["guide_strand"]))
json.dump(rows, open(f"{OUT}/ice_summary.json", "w"))
errs = [abs(r["ice"] - r["true"]) for r in rows]
print("max |indel% error|", round(max(errs), 1), "mean", round(sum(errs) / len(errs), 2))
