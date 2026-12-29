"""Rebuild the owner's Fredrinn assets from source/fredrinn. Requires Pillow and ffmpeg."""
from pathlib import Path
import hashlib
ROOT=Path(__file__).resolve().parents[1]
from build_popol_preview import svg
from PIL import Image, ImageOps
import json,subprocess,math
SRC=ROOT/'source/fredrinn'
ID='mlbb_fredrinn'
N=Image.Resampling.NEAREST
views=[];buffs=[];audit={'source_facing':'right','foot':[25,58],'chest':[25,34],'body':{},'fx':{}}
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
 views.append(dict(type='Animation',name='fred_'+name,anim=ref,tag=tag,z=z,is_follow=False))
def fx(name,clips,pivot,z=3):
 ref=pack('effects','fred_'+name,clips,pivot)
 for tag in clips:view(tag,ref,tag,z)
def body():
 anim={}
 for tag,stem,ticks in [
 ('idle','idle',[7]*9),('walk','walk',[4]*13),('hit','hit',[1]*8+[2]),('dead','death',[5]*8+[60]),
 ('basic','basicattack',[1]*7+[2,2,2,2,2,3]),
 ('long','extendedbasic',[2,2,2,1,2,2,3,3,3]),('lift','skill2liftingbasic',[1]*7+[6,7]),('both','optionalextendedliftingbasic',[1]*5+[2,4,4,5]),
 ('thrust','skill1piercingstrike',[3,3,2,2,2,3,3,4,4]),('dash','skill2braveassault',[2]*9),('pulse','energy eruption',[3,3,2,2,2,3,3,3,3]),
 ('raise','wrathlift',[3]*6+[4,5,7]),('slam','wrathslam',[4,4,2,1,1,1,1,1,1]),('recover','wrathrecover',[1]*6+[2]*3)]:
  name='fred-'+stem
  src=split(name,(72,72),len(ticks),audit['body'])
  audit['body'][name].update(tag=tag,ticks=ticks)
  frames=[]
  for im in src:
   x=blank(96,72);x.paste(im,(23,0));frames.append(x)
  for side,ims in [('r',frames),('l',[ImageOps.mirror(x)for x in frames])]:
   anim[tag+side]=ims,ticks
 ref=pack('effects','fred_body',anim,(48,60))
 for tag in anim:buffs.append(dict(type='Animated',name='fr_body_'+tag,anim=ref,tag=tag,z=1))
 idle=anim['idler'][0][0]
 for i,x in enumerate(anim['idler'][0]):(ROOT/f'icons/fredrinn_draft_idle_{i}.svg').write_text(svg(x.crop((18,5,78,59))))
 empty=blank(96,72)
 carrier={k:([empty],[1])for k in ['main','run','hit','attack','skill','skill2','ult']}
 carrier.update(idle=([idle,empty],[1,1]),dead=anim['deadr'])
 pack('sprite','fredrinn_carrier',carrier,(48,60))
 f=ROOT/'sprite/fredrinn_carrier#anim.fanim';data=json.loads(f.read_text())
 for d,t in zip(data['anims']['idle']['frames'],[.000001,86400.]):d['duration']=t
 write(f,data)
 idle.crop((22,8,74,60)).save(ROOT/'icons/mlbb_fredrinn_portrait.png')
 anim['basicr'][0][7].crop((36,7,84,55)).save(ROOT/'icons/mlbb_fredrinn_attack.png')
def art(n):
 p=next((SRC/'received').glob('%02d_*.png'%n))
 return split(p.stem,(96,96),8 if n in (2,4,7) else 9,audit['fx'])
def meter():
 from PIL import ImageDraw
 import io,zipfile
 values={}
 with zipfile.ZipFile(next((SRC/'received').glob('*.zip'))) as z:
  for n in range(5):
   source=Image.open(io.BytesIO(z.read(f'hud/combo_{n}.png'))).convert('RGBA')
   for mode in range(1+(n>0)+(n>=3)):
    for bar in range(13):
     im=blank(32,90);d=ImageDraw.Draw(im)
     im.paste(source,(3,1))
     if mode:d.line((4,8,8 if mode==1 else 20,8),fill='#abffff' if mode==1 else '#ffe180')
     if bar:
      d.rectangle((3,9,28,12),fill='#102537')
      d.rectangle((4,10,3+2*bar,11),fill='#67f1f6')
     values[f'{n}_{mode}_{bar}']=([im],[60])
 ref=pack('effects','fred_hud',values,(16,45))
 for tag in values:buffs.append(dict(type='Animated',name='fr_hud_'+tag,anim=ref,tag=tag,z=6))
