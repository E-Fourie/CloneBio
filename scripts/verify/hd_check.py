import json,subprocess,sys,primer3,statistics as st
rows=json.load(open("tm_rows.json"))
seqs=sorted({r['seq'] for r in rows})
out=subprocess.run([sys.argv[1]],input="\n".join(seqs),capture_output=True,text=True).stdout
res=[json.loads(l) for l in out.splitlines()]
kw=dict(mv_conc=50,dv_conc=3,dntp_conc=0.8,dna_conc=400)
ours_tm=[];p3_tm=[]
H=[];D=[]
for r in res:
    s=r['seq']
    p3tm=primer3.calc_tm(s,tm_method='santalucia',salt_corrections_method='owczarzy',**kw)
    r['p3tm']=round(p3tm,2); r['dtm']=round(r['tm']-p3tm,2)
    r['p3gc']=round(100*sum(c in 'GC' for c in s)/len(s),1)
    hp=primer3.calc_hairpin(s,**kw); hd=primer3.calc_homodimer(s,**kw)
    r['p3hairpinDg']=round(hp.dg/1000,2); r['p3hairpinTm']=round(hp.tm,1)
    r['p3homodimerDg']=round(hd.dg/1000,2)
json.dump(res,open("hd_rows.json","w"))
print("n",len(res),"max|dTm|",max(abs(r['dtm']) for r in res),"max|dGC|",max(abs(r['gc']-r['p3gc']) for r in res))
def corr(a,b):
    ma,mb=st.mean(a),st.mean(b);num=sum((x-ma)*(y-mb) for x,y in zip(a,b));return num/(sum((x-ma)**2 for x in a)**.5*sum((y-mb)**2 for y in b)**.5)
for k,p in (("hairpinDg","p3hairpinDg"),("selfDimerDg","p3homodimerDg")):
    a=[r[k] for r in res];b=[r[p] for r in res]
    print(k,"pearson",round(corr(a,b),3),"mean ours",round(st.mean(a),2),"mean p3",round(st.mean(b),2),"max|d|",max(abs(x-y) for x,y in zip(a,b)))
    # flag agreement at design limits: hairpin dG < -2 (kcal) ; dimer < -6
    for thr in ((-1,-2,-3) if k=="hairpinDg" else (-3,-5,-6)):
        agree=sum((x<thr)==(y<thr) for x,y in zip(a,b));print("  flag dG<",thr,"agree",agree,"/",len(a),"ours-only",sum(x<thr and not y<thr for x,y in zip(a,b)),"p3-only",sum(y<thr and not x<thr for x,y in zip(a,b)))
