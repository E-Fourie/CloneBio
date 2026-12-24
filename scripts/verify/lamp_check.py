"""Independent re-derivation of LAMP primer sets (crates/clonebio-core/src/lamp.rs) with Biopython + primer3-py.
usage: lamp_check.py <clonebio-binary>"""
import json, random, subprocess, sys, re, glob
import primer3
from Bio.Seq import Seq
from Bio import SeqIO
B = sys.argv[1]
rc = lambda s: str(Seq(s).reverse_complement())
STACK = {"AA":-1.00,"TT":-1.00,"AT":-0.88,"TA":-0.58,"CA":-1.45,"TG":-1.45,"GT":-1.44,"AC":-1.44,"CT":-1.28,"AG":-1.28,"GA":-1.30,"TC":-1.30,"CG":-2.17,"GC":-2.24,"GG":-1.84,"CC":-1.84}
stacks = lambda s: sum(STACK[s[i:i+2]] for i in range(len(s)-1))
random.seed(11)
templates = []
for gc in (0.4, 0.5, 0.55):
    templates.append((f"random-gc{gc}", "".join(random.choice("GC") if random.random() < gc else random.choice("AT") for _ in range(600))))
for f in ("small-circular", "linear-joins"):
    r = next(SeqIO.parse(f"test/golden/seq/{f}.gb", "genbank"))
    templates.append((f"golden-{f}", str(r.seq).upper()))
fails = []; nsets = 0; maxdtm = 0; ncheck = 0
def chk(c, msg):
    global ncheck; ncheck += 1
    if not c: fails.append(msg)
for name, t in templates:
    out = json.loads(subprocess.run([B, "lamp", t, "--max-results", "3"], capture_output=True, text=True).stdout)
    if not out["ok"]: print(name, "no result:", out["error"]["message"][:100]); continue
    for s in out["result"]["sets"]:
        nsets += 1
        R = {r["name"]: r for r in s["regions"]}
        o = {k: v["oligo"] for k, v in R.items()}
        tag = f"{name}#{s['rank']}"
        # sequence <-> coordinate derivation
        for k in ("F3", "F2", "B1c"): chk(o[k]["seq"] == t[o[k]["from"]:o[k]["to"]], f"{tag} {k} sense")
        for k in ("F1c", "B2", "B3"): chk(o[k]["seq"] == rc(t[o[k]["from"]:o[k]["to"]]), f"{tag} {k} revcomp")
        chk(s["fip"] == o["F1c"]["seq"] + "TTTT" + o["F2"]["seq"], f"{tag} FIP")
        chk(s["bip"] == o["B1c"]["seq"] + "TTTT" + o["B2"]["seq"], f"{tag} BIP")
        # independent assembly from the template: FIP = rc(F1 region) + TTTT + F2 region
        chk(s["fip"] == rc(t[o["F1c"]["from"]:o["F1c"]["to"]]) + "TTTT" + t[o["F2"]["from"]:o["F2"]["to"]], f"{tag} FIP from template")
        chk(s["bip"] == t[o["B1c"]["from"]:o["B1c"]["to"]] + "TTTT" + rc(t[o["B2"]["from"]:o["B2"]["to"]]), f"{tag} BIP from template")
        # order along the target
        order = ["F3", "F2", "F1c", "B1c", "B2", "B3"]
        for a, b in zip(order, order[1:]): chk(o[a]["to"] <= o[b]["from"], f"{tag} order {a}<{b}")
        # geometry (Notomi 2000 / PrimerExplorer V5 ranges claimed in the module docs)
        amp = o["B2"]["to"] - o["F2"]["from"]
        chk(120 <= amp <= 160, f"{tag} amplicon {amp}")
        chk(amp == s["geometry"]["amplicon"], f"{tag} reported amplicon")
        fl = o["F1c"]["from"] - o["F2"]["from"]; rl = o["B2"]["to"] - o["B1c"]["to"]
        chk(40 <= fl <= 60 and fl == s["geometry"]["forwardLoop"], f"{tag} F loop {fl}")
        chk(40 <= rl <= 60 and rl == s["geometry"]["reverseLoop"], f"{tag} B loop {rl}")
        chk(0 <= o["F2"]["from"] - o["F3"]["to"] <= 60, f"{tag} F3-F2 gap")
        chk(0 <= o["B3"]["from"] - o["B2"]["to"] <= 60, f"{tag} B2-B3 gap")
        for k, v in o.items():
            chk(18 <= v["len"] <= 25 if k not in ("LF", "LB") else 15 <= v["len"] <= 25, f"{tag} {k} len")
            gc = 100 * sum(c in "GC" for c in v["seq"]) / len(v["seq"])
            chk(40 <= gc <= 65 and abs(gc - v["gc"]) < .06, f"{tag} {k} gc {gc}")
            tm = primer3.calc_tm(v["seq"], mv_conc=50, dv_conc=4, dntp_conc=0.8, dna_conc=500, tm_method="santalucia", salt_corrections_method="owczarzy")
            maxdtm = max(maxdtm, abs(tm - v["tm"]))
            lo, hi = {"F3":(58,62),"F2":(58,62),"B2":(58,62),"B3":(58,62),"F1c":(63,67),"B1c":(63,67)}.get(k, (62, 68))
            chk(lo - .1 <= tm <= hi + .1, f"{tag} {k} Tm {tm:.2f} outside {lo}-{hi}")
            # unique on the template (both strands, exact)
            n = t.count(v["seq"]) + t.count(rc(v["seq"]))
            chk(n == 1, f"{tag} {k} occurs {n}x")
        # end stability: 3' end of F3,F2,B3,B2; 5' end of F1c,B1c
        for k in ("F3", "F2", "B3", "B2"): chk(stacks(o[k]["seq"][-5:]) <= -4 + .15 and abs(stacks(o[k]["seq"][-5:]) - R[k]["endDg"]) < .2, f"{tag} {k} 3' end dG {stacks(o[k]['seq'][-5:]):.2f} vs {R[k]['endDg']}")
        for k in ("F1c", "B1c"): chk(stacks(o[k]["seq"][:5]) <= -4 + .15 and abs(stacks(o[k]["seq"][:5]) - R[k]["endDg"]) < .2, f"{tag} {k} 5' end dG {stacks(o[k]['seq'][:5]):.2f} vs {R[k]['endDg']}")
        # loop primers
        if "LF" in o:
            lf = o["LF"]; chk(lf["from"] >= o["F2"]["to"] and lf["to"] <= o["F1c"]["from"] and lf["seq"] == rc(t[lf["from"]:lf["to"]]), f"{tag} LF")
        if "LB" in o:
            lb = o["LB"]; chk(lb["from"] >= o["B1c"]["to"] and lb["to"] <= o["B2"]["from"] and lb["seq"] == t[lb["from"]:lb["to"]], f"{tag} LB")
print(f"templates {len(templates)}, sets {nsets}, checks {ncheck}, failures {len(fails)}, max |Tm - primer3| {maxdtm:.2f}")
print("\n".join(fails[:30]))
