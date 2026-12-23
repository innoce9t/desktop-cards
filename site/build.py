"""Copies this page into the portfolio with a content hash in every file name (the site caches files for a long time).
Usage: python build.py <portfolio folder> <folder with the images and video>"""
import hashlib, os, re, shutil, sys
here=os.path.dirname(os.path.abspath(__file__)); out=os.path.join(sys.argv[1],'public','desktopcards'); media=sys.argv[2]
shutil.rmtree(out,ignore_errors=True); os.makedirs(out)
html=open(os.path.join(here,'index.html'),encoding='utf-8').read()
def put(m):
    n=m[1]
    if n=='size': return '%.1f MB'%(os.path.getsize(os.path.join(media,'MyFences.exe'))/1e6)
    p=os.path.join(here,n); p=p if os.path.exists(p) else os.path.join(media,n)
    b=open(p,'rb').read(); a,e=n.rsplit('.',1); h=f'{a}.{hashlib.sha256(b).hexdigest()[:10]}.{e}'
    open(os.path.join(out,h),'wb').write(b); return '/desktopcards/'+h
open(os.path.join(out,'index.html'),'w',encoding='utf-8',newline='\n').write(re.sub(r'\{\{([\w.]+)\}\}',put,html))
print(sorted(os.listdir(out)))
