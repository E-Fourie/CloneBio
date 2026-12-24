"""Structural check of SnapGene files written by `clonebio convert` (.dna, .rna, .prot) with Biopython and an independent packet walker.
usage: snapgene_check.py <clonebio-binary> <workdir> <golden.gb>"""
import struct, subprocess, sys, os
from Bio import SeqIO
B, W, GB = sys.argv[1:4]
os.makedirs(W, exist_ok=True)
prot = "MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQAPILSRVGDGTQDNLSGAEKAVQVKVKALPDAQFEVVHSLAKWKRQTLGQHDF"
rna = "GGGCGAAAGCCCAUGGCUAGCAAGGGCGAGGAGCUGUUCACCGGGGUGGUGCCCAUCCUGGUCGAG"
for n, s in (("prot", prot), ("rna", rna)): open(f"{W}/{n}.fa", "w").write(f">{n}\n{s}\n")
for src, dst in ((f"{W}/prot.fa", f"{W}/out.prot"), (f"{W}/rna.fa", f"{W}/out.rna"), (GB, f"{W}/feat.dna")):
    if os.path.exists(dst): os.remove(dst)
    assert subprocess.run([B, "convert", src, dst], capture_output=True).returncode == 0, src
KIND = {1: "DNA", 2: "protein", 3: "RNA"}; SEQ = {0: "DNA", 0x15: "protein", 0x20: "RNA"}
for f in ("feat.dna", "out.rna", "out.prot"):
    raw = open(f"{W}/{f}", "rb").read(); i = 0; pk = []
    while i < len(raw):
        t = raw[i]; ln = struct.unpack(">I", raw[i + 1:i + 5])[0]; pk.append((t, ln)); i += 5 + ln
    cookie_ok = raw[0] == 9 and raw[5:13] == b"SnapGene"
    print(f"{f}: packets {[(hex(t), l) for t, l in pk]} framing ends exactly at EOF: {i == len(raw)}; cookie ok: {cookie_ok}; cookie kind: {KIND.get(struct.unpack('>H', raw[13:15])[0])}; sequence packet: {SEQ.get(pk[1][0])}")
    try:
        r = SeqIO.read(f"{W}/{f}", "snapgene"); print("   Biopython parsed:", r.id, len(r.seq), r.annotations.get("topology"), len(r.features), "features")
    except Exception as e: print("   Biopython cannot parse:", type(e).__name__, e)
g = SeqIO.read(GB, "genbank"); s = SeqIO.read(f"{W}/feat.dna", "snapgene")
key = lambda f: (f.type, int(f.location.start), int(f.location.end), f.location.strand)
print("round trip .gb -> .dna: sequence equal", str(g.seq).upper() == str(s.seq).upper(), "| topology", s.annotations.get("topology"), "| features equal", sorted(map(key, g.features)) == sorted(map(key, s.features)))
