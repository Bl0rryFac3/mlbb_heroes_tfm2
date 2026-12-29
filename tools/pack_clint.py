"""Rebuild the owner's Clint assets from source/clint. Requires Pillow and ffmpeg."""
from pathlib import Path
import hashlib
ROOT=Path(__file__).resolve().parents[1]
from build_popol_preview import svg
from PIL import Image, ImageOps
import json,subprocess,math
SRC=ROOT/'source/clint'
ID='mlbb_clint'
N=Image.Resampling.NEAREST
views=[];buffs=[];audit={'source_facing':'right','foot':[36,56],'chest':[36,34],'body':{},'fx':{}}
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
 views.append(dict(type='Animation',name='cl_'+name,anim=ref,tag=tag,z=z,is_follow=False))
def fx(name,clips,pivot,z=3):
 ref=pack('effects','cl_'+name,clips,pivot)
 for tag in clips:view(tag,ref,tag,z)
def body():
 anim={}
 for tag,stem,ticks in [
 ('idle','idle',[8]*9),('walk','walk',[3]*13),('run','runoptional',[3]*9),('hit','hit',[1]*9),('dead','death',[5]*8+[60]),
 ('basic','basicattack',[2]*4+[1]*4+[2]*5),
 ('rifle','passivedoubleshot',[2]*6+[3,3,4]),
 ('volley','skill1',[2,3]*6+[2]),
 ('net','skill2',[3,3,2,2,3,3,2,2,2]),
 ('grenade','ult',[3,2,2,2,2,3,3,3,4])]:
  name='clint-'+stem
  seq=split(name,(72,72),len(ticks),audit['body'])
  audit['body'][name].update(tag=tag,ticks=ticks)
  if tag=='volley':seq[7],seq[8]=seq[8],seq[7]  # baked fourth flash at tick 20
  if tag=='net':
   # Frame 7 has an extra muzzle flash on landing. Stay on the airborne pose,
   # then plant using the authored final frame.
   seq=seq[:6]+[seq[5],seq[8],seq[8]]
  if tag=='walk':
   seq=[f.transform((72,72),Image.Transform.AFFINE,(1,0,0,0,1,f.getbbox()[3]-56),resample=N)for f in seq]
  for side,ims in [('r',seq),('l',[ImageOps.mirror(x) for x in seq])]:
   anim[tag+side]=ims,ticks
 ref=pack('effects','cl_body',anim,(36,56))
 for tag in anim:buffs.append(dict(type='Animated',name='cl_body_'+tag,anim=ref,tag=tag,z=1))
 idle=anim['idler'][0][0]
 for i,x in enumerate(anim['idler'][0]):(ROOT/f'icons/clint_draft_idle_{i}.svg').write_text(svg(x.crop((6,9,66,63))))
 empty=blank(72,72)
 carrier={k:([empty],[1])for k in ['main','run','hit','attack','skill','skill2','ult']}
 carrier.update(idle=([idle,empty],[1,1]),dead=anim['deadr'])
 pack('sprite','clint_carrier',carrier,(36,56))
 f=ROOT/'sprite/clint_carrier#anim.fanim';data=json.loads(f.read_text())
 for d,t in zip(data['anims']['idle']['frames'],[.000001,86400.]):d['duration']=t
 write(f,data)
 idle.crop((14,12,58,56)).save(ROOT/'icons/mlbb_clint_portrait.png')
 anim['basicr'][0][4].crop((18,11,66,59)).save(ROOT/'icons/mlbb_clint_attack.png')
def buff(name,seq,ticks,pivot,z):
 ref=pack('effects','cl_'+name,{name:(seq,ticks)},pivot)
 buffs.append(dict(type='Animated',name='cl_'+name,anim=ref,tag=name,z=z))
def assets():
 import zipfile,io
 with zipfile.ZipFile(next((SRC/'received').glob('*.zip')))as z:
  for n in range(4):
   h=Image.open(io.BytesIO(z.read(f'hud/grenades_{n}.png'))).convert('RGBA')
   m=blank(32,96);m.paste(h,(4,0))
   buff('stock_'+str(n),[m],[60],(16,48),6)
 sprites={}
 for i,num in enumerate([8,9,5,9,9,6,7,9,9,9,9,9,9,9,9,9],1):
  p=next((SRC/'received').glob('%02d_*.png'%i))
  sprites[i]=split(p.stem,(72,72),num,audit['fx'])
  if i in (5,13):audit['fx'][p.stem]['note']='flash already drawn in weapon frame'
 for side in 'rl':
  seq=[]
  for f in sprites[4]:
   x=blank(72,72);x.paste(f,(-15,-15));seq.append(x if side=='r' else ImageOps.mirror(x))
  buff('shine_'+side,seq,[3]*9,(36,36),4)
 buff('trapped',sprites[10],[2]*8+[56],(36,36),3)
 buff('slow',sprites[16],[2]*6+[1]*3,(36,74),5)
 for i,name,off,ticks in [(3,'spark',18,1),(7,'end',18,1),(10,'trap',0,1),(11,'break',0,1),(12,'dust',0,2),(15,'burst',16,2)]:
  fx(name,{name:(sprites[i],[ticks]*len(sprites[i]))},(36,36+off),3)
 # Short moving samples. No complete flight playing at each intermediate point.
 for i,name,off in [(1,'flash',22),(2,'round',22),(6,'trace',27),(8,'quick',22),(9,'net',17),(14,'shell',20)]:
  clips={}
  for k in range(16):
   im=blank(144,144)
   im.paste(sprites[i][0],(12 if i==6 else 36,36))
   im=im.rotate(-22.5*k,resample=N)
   clips[name+str(k)]=([im],[2])
  fx(name,clips,(72,72+off))
 return sprites
