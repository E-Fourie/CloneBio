"""Independent recomputation (Biopython) of Cas13 and prime-editing designs from clonebio's JSON.
usage: design_check.py <clonebio-binary>"""
import json, random, subprocess, sys, re
from Bio.Seq import Seq
B = sys.argv[1]
rc = lambda s: str(Seq(s).reverse_complement())
SCAF = "GTTTTAGAGCTAGAAATAGCAAGTTAAAATAAGGCTAGTCCGTTATCAACTTGAAAAAGTGGCACCGAGTCGGTGC"
rng = random.Random(77)
run = lambda *a: json.loads(subprocess.run([B, *a], capture_output=True, text=True).stdout)
fails = []; checks = 0
def chk(c, m):
    global checks; checks += 1
    if not c: fails.append(m)

# ---- Cas13
ncas = 0
for i in range(20):
    enz = ("lwacas13a", "rfxcas13d")[i % 2]
    L = (28, 30)[i % 2] if i % 4 < 2 else (22 if enz == "rfxcas13d" else 23)
    t = "".join(rng.choice("ACGT") for _ in range(rng.randint(200, 500)))
    o = run("crispr-cas13", t, "--enzyme", enz, "--spacer", str(L), "--top", "200")
    chk(o["ok"], f"cas13 {i} failed {o}")
    r = o["result"]; chk(r["spacer_len"] == L, f"cas13 {i} len")
    rna = t.replace("T", "U")
    for g in r["guides"]:
        ncas += 1
        site = t[g["start"] - 1:g["end"]]
        chk(len(site) == L and g["end"] - g["start"] + 1 == L, f"cas13 {i} site length")
        chk(g["spacer_dna"] == rc(site), f"cas13 {i} spacer is not rc of site at {g['start']}")
        chk(g["spacer"] == g["spacer_dna"].replace("T", "U") and g["target_site"] == site.replace("T", "U"), f"cas13 {i} RNA letters")
        gc = sum(c in "GC" for c in site) / L
        chk(abs(gc - g["gc"]) < 6e-4, f"cas13 {i} gc {gc} vs {g['gc']}")
        chk(g["pfs3"] == (t[g["end"]] if g["end"] < len(t) else "") and g["pfs5"] == (t[g["start"] - 2] if g["start"] > 1 else ""), f"cas13 {i} PFS flank")
        if enz == "lwacas13a" and g["pfs3"] == "G": chk("G" in g["pfs_note"], "pfs note")
        chk(0 <= g["score"] <= 100, "score range")
        # no PAM: every window of the right length is a candidate (subject to GC/poly-U filters only)
    n_expected = sum(1 for s in range(len(t) - L + 1) if .30 <= sum(c in "GC" for c in t[s:s+L]) / L <= .70 and "TTTT" not in rc(t[s:s+L]) and "GGGG" not in rc(t[s:s+L]))
    chk(r["passing"] == n_expected, f"cas13 {i} passing {r['passing']} vs independent {n_expected}")
print(f"cas13: 20 targets, {ncas} guides checked")

