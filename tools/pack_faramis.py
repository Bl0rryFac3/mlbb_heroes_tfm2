"""Rebuild the owner's Faramis assets from source/faramis. Requires Pillow and ffmpeg."""
from pathlib import Path
import hashlib
ROOT=Path(__file__).resolve().parents[1]
from build_popol_preview import svg
from PIL import Image, ImageOps
import json,subprocess,math
SRC=ROOT/'source/faramis'
ID='mlbb_faramis'
N=Image.Resampling.NEAREST
views=[];buffs=[];audit={'source_facing':'right','foot':[36,58],'chest':[36,35],'body':{},'fx':{}}
blank=lambda w,h: Image.new('RGBA',(w,h))
def write(path, value):
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + '\n')


def split(name, cell, count, audit, *, source=SRC):
    path = source / 'received' / (name + '.png')
    image = Image.open(path).convert('RGBA')
    w, h = cell
    assert image.width % w == image.height % h == 0, name
    frames = [image.crop((x, y, x + w, y + h))
              for y in range(0, image.height, h) for x in range(0, image.width, w)]
    assert [i for i, frame in enumerate(frames) if frame.getbbox()] == list(range(count)), name
    audit[name] = dict(sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                       sheet=image.size, cell=cell, occupied=count, blank=len(frames) - count)
    return frames[:count]


