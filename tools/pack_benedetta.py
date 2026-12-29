"""Rebuild the owner's Benedetta assets from source/benedetta. Requires Pillow and ffmpeg."""
from pathlib import Path
import hashlib
ROOT=Path(__file__).resolve().parents[1]
from build_popol_preview import svg
from PIL import Image, ImageOps
import json,subprocess,math
SRC=ROOT/'source/benedetta'
ID='mlbb_benedetta'
N=Image.Resampling.NEAREST
views=[];buffs=[];audit={'source_facing':'right','foot':[36,61],'chest':[36,35],'body':{},'fx':{}}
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
 views.append(dict(type='Animation',name='bene_'+name,anim=ref,tag=tag,z=z,is_follow=False))
def fx(name,clips,pivot,z=3):
 ref=pack('effects','bene_'+name,clips,pivot)
 for tag in clips:view(tag,ref,tag,z)
def body():
 anim={}
 for tag,stem,ticks in [
 ('idle','idle',[7]*9),('run','walk',[4]*13),('hit','hit',[1]*8+[2]),('dead','death',[5]*8+[60]),
 ('attack','basicattack',[1,1,1,1,1,1,1,1,2,2,2,3,3]),
 ('moving','optionalmovinghold',[4]*9),('hold','swordout',[4]*9),
 ('sprint','optionalrun',[3]*9),('slash','swordoutslash',[1]*7+[2,5]),
 ('back','backstep',[1]*7+[2,3]),('return','returnslash',[1]*7+[2,3]),
 ('brace','guardentry',[1]*9),('guard','guardhold',[4]*8+[8]),
 ('stab','counterthrust',[1]*6+[2,2,2]),('prep','ultalectoprep',[1]*7+[2,2]),
 ('dash','ultalectodash',[1]*7+[2,3]),('land','ultalectoland',[1]*9)]:
  name='bene-'+stem
  frames=split(name,(72,72),len(ticks),audit['body'])
  audit['body'][name].update(tag=tag,ticks=ticks)
  if tag=='dash': frames=frames[2:];ticks=[1,2,2,2,2,2,1]
  for side,ims in [('r',frames),('l',[ImageOps.mirror(x)for x in frames])]:
   anim[tag+side]=ims,ticks
 ref=pack('effects','bene_body',anim,(36,61))
 for tag in anim:buffs.append(dict(type='Animated',name='be_body_'+tag,anim=ref,tag=tag,z=1))
 idle=anim['idler'][0][0]
 for i,x in enumerate(anim['idler'][0]):(ROOT/f'icons/benedetta_draft_idle_{i}.svg').write_text(svg(x.crop((6,5,66,59))))
 empty=blank(72,72)
 carrier={k:([empty],[1])for k in ['main','run','hit','attack','skill','skill2','ult']}
 carrier.update(idle=([idle,empty],[1,1]),dead=anim['deadr'])
 pack('sprite','benedetta_carrier',carrier,(36,61))
 f=ROOT/'sprite/benedetta_carrier#anim.fanim';data=json.loads(f.read_text())
 for d,t in zip(data['anims']['idle']['frames'],[.000001,86400.]):d['duration']=t
 write(f,data)
 idle.crop((10,8,62,60)).save(ROOT/'icons/mlbb_benedetta_portrait.png')
 anim['attackr'][0][6].crop((20,7,68,55)).save(ROOT/'icons/mlbb_benedetta_attack.png')
def art(n):
 p=next((SRC/'received').glob('%02d_*.png'%n))
 return split(p.stem,(144 if n in [10,12] else 72,72),8 if n==12 else 9,audit['fx'])
def meter():
 # ABI 13 centers Animated view buffs even for out-of-range anchor_y.
 # Use transparent space below the blade to clear the sword arm and face.
 from PIL import ImageDraw
 values={}
 for i in range(1,7):
  seq=[]
  for c in ['#88ffec','#ffffff'] if i==6 else ['#35d4c5']:
   im=blank(28,78);d=ImageDraw.Draw(im)
   d.polygon([(1,3),(4,3),(4,1),(6,1),(6,2),(21,2),(26,4),(21,6),(6,6),(6,7),(4,7),(4,5),(1,5)],fill='#061925')
   d.line((2,4,5,4),fill='#e3b287');d.line((5,2,5,6),fill='#eedbb1')
   d.rectangle((7,3,21,5),fill='#304a5d')
   for x in range(min(5,i)):d.rectangle((7+3*x,3,8+3*x,5),fill=c)
   if i==6:
    d.line((7,3,21,3),fill='#efffff');d.polygon([(21,3),(24,4),(21,5)],fill=c)
   seq.append(im)
  values[str(i)]=(seq,[10]*len(seq))
 ref=pack('effects','bene_meter',values,(14,39))
 for tag in values:buffs.append(dict(type='Animated',name='be_meter_'+tag,anim=ref,tag=tag,z=6))