# ---- prime editing
nprime = 0; ndes = 0
def make_target(): return "".join(rng.choice("ACGT") for _ in range(rng.randint(120, 220)))
for i in range(20):
    t = make_target(); n = len(t)
    kind = ("sub", "del", "ins")[i % 3]
    pos = rng.randint(45, n - 45)
    if kind == "sub": ref_len, new = 1, rng.choice([c for c in "ACGT" if c != t[pos]])
    elif kind == "del": ref_len, new = rng.randint(1, 3), ""
    else: ref_len, new = 0, "".join(rng.choice("ACGT") for _ in range(rng.randint(1, 3)))
    args = ["crispr-prime", t, "--pos", str(pos + 1), "--ref-len", str(ref_len), "--max-designs", "40"] + (["--new", new] if new else [])
    o = run(*args)
    if not o["ok"]: print("prime", i, "no design:", o["error"]["message"][:80]); continue
    nprime += 1
    edited = t[:pos] + new + t[pos + ref_len:]
    for d in o["result"]["designs"]:
        ndes += 1; tag = f"prime{i}/{kind}"
        # locate spacer+PAM independently on the top strand
        if d["strand"] == 1:
            hits = [m.start() for m in re.finditer(re.escape(d["spacer"]), t)]
            chk(len(hits) >= 1, f"{tag} spacer not on top strand"); 
            ok = [h for h in hits if t[h + 20:h + 23] == d["pam"] and re.fullmatch("[ACGT]GG", d["pam"])]
            chk(ok, f"{tag} PAM")
            h = ok[0]; nick = h + 17; so, eo = t, edited
            chk(d["nick_after"] == nick, f"{tag} nick_after {d['nick_after']} vs {nick}")
            edit_o = pos
        else:
            sp_rc = rc(d["spacer"]); hits = [m.start() for m in re.finditer(re.escape(sp_rc), t)]
            ok = [h for h in hits if rc(t[h - 3:h]) == d["pam"] and re.fullmatch("[ACGT]GG", d["pam"])]
            chk(ok, f"{tag} rev PAM/spacer")
            h = ok[0]; nick_top = h + 3
            chk(d["nick_after"] == nick_top, f"{tag} rev nick_after {d['nick_after']} vs {nick_top}")
            so, eo = rc(t), rc(edited); nick = n - nick_top
            edit_o = n - (pos + ref_len)
        chk(d["nick_to_edit"] == edit_o - nick and d["nick_to_edit"] >= 0, f"{tag} nick_to_edit {d['nick_to_edit']} vs {edit_o - nick}")
        # PBS: rc of the L bases 5' of the nick on the PAM strand; RNA letters
        L = d["pbs_len"]; chk(8 <= L <= 15, f"{tag} PBS len {L} outside 8-15")
        chk(d["pbs"] == rc(so[nick - L:nick]).replace("T", "U"), f"{tag} PBS sequence")
        # RTT encodes the EDITED sequence from the nick through the edit plus >=10 nt homology
        rtt_dna = rc(d["rtt"].replace("U", "T"))
        chk(eo[nick:nick + len(rtt_dna)] == rtt_dna, f"{tag} RTT not the edited sequence after the nick")
        end_new = edit_o + len(new)
        chk(len(rtt_dna) == end_new - nick + 10, f"{tag} RTT length {len(rtt_dna)} vs {end_new - nick + 10}")
        chk(d["rtt_len"] == len(rtt_dna), f"{tag} reported rtt_len")
        # pegRNA assembly
        exp = (d["spacer"] + SCAF).replace("T", "U") + d["rtt"] + d["pbs"]
        chk(d["pegrna_rna"] == exp, f"{tag} pegRNA assembly")
        chk(d["pegrna_dna"] == exp.replace("U", "T"), f"{tag} pegRNA DNA")
        # first RTT base rule
        chk(("C" == d["rtt"][0]) == any("starts with C" in w for w in d["warnings"]), f"{tag} RTT-C warning")
        # re-nicking flag
        # nicking guides: opposite strand, distance
        for g in d["ngrnas"]:
            chk(g["strand"] == -d["strand"], f"{tag} ngRNA strand")
            chk(len(g["spacer"]) == 20, f"{tag} ngRNA spacer len")
            if g["kind"] == "PE3": chk(40 <= g["distance"] <= 90, f"{tag} PE3 distance {g['distance']}")
            else: chk(10 <= g["distance"] <= 90, f"{tag} PE3b distance")
            # the nicking guide must sit on the opposite strand of the PAM strand (oriented frame): its protospacer rc is in the frame
            ref_frame = so if g["kind"] == "PE3" else eo
            ok = [q for q in [m.start() for m in re.finditer(re.escape(rc(g["spacer"])), ref_frame)] if rc(ref_frame[q - 3:q]) == g["pam"]]
            chk(ok, f"{tag} {g['kind']} ngRNA not found on opposite strand")
            if ok:
                nk = ok[0] + 3
                chk(nk - nick == g["distance"], f"{tag} ngRNA distance {g['distance']} vs {nk - nick}")
            if g["kind"] == "PE3b":  # must not match the original
                orig_hit = [q for q in [m.start() for m in re.finditer(re.escape(rc(g["spacer"])), so)] if rc(so[q - 3:q]) == g["pam"]]
                chk(not orig_hit, f"{tag} PE3b guide also matches the unedited sequence")
print(f"prime: {nprime} targets, {ndes} designs checked")
print(f"checks {checks}, failures {len(fails)}")
print("\n".join(fails[:40]))