def pack(folder, name, clips, pivot):
    frames = [frame for clip, _ in clips.values() for frame in clip]
    w, h = frames[0].size
    assert all(frame.size == (w, h) for frame in frames)
    columns = min(9, len(frames))
    sheet = Image.new('RGBA', (columns * w, (len(frames) + columns - 1) // columns * h))
    animations = {}
    i = 0
    for tag, (images, ticks) in clips.items():
        assert len(images) == len(ticks) and min(ticks) > 0, tag
        track = []
        for image, duration in zip(images, ticks):
            x, y = i % columns * w, i // columns * h
            sheet.paste(image, (x, y))
            track.append(dict(duration=duration / 60, data=dict(x=x, y=y, w=w, h=h)))
            i += 1
        animations[tag] = dict(frames=track)
    base = ROOT / folder / name
    sheet.save(str(base) + '#sheet.png', optimize=True)
    write(Path(str(base) + '#anim.fanim'), dict(anchor_x=pivot[0] / w, anchor_y=pivot[1] / h,
                                                anims=animations))
    return f'asset/mlbb_heroes/{folder}/{name}'


def view(name,ref,tag,z=3):
 views.append(dict(type='Animation',name='far_'+name,anim=ref,tag=tag,z=z,is_follow=False))
def fx(name,clips,pivot,z=3):
 ref=pack('effects','far_'+name,clips,pivot)
 for tag in clips:view(tag,ref,tag,z)
def body():
 anim={}
 for tag,stem,ticks in [
 ('idle','idle',[7]*9),('run','walk',[4]*13),('hit','hit',[2]*9),('dead','death',[5]*8+[60]),
 ('attack','basicattack',[2,1,1,1,1,2,2,1,1,2,2,2,2]),
 ('skill','skill1shadowstampedeentry',[1,1,1,2,2,2,1,1,1]),
 ('glide','skill1shadowglide',[4]*9),('pull','skill1recastandpull',[1,1,1,2,2,2,1,1,1]),
 ('skill2','skill2',[2,2,2,2,2,3,3,3,3]),('ult','ult',[1,1,1,2,2,2,1,1,1])]:
  name='faramis-'+stem
  frames=split(name,(72,72),len(ticks),audit['body'],source=SRC)
  audit['body'][name].update(tag=tag,ticks=ticks)
  for side,ims in [('r',frames),('l',[ImageOps.mirror(x)for x in frames])]:
   anim[tag+side]=ims,ticks
   if tag=='attack':anim['release'+side]=ims[6:],ticks[6:]
   if tag=='skill2':anim['fanend'+side]=ims[5:],ticks[5:]
 ref=pack('effects','far_body',anim,(36,58))
 for tag in anim:buffs.append(dict(type='Animated',name='far_body_'+tag,anim=ref,tag=tag,z=1))
 idle=anim['idler'][0][0]
 for i,x in enumerate(anim['idler'][0]):(ROOT/f'icons/faramis_draft_idle_{i}.svg').write_text(svg(x.crop((6,5,66,59))))
 empty=blank(72,72)
 carrier={k:([empty],[1])for k in ['main','run','hit','attack','skill','skill2','ult']}
 carrier.update(idle=([idle,empty],[1,1]),dead=anim['deadr'])
 pack('sprite','faramis_carrier',carrier,(36,58))
 f=ROOT/'sprite/faramis_carrier#anim.fanim';data=json.loads(f.read_text())
 for d,t in zip(data['anims']['idle']['frames'],[.000001,86400.]):d['duration']=t
 write(f,data)
 idle.crop((10,8,62,60)).save(ROOT/'icons/mlbb_faramis_portrait.png')
 anim['attackr'][0][6].crop((20,7,68,55)).save(ROOT/'icons/mlbb_faramis_attack.png')
def art(n):
 p=next((SRC/'received').glob('%02d_*.png'%n))
 return split(p.stem,{7:(96,16),11:(144,72)}.get(n,(72,72)),{3:8,7:3,9:8}.get(n,9),audit['fx'],source=SRC)
def samples(seq,key,t):return {key+str(i):([a],[t])for i,a in enumerate(seq)}
def effects():
 ref=pack('effects','far_bolt',{'bolt':(art(1),[1]*9)},(36,36))
 for n,key,pivot,t,z in [(2,'soul',(36,40),3,3),(3,'absorb',(36,55),1,3),(6,'mark',(36,85),3,5),(11,'edge',(72,72),3,0),(12,'guard',(36,39),3,2)]:
  frames=art(n)
  if key=='mark':
   frames=[ImageOps.expand(x,border=(0,0,0,74),fill=0) for x in frames];pivot=(36,73)
  if n==11:frames=[x.resize((144,144),N)for x in frames]
  fx(key,samples(frames,key,t),pivot,z)
 for n,key,pivot,t in [(4,'shift',(36,50),1),(8,'impact',(36,55),1),(13,'break',(36,54),2)]:
  fx(key,{key:(art(n),[t]*9)},pivot)
 wake=art(5);fx('wake',{'waker':(wake,[1]*9),'wakel':([ImageOps.mirror(x) for x in wake],[1]*9)},(36,45),0)
 # The fan starts four pixels from the left edge. Rotate around the casting point.
 fan=art(9);clips={}
 for k in range(32):
  frames=[]
  for im in fan:
   x=blank(184,184);x.paste(im.crop((4,16,72,56)).resize((65,86),N),(92,49))
   frames.append(x.rotate(-k*360/32,resample=N))
  clips['fan'+str(k)]=(frames,[1]*6+[2,2])
 fx('fan',clips,(92,109))
 for n,key,side,dt in [(7,'thread',20,3),(10,'echo',28,1)]:
  tiles=art(n);clips={}
  for k in range(16):
   for i,x in enumerate(tiles if n==7 else tiles[:6]):
    f=x.resize((18,12),N) if n==7 else x.crop((22,22,50,50))
    z=blank(side,side);z.paste(f,((side-f.width)//2,(side-f.height)//2))
    clips[f'{key}{k}_{i}']=([z.rotate(-360*k/(32 if n==7 else 16),resample=N)],[dt])
  fx(key,clips,(side/2,side/2+18))
 # Tiny pixel digits next to one original soul glyph.
 digits='75557 26227 71747 71717 55711 74717 74757 71111 75757 75717'.split()
 meter={};glyph=art(2)[0].crop((30,24,43,36))
 for i in range(1,41):
  x=blank(32,88);left=6 if i<10 else 4;x.paste(glyph,(left,2))
  ink=[]
  for j,d in enumerate(str(i)):
   for r,row in enumerate(digits[int(d)]):
    for b in range(3):
     if int(row)&(4>>b):ink.append((left+14+j*4+b,5+r))
  for px,py in ink:
   for dx,dy in ((0,1),(0,-1),(1,0),(-1,0)):x.putpixel((px+dx,py+dy),(6,28,35,255))
  for pt in ink:x.putpixel(pt,(176,255,230,255))
  meter['count'+str(i)]=([x],[5])
 ref=pack('effects','far_count',meter,(16,44))
 for tag in meter:buffs.append(dict(type='Animated',name='far_'+tag,anim=ref,tag=tag,z=7))
 return ref
def media():
 override=ROOT/'mod.override_info';entries=json.loads(override.read_text())
 for key,stem in zip(['passive','skill','skill2','ult'],['passive','skill-1','skill-2','skill-3']):
  im=Image.open(SRC/'media'/f'{stem}.webp').convert('RGBA');assert im.width>=48
  im.save(ROOT/'icons'/f'{ID}_{key}.png')
 for tag,num in zip(['basic','skill','skill2','ult'],['022','020','014','015']):
  name=ID+'_voice_'+tag;clip='mlbb_heroes_clip_'+name
  d=ROOT/'sound/sfx'
  subprocess.run(['ffmpeg','-v','error','-y','-i',str(SRC/'media'/f'vo_1761_{num}.mp3'),'-ac','1','-ar','44100','-acodec','pcm_s16le',str(d/(clip+'.wav'))],check=True)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
 write(override,entries)
def main():
 body();bolt=effects();media()
 d=json.loads((ROOT/'champion/mlbb_helcurt.data_champion').read_text().replace('helcurt','faramis'))
 d.update(category='Util',tags=['AP','Range','Shield','CC'],sprite='asset/mlbb_heroes/sprite/faramis_carrier',view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=840,attack=76,magic_power=48,defence=22,magic_resistance=24,move_speed=1030,hp_regen=6,crit_chance=0)
 d['growth'].update(hp=94,attack=4,magic_power=9,defence=4,magic_resistance=3,move_speed=4,hp_regen=0)
 for k,cd,dur,start,r,mode,target in [('attack',90,20,8,60000,'Targeting','Enemy'),('skill',720,12,0,56000,'None','EnemyChampion'),('skill2',360,22,10,65000,'Position','EnemyWithoutTower'),('ult',2880,12,0,65000,'None','AllyChampion')]:
  d[k].update(cooltime=cd,duration=dur,start_timing=start,range=r,casting_type=mode,casting_target=target,can_use_with_move=k in ('skill','ult'),effect={'type':'Native','effect_ref':'mlbb_heroes:faramis_'+k})
 ang=json.loads((ROOT/'champion/mlbb_angela.data_champion').read_text())
 proj=ang['attack']['effect'];proj.update(name='far_bolt',speed=7400,y_offset=0)
 d['attack']['effect']={'type':'Combine','effects':[d['attack']['effect'],proj]}
 d['view_projectiles']=[dict(type='Animated',name='far_bolt',anim=bolt,tag='bolt',z=2,repeat=True)]
 write(ROOT/'champion/mlbb_faramis.data_champion',d);write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
