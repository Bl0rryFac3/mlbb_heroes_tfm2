"""Pack the owner's Gusion cells and the 16 directions used by the skill renderer."""
from pathlib import Path
from PIL import Image
import hashlib, io, json, zipfile
ROOT=Path(__file__).resolve().parents[1]
ART=ROOT/'source/gusion'
IN=ART/'rework_282'
FX=ROOT/'effects'
def dump(p,v):
    p.write_text(json.dumps(v,indent=2,ensure_ascii=False)+'\n',encoding='utf8')
def meta(x=.5,y=.5):
    return dict(anims={},anchor_x=x,anchor_y=y)
def frame(x,y,w,h,t):
    return dict(duration=t/1000,data=dict(x=x,y=y,w=w,h=h))
def cells(p,w,h):
    a=Image.open(p).convert('RGBA')
    assert a.width%w==0 and a.height%h==0
    return [a.crop((x,y,x+w,y+h)) for y in range(0,a.height,h) for x in range(0,a.width,w)]
# All indices in the manifest are one based. Times in milliseconds. Hand contact
# follows sim time. Tracks may be interrupted, never hold an input to finish art.
BODY=[
 ('idle','idle',[105,105,105,105,120,105,105,105,105],None,0),
 ('run','walk',[37]*12+[36],None,0),
 ('attack','basicattack',[33,33,33,34,38,32,33,33,33,36,40,45,44],5,8),
 ('skill','skill1throw',[25,25,31,25,24,23,24,28,31,32,33,33,33],3,3),
 ('skill_recast','skill1dash',[14,16,20,22,14,12,11,11,10,10,10,10,10],4,0),
 ('skill2','skill2throw',[10,11,12,42,37,37,37,37,37,38,40,45,50],4,2),
 ('skill2_recall','skill2recall',[16,17,30,36,36,36,36,36,36,36,36,25,24],3,0),
 ('ult','ult',[50,35,21,21,20,20,20,20,20,24,55,80,114],2,3),
 ('hit','hit',[20]*9,None,0),('dead','death',[64,64,72,84,94,94,100,108,170],None,0)]
guides={'attack':(62,34),'skill':(55,34),'skill2':(48,33),'skill2_recall':(48,33),'skill_recast':(48,37),'ult':(36,54)}
man={'cell':[72,72],'pivot':[34,55],'orientation':'right. row major. Ground at row 55, boot baseline 56.','actions':{},'effects':{},'originals':{}}
for f in sorted(IN.iterdir()):
    man['originals'][f.name]=hashlib.sha256(f.read_bytes()).hexdigest()
body=Image.new('RGBA',(13*72,len(BODY)*72))
a=meta(34.5/72,56/72)
for row,(tag,stem,ms,event,tick) in enumerate(BODY):
    file=IN/f'gusion-{stem}.png'
    frames=cells(file,72,72)
    n=len(ms)
    assert all(f.getbbox() for f in frames[:n]) and all(not f.getbbox() for f in frames[n:])
    assert len({f.tobytes() for f in frames[:n]})==n
    # Explicit boot registration only for grounded poses. Keep the authored
    # elevation on the ultimate and the fall. No independent bounding-box centering.
    dy={'run':[0,0,0,0,1,0,-1,-2,-2,-2,-1,0,0],
        'hit':[0,0,0,0,0,-1,0,0,0]}.get(tag,[0]*n)
    for i,f in enumerate(frames[:n]):
        box=f.getbbox()
        assert box[1]+dy[i]>=0 and box[3]+dy[i]<=72
        body.paste(f,(i*72,row*72+dy[i]),f.getchannel("A").point(lambda x: 255 if x else 0))
    a['anims'][tag]={'frames':[frame(j*72,row*72,72,72,t) for j,t in enumerate(ms)]}
    man['actions'][tag]=dict(file=file.name,size=Image.open(file).size,poses=n,padding=list(range(n+1,len(frames)+1)),durations=ms,length_ms=sum(ms),event_pose=event,event_ms=sum(ms[:event-1]) if event else None,host_tick=tick,dy=dy,art_guide_xy=guides.get(tag),source_boxes=[f.getbbox() for f in frames])
