import random, subprocess, json, sys, primer3
B=sys.argv[1]
random.seed(7)
real = """GTAAAACGACGGCCAGT CAGGAAACAGCTATGAC TAATACGACTCACTATAGGG GCTAGTTATTGCTCAGCGG AGCGGATAACAATTTCACACAGGA
GCGTTGGAGCTGATGAAGAA CTTCCTGCTAGGAATGGTGTCT GGGCTGGGATAGTCGAGATG CATGGTGGTGGTGGTGGT TGTGGAATTGTGAGCGGATAAC
GATTTAGGTGACACTATAG AAGGCAATCAGCTGTTGCCCGTCTC TCTTCCTCTCAGAATACTTCTCTG ACCATCAATCTCGACGGACC GGATGAAATGCATCCTCAATC
CCTGCCGTTGGCTACTGTA GAGCCTGCAGTCTCTCCTG TTGGTAGAAGCTCCATGCAA GCTTTACCCATATGCTGACGAT""".split()
seqs=[(f"real{i}",s) for i,s in enumerate(real)]
for i in range(60):
    L=random.randint(18,30); gc=random.uniform(.3,.7)
    s="".join(random.choice("GC") if random.random()<gc else random.choice("AT") for _ in range(L))
    seqs.append((f"rand{i}",s))
rows=[]
for conds in [dict(mono=50,mg=1.5,dntp=0.8,nm=500),dict(mono=50,mg=0,dntp=0,nm=500),dict(mono=50,mg=3,dntp=0.8,nm=400)]:
    mx=0;mxs=0
    for n,s in seqs:
        o=json.loads(subprocess.run([B,"tm",s,"--mono-mm",str(conds['mono']),"--mg-mm",str(conds['mg']),"--dntp-mm",str(conds['dntp']),"--primer-nm",str(conds['nm'])],capture_output=True,text=True).stdout)
        ours=o["result"]["tm"]
        for sc in ("owczarzy","santalucia"):
            p=primer3.calc_tm(s,mv_conc=conds['mono'],dv_conc=conds['mg'],dntp_conc=conds['dntp'],dna_conc=conds['nm'],tm_method='santalucia',salt_corrections_method=sc)
            rows.append(dict(name=n,seq=s,conds=conds,salt=sc,ours=ours,primer3=round(p,2),diff=round(ours-p,2)))
import collections
for k in set((json.dumps(r['conds']),r['salt']) for r in rows):
    d=[r['diff'] for r in rows if (json.dumps(r['conds']),r['salt'])==k]
    print(k,"n",len(d),"max|d|",max(map(abs,d)),"mean",round(sum(d)/len(d),3),"range",min(d),max(d))
json.dump(rows,open("tm_rows.json","w"))
