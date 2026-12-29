"""Rebuild only Estes from the owner's 14-file set. Run from any directory."""
import hashlib
import io
import json
from pathlib import Path
import zipfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ART = ROOT / "source/estes"
IN = ART / "resprite_281"
FX = ROOT / "effects"
# Source poses are one-based in the manifest. In game, one tick is 1/60 s.
# Do not crop or re-centre body frames. The little free quill on S2 is authored.
BODY = [
    ("idle", "idle", [112]*9, None),
    ("run", "walk", [38]*13, None),
    ("attack", "basicattack", [22,20,20,20,18,25,25,25,25,28,29,32,44], 6),
    ("skill", "skill1", [16,17,22,24,32,34,36,36,36,36,36,36,39], 2),
    ("skill2", "skill2", [16,17,17,24,28,32,34,34,34,34,34,34,28,18,16], 3),
    ("ult", "ult", [20,20,26,45,60,65,68,68,68,68,68,62,62], 4),
    ("hit", "hit", [24,24,30,26,24,22,20,20,20], None),
    ("dead", "death", [72,72,80,88,92,96,100,120,560], None),
]
# S2 returns through the early quill lift and neutral frame after the final pose.
SFX = [('basic_projectile','01',32,16,40),('passive_proc','02',72,64,34),
       ('domain','04',128,128,88),('moon_back','05',72,72,92)]

def dump(p, x):
    p.write_text(json.dumps(x, ensure_ascii=False, indent=2)+'\n',encoding='utf-8')

def entry(x,y,w,h,ms):
    return {'duration':ms/1000,'data':dict(x=x,y=y,w=w,h=h)}

def meta(x,y):
    return dict(anims={},anchor_x=x,anchor_y=y)

def cells(p,w,h):
    im=Image.open(p).convert('RGBA')
    assert im.width%w==im.height%h==0
    return [im.crop((x,y,x+w,y+h)) for y in range(0,im.height,h) for x in range(0,im.width,w)]

def pack():
    manifest={'originals':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(IN.iterdir()) if p.is_file()},
              'cell':[72,72],'pivot':[36,56],'layout':'row-major, facing right','actions':{},'effects':{}}
    body=Image.new('RGBA',(13*72,8*72))
    anim=meta(.5,56/72)
    for row,(tag,stem,ms,event) in enumerate(BODY):
        p=IN/f'estes-{stem}.png'
        fs=cells(p,72,72)
        n=9 if tag in ('idle','hit','dead') else 13
        assert len(fs) in (9,16) and all(f.getbbox() for f in fs[:n]) and not any(f.getbbox() for f in fs[n:])
        assert len({f.tobytes() for f in fs[:n]})==n
        for j,f in enumerate(fs[:n]):
            box=f.getbbox()
            assert min(box[:2])>0 and max(box[2:])<72
            body.paste(f,(j*72,row*72))
        order=list(range(1,n+1))+([2,1] if tag=='skill2' else [])
        assert len(order)==len(ms)
        anim['anims'][tag]={'frames':[entry((j-1)*72,row*72,72,72,t) for j,t in zip(order,ms)]}
        manifest['actions'][tag]=dict(file=p.name,source_count=n,poses=order,ms=ms,event_tick=event,
            transparent_padding=list(range(n+1,len(fs)+1)),bounds_exclusive=[f.getbbox() for f in fs[:n]])
    body.save(ART/'estes_atlas.png')
    (ROOT/'sprite/estes#sheet.png').write_bytes((ART/'estes_atlas.png').read_bytes())
    dump(ROOT/'sprite/estes#anim.fanim',anim)
    dump(ART/'estes_atlas.json',anim)
    for tag,prefix,w,h,ms in SFX:
        p=next(IN.glob(prefix+'_*.png'))
        fs=cells(p,w,h)
        assert len(fs)==9 and all(f.getbbox() for f in fs)
        if tag=='domain':
            assert len(set(f.getbbox() for f in fs))==1
        # The owner animated the rear light 15 px below the seed in its 72px cell.
        fx=meta(.5,51/72 if tag=='moon_back' else .5)
        fx['anims'][tag]={'frames':[entry(i%3*w,i//3*h,w,h,ms) for i in range(9)]}
        (FX/f'estes_{tag}#sheet.png').write_bytes(p.read_bytes())
        dump(FX/f'estes_{tag}#anim.fanim',fx)
        manifest['effects'][tag]=dict(file=p.name,cell=[w,h],ms=ms,count=9,bounds_exclusive=[f.getbbox() for f in fs])
    with zipfile.ZipFile(IN/'Estes_VFX_Starting_Frames.zip') as z:
        for src,dst,size in [('wire/estes_link_wire#sheet.png','link_wire#sheet',(576,48)),
                             ('wire/estes_link_repeat_48x8.png','link_repeat',(48,8)),
                             ('pngs/06_estes_moon_top.png','moon_top#sheet',(64,80))]:
            b=z.read(src)
            assert Image.open(io.BytesIO(b)).size==size
            (FX/f'estes_{dst}.png').write_bytes(b)
            manifest['effects'][dst]=dict(member=src,size=size)
    wire=meta(.5,.5)
    for i in range(12):
        wire['anims']['wire_'+str(i)]={'frames':[entry(48*i,0,48,48,42)]}
    dump(FX/'estes_link_wire#anim.fanim',wire)
    moon=meta(.5,1)
    moon['anims']['moon_top']={'frames':[entry(0,0,64,80,1000)]}
    dump(FX/'estes_moon_top#anim.fanim',moon)
    dump(ART/'asset_manifest.json',manifest)
    print('Estes',body.size,[(k,len(v['frames']),round(sum(f['duration'] for f in v['frames'])*1000)) for k,v in anim['anims'].items()])

if __name__=='__main__':
    pack()