body.save(ART/'gusion_282.png')
(ROOT/'sprite/gusion#sheet.png').write_bytes((ART/'gusion_282.png').read_bytes())
dump(ROOT/'sprite/gusion#anim.fanim',a)
dump(ART/'gusion_282.json',a)
def effect(name,frames,t,anchor=.5):
    w,h=frames[0].size
    sheet=Image.new('RGBA',(w*len(frames),h)); data=meta(.5,anchor)
    for i,f in enumerate(frames):sheet.paste(f,(i*w,0))
    sheet.save(FX/f'gusion_{name}#sheet.png')
    data['anims']['effect']={'frames':[frame(i*w,0,w,h,t) for i in range(len(frames))]}
    dump(FX/f'gusion_{name}#anim.fanim',data)
    man['effects'][name]=dict(cell=[w,h],poses=len(frames),ms=t,anchor=[.5,anchor])
def authored(prefix,w,h):
    file=next(IN.glob(prefix+'_*.png'))
    seq=cells(file,w,h)
    assert len(seq)==9
    return seq
rune=authored('01',40,112)
effect('passive_rune',rune,85,1)
effect('empowered_hit',authored('02',40,42)[:8],28)
effect('s1_mark',authored('04',40,80)[:7],94,1)
trail=authored('05',208,26)
effect('dash_trail',trail,20)
effect('ult_arrival',authored('07',64,41),38)
for n in range(1,5):
    poses=[]
    for f in rune:
        a=Image.new('RGBA',(40,102))
        jewel=f.crop((8,2,32,26)).resize((8,8),Image.Resampling.NEAREST)
        for j in range(n):a.paste(jewel,(20-5*n+10*j,7))
        poses.append(a)
    effect('pips'+str(n),poses,85,1)
with zipfile.ZipFile(IN/'Gusion_VFX_Starting_Frames.zip') as z:
    assert z.testzip() is None
    dagger=Image.open(io.BytesIO(z.read('pngs/03_gusion_s1_projectile.png'))).convert('RGBA')
    streak=Image.open(io.BytesIO(z.read('pngs/06_gusion_s2_streak.png'))).convert('RGBA')
for tag,f in [('s1_projectile',dagger),('s2_streak',streak)]:
    effect(tag,[f],34)
    f.save(FX/f'gusion_{tag}.png')
def oriented(img,w,h,side,i,opacity):
    f=img.resize((w,h),Image.Resampling.NEAREST)
    a=Image.new('RGBA',(side,side))
    a.paste(f,((side-w)//2,(side-h)//2))
    a.putalpha(a.getchannel('A').point(lambda x:round(x*opacity)))
    return a.rotate(-22.5*i,resample=Image.Resampling.NEAREST)
for i in range(16):
    for name,w,h,t,alpha in [('blade',20,9,18,.91),('spike',31,13,18,1),('rest',15,7,100,.71)]:
        effect(f'{name}_{i}',[oriented(dagger,w,h,36,i,alpha)],t)
    effect(f'trail_{i}',[oriented(f,62,9,66,i,.58) for f in trail[:6]],17)
c=ROOT/'champion/mlbb_gusion.data_champion'
d=json.loads(c.read_text())
d['view_effects']=[e for e in d['view_effects'] if not e['name'].startswith('gus_') and e['name']!='mlbb_gusion_dash_trail']
for tag in ('blade','spike','rest','trail'):
    for i in range(16):
        d['view_effects'].append(dict(type='Animation',name=f'gus_{tag}_{i}',anim=f'asset/mlbb_heroes/effects/gusion_{tag}_{i}',tag='effect',z=-1 if tag=='trail' else 2,is_follow=False))
d['view_buffs']=[e for e in d['view_buffs'] if e['name']=='mlbb_heroes_gusion_s1_mark']
for n in range(1,5):
    d['view_buffs'].append(dict(type='Animated',name=f'gus_pips{n}',anim=f'asset/mlbb_heroes/effects/gusion_pips{n}',tag='effect',z=3))
dump(c,d)
dump(ART/'manifest.json',man)
print('Gusion',len(man['originals']),sum(x['poses'] for x in man['actions'].values()),[(k,v['length_ms']) for k,v in man['actions'].items()])
