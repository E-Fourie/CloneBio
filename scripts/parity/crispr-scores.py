#!/usr/bin/env python3 -I
"""Makes crates/clonebio-core/tests/fixtures/crispr-scores.json: CFD scores computed by the AUTHORS' reference functions (calc_cfd and
revcom copied unchanged from Doench 2016 Supplementary Code, CFD_Scoring/cfd-score-calculator.py), and MIT hit scores written
straight from the formula text. Usage: crispr-scores.py <dir with mismatch_score.pkl and pam_scores.pkl> > fixture.json
Random pairs use a fixed seed."""
import json, pickle, random, sys

class U(pickle.Unpickler):
    def find_class(self, m, n): raise pickle.UnpicklingError("blocked")
d = sys.argv[1]
mm_scores = U(open(d + '/mismatch_score.pkl', 'rb'), encoding='latin1').load()
pam_scores = U(open(d + '/pam_scores.pkl', 'rb'), encoding='latin1').load()

def revcom(s):  # authors' code
    basecomp = {'A': 'T', 'C': 'G', 'G': 'C', 'T': 'A', 'U': 'A'}
    return ''.join([basecomp[b] for b in list(s[::-1])])

def calc_cfd(wt, sg, pam):  # authors' code, tables passed in instead of re-read
    score = 1
    sg = sg.replace('T', 'U'); wt = wt.replace('T', 'U')
    for i, sl in enumerate(list(sg)):
        if list(wt)[i] != sl:
            score *= mm_scores['r' + list(wt)[i] + ':d' + revcom(sl) + ',' + str(i + 1)]
    return score * pam_scores[pam]

W = [0,0,0.014,0,0,0.395,0.317,0,0.389,0.079,0.445,0.508,0.613,0.851,0.732,0.828,0.615,0.804,0.685,0.583]
def mit(g, s):  # Hsu 2013 / MIT "Scores of single hits", from the formula text
    pos = [i for i in range(20) if g[i] != s[i]]
    p = 1.0
    for i in pos: p *= 1 - W[i]
    if len(pos) >= 2:
        dsum = sum(pos[k+1] - pos[k] for k in range(len(pos) - 1)); dbar = dsum / (len(pos) - 1)
        p *= 1 / (((19 - dbar) / 19) * 4 + 1)
    if pos: p *= 1 / len(pos) ** 2
    return 100 * p

random.seed(2016)
rows = []
for _ in range(60):
    g = ''.join(random.choice('ACGT') for _ in range(20))
    s = list(g)
    for i in random.sample(range(20), random.randint(0, 6)):
        s[i] = random.choice([c for c in 'ACGT' if c != g[i]])
    s = ''.join(s); pam = random.choice(list(pam_scores))
    rows.append({"guide": g, "site": s, "pam": pam, "cfd": calc_cfd(g + 'NGG', s, pam), "mit": mit(g, s)})
print(json.dumps(rows))
