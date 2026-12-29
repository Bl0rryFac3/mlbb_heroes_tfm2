"""Build TFM2 view atlases from the owner's 32 unmodified PNG sprite sheets.
Run from the editable source with Python 3 and Pillow. An incomplete art import fails before changing files.
"""
from pathlib import Path
import argparse,csv,json,hashlib,math,shutil
from PIL import Image
P=Path(__file__).resolve().parents[1]
arg=argparse.ArgumentParser()
arg.add_argument('folder',nargs='?',type=Path,default=P/'source/yin')
arg.add_argument('--install',type=Path,help='also copy generated files to an unpacked 1.1.273 mod')
opt=arg.parse_args()
def load(p):return json.loads((P/p).read_text(encoding='utf-8-sig'))
outputs=set()
def save(p,data):
 p=P/p;outputs.add(p);p.parent.mkdir(exist_ok=True,parents=True)
 if isinstance(data,Image.Image):data.save(p)
 elif isinstance(data,bytes):p.write_bytes(data)
 else:p.write_text((data if isinstance(data,str) else json.dumps(data,indent=2,ensure_ascii=False))+'\n',encoding='utf8')
rows=list(csv.reader((P/'source/yin/YIN_ASSET_MAP.csv').open(encoding='utf-8-sig')))[1:]
assert len(rows)==32
for r in rows:
 p=opt.folder/r[0]
 if not p.exists() or hashlib.sha256(p.read_bytes()).hexdigest()!=r[-1]:raise ValueError('Missing or changed source: '+str(p))
 im=Image.open(p)
 assert im.size==tuple(map(int,r[2].split('×'))) and 'A' in im.getbands(),r[0]
for r in rows:
 f=opt.folder/r[0];to=P/'source/yin'/r[0]
 if f.resolve()!=to.resolve():shutil.copyfile(f,to)