def prepare_voice_set(folder):
 # Validate every owner recording before changing the shipped sound directory.
 import wave
 slots = [('basic', '001'), ('skill', '003'), ('skill2', '002'), ('ult', '004')]
 files = [(tag, SRC/'media'/f'vo_1131_{num}.mp3') for tag, num in slots]
 missing = [p.name for _, p in files if not p.is_file()]
 if missing and len(missing) != len(files):
  raise ValueError('Incomplete voice set. Missing ' + ', '.join(missing))
 result = []
 for tag, source in files:
  name = ID+'_voice_'+tag
  clip = 'mlbb_heroes_clip_'+name
  out = folder/(clip+'.wav')
  ticks = 0
  if not missing:
   subprocess.run(['ffmpeg','-nostdin','-v','error','-xerror','-y','-i',str(source),
                   '-vn','-ac','1','-ar','44100','-acodec','pcm_s16le',str(out)],check=True)
   with wave.open(str(out),'rb') as f:
    frames, rate = f.getnframes(), f.getframerate()
    if not frames or not any(f.readframes(frames)):
     raise ValueError(f'Empty or silent recording: {source.name}')
    ticks = (frames*60 + rate - 1)//rate
  result.append((name,clip,out,ticks))
 return result

def install_voices(voices):
 override = ROOT/'mod.override_info'
 entries = json.loads(override.read_text())
 dest = ROOT/'sound/sfx'
 lengths = []
 for name,clip,wav,ticks in voices:
  lengths.append(ticks)
  event = dest/(name+'.sound_info')
  if ticks:
   (dest/wav.name).write_bytes(wav.read_bytes())
   write(event,dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
  else:
   (dest/wav.name).unlink(missing_ok=True)
   event.unlink(missing_ok=True)
  for k in (clip,name):
   key='asset/base/sound/sfx/'+k
   if ticks:
    entries[key]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
   else:
    entries.pop(key,None)
 if entries != json.loads(override.read_text()):
  write(override,entries)
 (ROOT/'sdk/candidate/clint/media.rs').write_text(
  '// Generated by pack_clint.py. Basic, volley, net, grenade at 60 Hz.\n'
  f'pub const VOICE: bool = {str(all(lengths)).lower()};\n'
  f'pub const LOCK_TICKS: [usize; 4] = {lengths};\n')

def media(art):
 from tempfile import TemporaryDirectory
 with TemporaryDirectory() as tmp:
  voices = prepare_voice_set(Path(tmp))
  icons(art)
  install_voices(voices)

def icons(art):
 # Author-provided media may replace the supplied-sheet icon crops and SFX.
 from PIL import ImageDraw
 for key,stem,i,n in [('passive','passive',6,0),('skill','skill-1',8,0),('skill2','skill-2',9,1),('ult','skill-3',15,2)]:
  p=SRC/'media'/(stem+'.webp')
  if p.exists():
   im=Image.open(p).convert('RGBA')
   if min(im.size)<48 or im.getbbox() is None:
    raise ValueError(f'Unusable icon: {p.name}')
  else:
   im=blank(100,100);dr=ImageDraw.Draw(im)
   dr.ellipse((1,1,98,98),'#df9a4d');dr.ellipse((4,4,95,95),'#221c29');dr.ellipse((9,9,90,90),'#503031')
   src=art[i][n];icon=src.crop(src.getbbox());w,h=icon.size
   icon=icon.resize((78,max(5,int(h*78/w))),N)
   if i==6:icon=icon.rotate(32,N,expand=True)
   if i==8:
    for angle in [-27,0,27]:
     f=icon.rotate(angle,N,expand=True);im.alpha_composite(f,((100-f.width)//2,(100-f.height)//2-angle//2))
   else:im.alpha_composite(icon,((100-icon.width)//2,(100-icon.height)//2))
  im.save(ROOT/'icons'/f'{ID}_{key}.png')
def main():
 body();media(assets())
 d=json.loads((ROOT/'champion/mlbb_fredrinn.data_champion').read_text().replace('fredrinn','clint'))
 d.update(category='Range',tags=['AD','Range','CC'],view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=760,attack=96,magic_power=0,defence=19,magic_resistance=18,move_speed=1080,hp_regen=6,crit_chance=0)
 d['growth'].update(hp=90,attack=5,magic_power=0,defence=3,magic_resistance=2,move_speed=4,hp_regen=0)
 for k,cd,dur,r in [('attack',64,22,70000),('skill',420,32,70000),('skill2',600,22,51000),('ult',1440,24,92000)]:
  d[k].update(cooltime=cd,duration=dur,start_timing=0,range=r,can_use_with_move=False,effect={'type':'Native','effect_ref':'mlbb_heroes:clint_'+k})
 d['ult']['cooltime_use_count']=3
 write(ROOT/'champion/mlbb_clint.data_champion',d);write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