def effects():
 for n in (1,7):
  art(n);audit['fx'][next(reversed(audit['fx']))]['skipped']='baked into body'
 for n,tag in [(2,'store'),(3,'restore'),(8,'ring'),(9,'taunt')]:
  seq=art(n)
  if n==9:
   frames=[]
   for v in seq:
    x=blank(96,182);x.paste(v,(0,0));frames.append(x)
   ref=pack('effects','fred_taunt',{tag:(frames,[7]*9)},(48,91))
   buffs.append(dict(type='Animated',name='fr_taunt',anim=ref,tag=tag,z=5))
  elif n==8:
   frames=[]
   for v in seq:
    x=blank(144,196);x.paste(v.resize((144,144),N),(0,26));frames.append(x)
   fx(tag,{tag:(frames,[2]*9)},(72,98),0)
  else:fx(tag,{tag:(seq,[2]*len(seq))},(48,69),3)
 for n,tag in [(4,'streak'),(5,'arc'),(6,'trail'),(10,'fan'),(11,'center'),(12,'cracks')]:
  seq=[];px=180 if n>=10 else 170
  for im in art(n):
   x=blank(px,px);pivot={4:35,5:32,6:84}.get(n,0)
   if n>=10:
    im=im.crop((12,22,96,74)).resize({10:(59,170),11:(80,68),12:(80,88)}[n],N)
   x.paste(im,(px//2-pivot,(px-im.height)//2))
   seq.append(x)
  ticks=[5]*6+[4]*3 if n==10 else [2]*len(seq)
  clips={tag+str(k):([im.rotate(-22.5*k,resample=N) for im in seq],ticks) for k in range(16)}
  fx(tag,clips,(px//2,px//2+(0 if n>=10 else 19)),0 if n>=10 else 2)
def media():
 override=ROOT/'mod.override_info';entries=json.loads(override.read_text())
 for key,stem in zip(['passive','skill','skill2','pulse','ult'],['passive','skill-1','skill-2','skill-3','skill-4']):
  im=Image.open(SRC/'media'/f'{stem}.webp').convert('RGBA');assert im.width>=48
  im.save(ROOT/'icons'/f'{ID}_{key}.png')
 for tag,num in zip(['basic','skill','skill2','pulse','ult'],['009','013','016','010','018']):
  name=ID+'_voice_'+tag;clip='mlbb_heroes_clip_'+name
  d=ROOT/'sound/sfx'
  subprocess.run(['ffmpeg','-v','error','-y','-i',str(SRC/'media'/f'vo_2171_{num}.mp3'),'-ac','1','-ar','44100','-acodec','pcm_s16le',str(d/(clip+'.wav'))],check=True)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
 write(override,entries)
def main():
 body();meter();effects();media()
 d=json.loads((ROOT/'champion/mlbb_benedetta.data_champion').read_text().replace('benedetta','fredrinn'))
 d.update(category='Tank',tags=['AD','Melee','CC','Tank'],view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=915,attack=91,magic_power=0,defence=34,magic_resistance=25,move_speed=1030,hp_regen=6,crit_chance=0)
 d['growth'].update(hp=110,attack=4,magic_power=0,defence=4,magic_resistance=3,move_speed=0,hp_regen=0)
 for k,cd,dur,start,r in [('attack',68,20,7,24000),('skill',360,26,0,39000),('skill2',420,18,0,34000),('ult',1560,62,0,45000)]:
  d[k].update(cooltime=cd,duration=dur,start_timing=start,range=r,can_use_with_move=False,effect={'type':'Native','effect_ref':'mlbb_heroes:fredrinn_'+k})
 write(ROOT/'champion/mlbb_fredrinn.data_champion',d);write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