def blank(w,h):return Image.new('RGBA',(w,h))
def original(idx):
 r=rows[idx];img=Image.open(opt.folder/r[0]).convert('RGBA')
 w,h=map(int,r[3].split('×'));n=int(r[5])
 cells=[]
 for i in range(n):
  x=i%(img.width//w)*w;y=i//(img.width//w)*h
  sub=img.crop((x,y,x+w,y+h));assert sub.getbbox(),r[0]
  if idx==4:
   frame=blank(72,72);frame.paste(sub,(17,13));sub=frame
  cells.append(sub)
 return cells
def rect(i,w,h,cols):return dict(x=i%cols*w,y=i//cols*h,w=w,h=h)
def clip(dd):return dict(frames=[dict(duration=t,data=d)for t,d in dd])
def atlas(path,cells,anchor,ticks,delay,carrier=False):
 w,h=cells[0].size;n=len(cells);cols=math.ceil(math.sqrt(n+1))
 img=blank(w*cols,h*math.ceil((n+1)/cols))
 rr=[rect(i,w,h,cols)for i in range(n+1)]
 for d,cell in zip(rr,cells):img.paste(cell,(d['x'],d['y']))
 if carrier:
  anims={name:clip([(1/60,rr[-1])]) for name in ['main','run','attack','hit','skill','skill2','ult','dead']}
  anims['idle']=clip([(.00006,rr[0]),(86400,rr[-1])])
 else:
  anims={'main':clip([(ticks/n/60,r)for r in rr[:-1]]+[(1/60,rr[-1])])}
  for i in range(n):anims['f'+str(i)]=clip([(delay/60,rr[i]),(1/60,rr[-1])])
 save(path+'#sheet.png',img)
 save(path+'#anim.fanim',dict(anchor_x=.5,anchor_y=anchor,anims=anims))
def pixels(im):
 w,h=im.size
 out=[f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" shape-rendering="crispEdges">']
 for y in range(h):
  x=0
  while x<w:
   c=im.getpixel((x,y));i=x;x+=1
   while x<w and im.getpixel((x,y))==c:x+=1
   if c[3]:out.append(f'<rect x="{i}" y="{y}" width="{x-i}" height="1" fill="#{bytes(c[:3]).hex()}" fill-opacity="{c[3]/255:.3f}"/>')
 return ''.join(out)+'</svg>'
assets={}
effects=[]
def effect(name,tag,z):
 effects.append(dict(type='Animation',name='mlbb_yin_'+name+('' if tag=='main' else '_'+tag[1:]),anim='asset/mlbb_heroes/effects/yin_'+name,tag=tag,z=z,is_follow=False))
def register(key,cells,anchor,z,len_ticks,delay,sample=True,full=True):
 assets[key]=cells
 for sign in 'rl':
  name=key+'_'+sign
  frames=cells if sign=='r' else [c.transpose(Image.Transpose.FLIP_LEFT_RIGHT)for c in cells]
  atlas('effects/yin_'+name,frames,anchor,len_ticks,delay)
  if full:effect(name,'main',z)
  if sample:
   for i in range(len(cells)):effect(name,'f'+str(i),z)
for idx,key in enumerate('yin_idle yin_run yin_attack yin_skill yin_enhanced yin_skill2 yin_ult yin_hit yin_dead lieh_idle lieh_run lieh_attack lieh_skill lieh_skill2 lieh_hit lieh_dead'.split()):
 actor,name=key.split('_')
 cells=original(idx)
 anchor=58/72
 register(key,cells,anchor,1,42,2,name!='dead',name=='dead')
 if idx==0:
  atlas('sprite/yin_carrier',cells[:1],anchor,0,0,True)
  for i,c in enumerate(cells):save(f'icons/yin_draft_idle_{i}.svg',pixels(c))
for i in range(1,17):
 if i==12:continue # R14 has its own floor and independently sampled rim
 cells=original(15+i)
 register('fx'+str(i),cells,.5,0 if i in (2,6,7,14) else 3,{1:8,4:6,8:18,14:12,15:6}.get(i,9),4 if i in (2,9,10) else 2,i in (2,3,6,7,9,10),i not in (2,3,6,7,9,10))
for name,key in [('attack','fx1'),('passive','fx2'),('skill','fx5'),('skill2','fx7'),('ult','fx9'),('portrait','yin_idle')]:
 cells=assets[key];im=cells[0] if name=='portrait' else max(cells,key=lambda c:sum(c.getchannel('A').getdata()))
 if name=='portrait':
  w,h=im.size;im=im.crop((w//2-19,h-59,w//2+20,h-17))
 else:
  # Center the original pixels with a two-pixel margin for the skill bar.
  im=im.crop(im.getchannel('A').getbbox());side=max(im.size)+4
  tile=blank(side,side);tile.paste(im,((side-im.width)//2,(side-im.height)//2));im=tile
 save('icons/mlbb_yin_'+name+'.png',im)
base=load('champion/mlbb_paquito.data_champion')
base.update(id='mlbb_yin',sprite='asset/mlbb_heroes/sprite/yin_carrier',passive={'passive_ref':'mlbb_heroes:yin_passive'},view_buffs=[],view_effects=effects,skill_icons=['asset/mlbb_heroes/icons/mlbb_yin_'+n for n in ('skill','skill2','ult')])
base['stat'].update(hp=830,attack=104,defence=29,magic_resistance=21)
base['growth'].update(hp=99,attack=6)
for name,ref,duration,timing,cd,reach,cast in [('attack','basic',20,8,58,22000,'Targeting'),('skill','skill',6,1,480,58000,'Position'),('skill2','skill2',18,1,540,58000,'Position'),('ult','ult',30,1,2160,32000,'Targeting')]:
 a=base[name]
 a.update(duration=duration,start_timing=timing,cooltime=cd,range=reach,casting_type=cast,effect={'type':'Native','effect_ref':'mlbb_heroes:yin_'+ref},description='#asset/base/text/champion?description.mlbb_yin.'+name)
save('champion/mlbb_yin.data_champion',base)
style=load('style/champion_view.champion_view')
style['entries']['mlbb_yin']=dict(face=dict(x=0,y=-38),center=dict(x=0,y=-20),banpick_center=dict(x=0,y=-12))
save('style/champion_view.champion_view',style)
from default_media import apply
outputs.update(apply("yin"))
if opt.install:
 assert load(opt.install.resolve()/'mod.mod_info')['version']=='1.1.273'
 for p in sorted(outputs):
  to=opt.install/p.relative_to(P);to.parent.mkdir(exist_ok=True,parents=True);shutil.copy2(p,to)
print('OWNER ORIGINALS',len(effects),'view bindings',len(outputs),'files')
