import sys,numpy as np
from PIL import Image
def rows(path,x0,x1,y0=0,y1=None,thr=40):
    im=np.asarray(Image.open(path).convert('RGB')).astype(int)
    H=im.shape[0]; y1=y1 or H//2
    reg=im[y0*2:y1*2,x0*2:x1*2]
    bg=np.median(reg.reshape(-1,3),axis=0)
    d=np.abs(reg-bg).sum(axis=2).max(axis=1)>thr
    out=[];s=None
    for i,v in enumerate(d):
        if v and s is None:s=i
        if not v and s is not None: out.append((y0+s/2,y0+i/2));s=None
    return out
if __name__=='__main__':
    p=sys.argv[1];x0,x1=int(sys.argv[2]),int(sys.argv[3])
    print([(round(a,1),round(b,1)) for a,b in rows(p,x0,x1)])
