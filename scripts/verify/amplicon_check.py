"""Independent synthetic CRISPR amplicon FASTQ (written with Biopython, not the repo's generator) -> clonebio crispr-amplicon -> compare with truth.
usage: amplicon_check.py <clonebio-binary> <outdir>"""
import json, random, subprocess, sys, os, gzip
from Bio.Seq import Seq
from Bio.SeqRecord import SeqRecord
from Bio import SeqIO
B, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)
rng = random.Random(2026)
rc = lambda s: str(Seq(s).reverse_complement())
ref = "".join(rng.choice("ACGT") for _ in range(120))
guide = "GACCTGGAAGTCCAGAATGC"; pam = "TGG"          # SpCas9 NGG; cut 3 bp 5' of the PAM
ref = ref + guide + pam + "".join(rng.choice("ACGT") for _ in range(130))
cut = ref.index(guide) + 17                          # cut falls before ref[cut]
# truth alleles: (name, weight, builder)
def dele(a, b): return ref[:cut - a] + ref[cut + b:]   # delete a bases left of the cut and b right of it
ins = lambda s: ref[:cut] + s + ref[cut:]
alleles = [("wt", 0.30, ref), ("-1", 0.12, dele(1, 0)), ("+1A", 0.20, ins("A")), ("-7", 0.08, dele(3, 4)), ("-12", 0.05, dele(6, 6)),
           ("-2", 0.10, dele(1, 1)), ("+2", 0.05, ins("TC")), ("-3", 0.05, dele(0, 3)), ("-20", 0.05, dele(10, 10))]
assert abs(sum(a[1] for a in alleles) - 1) < 1e-9
N = 6000
def noisy(s):
    out = []; q = []
    for c in s:
        if rng.random() < 0.003: c = rng.choice([x for x in "ACGT" if x != c]); q.append(12)
        else: q.append(rng.randint(30, 40))
        out.append(c)
    return "".join(out), q
recs1 = []; recs2 = []; truth = {a[0]: 0 for a in alleles}
for i in range(N):
    r = rng.random(); acc = 0
    for name, w, seq in alleles:
        acc += w
        if r <= acc: break
    truth[name] += 1
    s = seq
    if rng.random() < 0.5: s = rc(s)
    # single-end read: whole amplicon
    r1, q1 = noisy(s)
    recs1.append(SeqRecord(Seq(r1), id=f"r{i}", description="", letter_annotations={"phred_quality": q1}))
    # paired: 150 bp each end of the amplicon (overlapping by > 50 bp for a ~250 bp amplicon)
    fwd = seq if rng.random() < 0.5 else seq
    a, qa = noisy(fwd[:150]); b, qb = noisy(rc(fwd)[:150])
    recs2.append((SeqRecord(Seq(a), id=f"p{i}", description="", letter_annotations={"phred_quality": qa}), SeqRecord(Seq(b), id=f"p{i}", description="", letter_annotations={"phred_quality": qb})))
SeqIO.write(recs1, f"{OUT}/se.fastq", "fastq")
SeqIO.write([r[0] for r in recs2], f"{OUT}/R1.fastq", "fastq"); SeqIO.write([r[1] for r in recs2], f"{OUT}/R2.fastq", "fastq")
open(f"{OUT}/ref.txt", "w").write(ref)
tw = {k: v / N * 100 for k, v in truth.items()}
t_unmod = tw["wt"]; t_indel = 100 - tw["wt"]
t_fs = sum(v for k, v in tw.items() if k in ("-1", "+1A", "-7", "-2", "+2", "-20")) / t_indel * 100   # net sizes not multiple of 3; -20 is not, -12 and -3 are
print(f"truth: unmodified {t_unmod:.2f}%  indel {t_indel:.2f}%  frameshift share of indels {t_fs:.2f}%  (n={N})")
sizes_truth = {"-1": -1, "+1A": 1, "-7": -7, "-12": -12, "-2": -2, "+2": 2, "-3": -3, "-20": -20}
res = {}
for label, files in (("single-end", [f"{OUT}/se.fastq"]), ("paired", [f"{OUT}/R1.fastq", f"{OUT}/R2.fastq"])):
    o = json.loads(subprocess.run([B, "crispr-amplicon", *files, "--ref", ref, "--guide", guide], capture_output=True, text=True).stdout)
    if not o["ok"]: print(label, o["error"]); continue
    r = o["result"]
    sz = {s: n for s, n in r["indel_sizes"]}
    qn = r["quantified"]
    print(f"{label}: quantified {qn}/{r['reads_in']}, cut_site {r['cut_site']} (truth {cut}); unmodified {r['unmodified_pct']:.2f}% (d {r['unmodified_pct']-t_unmod:+.2f}), indel {r['indel_pct']:.2f}% (d {r['indel_pct']-t_indel:+.2f}), frameshift of indels {r['frameshift_pct_of_indels']:.2f}% (d {r['frameshift_pct_of_indels']-t_fs:+.2f})")
    worst = 0
    for k, s in sizes_truth.items():
        got = sz.get(s, 0) / qn * 100; worst = max(worst, abs(got - tw[k]))
        print(f"   size {s:+d}: truth {tw[k]:.2f}%  ours {got:.2f}%")
    print(f"   max |size-class d| {worst:.2f} pts; counts {r['counts']}")
    res[label] = dict(unmod=r['unmodified_pct'], indel=r['indel_pct'], d_unmod=r['unmodified_pct']-t_unmod, worst_size=worst, fs=r['frameshift_pct_of_indels'], fs_truth=t_fs)
json.dump(dict(truth=tw, results=res), open(f"{OUT}/summary.json", "w"))