def effects():
 # A stationary, tinted copy of the shadow-cut sheet. The carrier alone owns the actor.
 ghost=split('bene-shadowcut',(72,72),9,audit['body'])
 for x in ghost:
  a=x.getchannel('A');x.paste(ImageOps.colorize(x.convert('L'),'#081638','#91fff1'));x.putalpha(a.point(lambda v:v*3//4))
 fx('shadow',{'shadowr':(ghost,[2]*9),'shadowl':([ImageOps.mirror(x) for x in ghost],[2]*9)},(36,61),0)
 for n,tag,t in [(2,'ready',2),(6,'brace',5),(7,'block',1),(11,'cut',1)]:
  fx(tag,{tag:(art(n),[t]*9)},(36,56 if n!=11 else 36),3)
 for n,tag in [(1,'edge'),(3,'trail'),(4,'fan'),(5,'return'),(8,'stab'),(9,'dash'),(10,'field'),(12,'fade')]:
  frames=art(n)
  for size,width in ([('long',100),('short',56)] if n in (10,12) else [('',72)]):
   seq=[];px=132 if n in (10,12) else 108
   for im in frames:
    x=blank(px,px)
    if n in (10,12):im=im.crop((12,21,132,51)).resize((width,46),N)
    off={4:21,8:22,9:12,5:17,3:-8}.get(n,0)
    x.paste(im,((px-im.width)//2+off,(px-im.height)//2))
    seq.append(x)
   if n==10:seq=seq+[seq[-1]]
   ticks=[2,2,2,2,2,2,2,2,2,132] if n==10 else [1]*len(seq)
   clips={tag+size+str(k):([im.rotate(-22.5*k,resample=N) for im in seq],ticks) for k in range(16)}
   fx(tag+size,clips,(px//2,px//2+(0 if n in (10,12) else 19)),0 if n in (10,12) else 2)
def media():
 override=ROOT/'mod.override_info';entries=json.loads(override.read_text())
 for key,stem in zip(['passive','skill','skill2','ult'],['passive','skill-1','skill-2','skill-3']):
  im=Image.open(SRC/'media'/f'{stem}.webp').convert('RGBA');assert im.width>=48
  im.save(ROOT/'icons'/f'{ID}_{key}.png')
 for tag,num in zip(['basic','skill','skill2','ult'],['004','016','002','018']):
  name=ID+'_voice_'+tag;clip='mlbb_heroes_clip_'+name
  d=ROOT/'sound/sfx'
  subprocess.run(['ffmpeg','-v','error','-y','-i',str(SRC/'media'/f'vo_1971_{num}.mp3'),'-ac','1','-ar','44100','-acodec','pcm_s16le',str(d/(clip+'.wav'))],check=True)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
 write(override,entries)
def main():
 body();meter();effects();media()
 d=json.loads((ROOT/'champion/mlbb_nolan.data_champion').read_text().replace('nolan','benedetta').replace('mlbb_heroes:mlbb_benedetta_passive','mlbb_heroes:benedetta_passive'))
 d.update(sprite='asset/mlbb_heroes/sprite/benedetta_carrier',view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=810,attack=90,magic_power=0,defence=24,magic_resistance=21,move_speed=1120,hp_regen=6,crit_chance=0)
 d['growth'].update(hp=96,attack=6,magic_power=0,defence=4,magic_resistance=3,move_speed=5,hp_regen=0)
 for k,cd,dur,start,r in [('attack',56,20,7,24000),('skill',420,24,0,31000),('skill2',720,60,0,31500),('ult',1680,28,0,50000)]:
  d[k].update(cooltime=cd,duration=dur,start_timing=start,range=r,can_use_with_move=False,effect={'type':'Native','effect_ref':'mlbb_heroes:benedetta_'+k})
 write(ROOT/'champion/mlbb_benedetta.data_champion',d);write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
