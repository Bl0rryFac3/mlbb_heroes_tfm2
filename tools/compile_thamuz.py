"""Build the Thamuz atlases, cards' icon assets, effects and audio from received cells."""
import json, math, shutil
from PIL import Image,ImageOps,ImageDraw
from build_popol_preview import svg
from compile_minotaur import ROOT, write, pack, split, place
SRC=ROOT/'source/thamuz'
ID='mlbb_thamuz'
N=Image.Resampling.NEAREST
audit={'facing':'right','pivot':[40,61],'fps':60,'body':{},'effects':{}}
views=[];buffs=[]
def view(name,ref,tag,z):
 views.append(dict(type='Animation',name=ID+'_'+name,anim=ref,tag=tag,z=z,is_follow=False))
def buff(name,ref,tag,z):
 buffs.append(dict(type='Animated',name=ID+'_'+name,anim=ref,tag=tag,z=z))
def ticks(n,t):return [(i+1)*t//n-i*t//n for i in range(n)]
import hashlib,zipfile,io
def load():
 out={}
 write(SRC/'received-sha256.json',{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted((SRC/'received').glob('*'))})
 for n in range(1,17):
  p=next((SRC/'received').glob(f'{n:02d}_*.png'))
  w=80 if n in (14,15) else 72
  out[n]=split(p.stem,(w,w),8 if n in (2,11) else 9,audit['effects'],source=SRC)
  audit['effects'][p.stem].update(bounds=[i.getbbox() for i in out[n]])
 return out
def body(e):
 anim={}
 for tag,stem,t in [
 ('idle','idle',ticks(9,48)),('run','walk',ticks(13,24)),
 ('idleempty','unarmedidle',ticks(9,48)),('runempty','unarmedmovement',ticks(13,18)),
 ('attack','basicattack',[2]*4+ticks(9,12)),('attackempty','unarmedbasicattack',[2]*4+ticks(9,12)),
 ('enhanced','enhancedbasic',ticks(7,8)+ticks(6,12)),
 ('skill','skill1',[2,2,2,1,1,2,2,2,4]),('jump','skill2',[2,2,2,3,3,2,3,3,4]),
 ('ult','ult',[2]*9),('hit','hit',[1]*9),('dead','death',[4]*8+[34])]:
  name='thamuz-'+stem
  f=split(name,(80,80),len(t),audit['body'],source=SRC)
  audit['body'][name].update(tag=tag,ticks=t,bounds=[i.getbbox() for i in f])
  anim[tag]=f,t
  if tag.startswith('attack'):anim[tag.replace('attack','strike')]=f[4:],t[4:]
  if tag=='enhanced':anim['cleave']=f[7:],t[7:]
 # Empty-hand variants use the owner's empty poses and the vertical offsets
 # of the corresponding armed poses. No second pair appears while airborne.
 for tag in ['jump','ult','hit']:
  f,t=anim[tag];src=anim['idleempty'][0];empty=[]
  for j,item in enumerate(f):
   base=src[j];im=Image.new('RGBA',base.size)
   im.alpha_composite(base,(0,item.getbbox()[3]-base.getbbox()[3]))
   empty.append(im)
  anim[tag+'empty']=empty,t
 # Continue the current pose after a mid-action catch at its elapsed frame.
 for tag in ['jump','ult','hit','attack','strike']:
  f,t=anim[tag]
  for j in range(1,len(t)):anim[tag+str(j)]=f[j:],t[j:]
 for side in 'rl':
  subset={k+side:(ims if side=='r' else [ImageOps.mirror(i) for i in ims],t) for k,(ims,t) in anim.items()}
  ref=pack('effects','thamuz_body_'+side,subset,(40 if side=='r' else 39,61))
  for key in subset:buff('body_'+key,ref,key,1)
 blank=Image.new('RGBA',(80,80))
 idle=anim['idle'][0][0]
 for j,img in enumerate(anim['idle'][0]):(ROOT/'icons'/f'thamuz_draft_idle_{j}.svg').write_text(svg(img.crop((8,12,72,64))))
 carrier={k:([blank],[1]) for k in ['main','run','hit','attack','skill','skill2','ult']}
 carrier.update(idle=([idle,blank],[1,1]),dead=anim['dead'])
 pack('sprite','thamuz_carrier',carrier,(40,61))
 p=ROOT/'sprite/thamuz_carrier#anim.fanim';a=json.loads(p.read_text())
 seq=a['anims']['idle']['frames'];seq[0]['duration']=.000001;seq[1]['duration']=86400.;write(p,a)
 idle.crop((8,7,72,71)).save(ROOT/'icons/mlbb_thamuz_portrait.png')
 return idle
def effects(e):
 for n,name,t,z,anchor,follow in [(2,'contact',8,4,55,0),(4,'warning',45,0,36,0),(5,'erupt',12,3,52,0),(10,'pull',4,3,55,0),(11,'retrieve',6,4,59,1),(12,'land',12,0,36,0),(13,'ignite',10,4,59,1),(14,'burst',12,0,40,0),(15,'aura',30,1,54,1),(16,'heal',12,4,66,1)]:
  w=e[n][0].width
  idx=[round(j*(len(e[n])-1)/(t-1)) for j in range(t)] if t<len(e[n]) else list(range(len(e[n])))
  frames=[e[n][j] for j in idx]
  if n==15:
   # A slightly wider rim clears the low crescents and the host health bar.
   w=108
   frames=[im.resize((108,108),N) for im in frames]
  if n==10:
   clips={str(d):([im.rotate(-22.5*d,resample=N) for im in frames],ticks(len(frames),t)) for d in range(16)}
   ref=pack('effects','thamuz_pull',clips,(36,55))
   for k in clips:view('pull_'+k,ref,k,3)
   audit['effects']['10_return_pull'].update(ticks=t,indices=idx,headings=16)
   continue
  ref=pack('effects','thamuz_'+name,{'play':(frames,ticks(len(frames),t))},(w//2,anchor))
  (buff if follow else view)(name,ref,'play',z)
  audit['effects'][next(k for k in audit['effects'] if k.startswith('%02d_'%n))].update(ticks=t,indices=idx,pivot=[w//2,anchor],follow=bool(follow))
 fly={};park={}
 for j in range(9):
  for subframe in range(2):
   cell=e[9][j].copy();cell.alpha_composite(e[8][(j*2+subframe)%9]);park[str(j*2+subframe)]=[cell],[1]
  for d in range(16):
   f=e[7][j].rotate(-22.5*d,resample=N);f.alpha_composite(e[6][j])
   fly[f'{d}_{j}']=[f],[1]
 for tag,clips,anchor in [('flight',fly,52),('park',park,36)]:
  ref=pack('effects','thamuz_'+tag,clips,(36,anchor))
  for k in clips:view(tag+'_'+k,ref,k,3)
 hud={}
 with zipfile.ZipFile(SRC/'received/Thamuz_VFX_Starting_Frames.zip') as z:
  def read(k):return Image.open(io.BytesIO(z.read('hud_states/'+k+'.png'))).convert('RGBA')
  for n in range(10,61,10):
   for ready in [0,1]:
    im=Image.new('RGBA',(43,70));im.alpha_composite(read(f'rage_{n}'),(1 if ready else 8,2))
    if ready:im.alpha_composite(read('catch_ready'),(30,1))
    hud[str(n+ready)]=[im],[300]
 ref=pack('effects','thamuz_hud',hud,(21,66))
 for tag in hud:buff('meter_'+tag,ref,tag,1)
def icons(e,idle):
 for key in ['attack','passive','skill','skill2','ult']:
  im=Image.new('RGBA',(48,48));d=ImageDraw.Draw(im)
  d.ellipse((0,0,47,47),fill='#21131b',outline='#ed9143',width=2)
  for r in range(21,0,-1):d.ellipse((24-r,24-r,23+r,23+r),fill=(152-6*r,42-r,20,255))
  def layer(n,j,w,h,x,y):
   f=e[n][j];im.alpha_composite(f.crop(f.getbbox()).resize((w,h),N),(x-w//2,y-h//2))
  if key=='skill':layer(7,2,30,9,17,27);layer(6,1,32,32,26,23)
  elif key=='passive':layer(4,5,33,6,24,34);layer(5,3,29,30,24,20)
  elif key=='attack':layer(3,3,35,31,24,24);layer(2,2,12,12,32,16)
  elif key=='skill2':layer(12,2,40,21,24,30);layer(13,1,18,20,24,16)
  else:layer(15,3,42,19,24,29);im.alpha_composite(idle.crop((25,15,55,44)),(9,7))
  im.resize((96,96),N).save(ROOT/'icons'/f'{ID}_{key}.png')
def sounds(entries):
 import math,random,struct,wave
 # Short lava pulses, sweeps and impacts. No speech in these ten cues.
 rng=random.Random(5050)
 for tag,hz,end,secs,air in [('contact',940,180,.12,.76),('throw',160,680,.41,.60),('recall',810,150,.26,.44),('catch',1000,350,.18,.23),('trample',152,43,.49,.47),('flare',87,274,1.1,.52),('lava',138,62,.45,.68),('heal',440,880,.2,.1),('swing',400,100,.19,.92),('warning',150,268,.25,.64)]:
  name=ID+'_'+tag;clip='mlbb_heroes_clip_'+name
  data=bytearray();low=0.
  for j in range(round(44100*secs)):
   t=j/44100;u=t/secs;low=.82*low+.18*rng.uniform(-1,1)
   angle=math.tau*t*(hz+(end-hz)*u/2)
   f=(math.sin(angle)+.38*math.sin(1.502*angle)+.19*math.sin(2.004*angle))*(1-air)+low*air*4
   data+=struct.pack('<h',int(9700*f*min(1,t*180)*(1-u)**2))
  d=ROOT/'sound/sfx'
  with wave.open(str(d/(clip+'.wav')),'wb')as file:file.setparams((1,2,44100,0,'NONE',''));file.writeframes(data)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.,clip=clip,volume=.19 if tag in ("heal","swing","warning") else .52)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
def media():
 override=ROOT/'mod.override_info';entries=json.loads(override.read_text())
 for tag in ['basic','skill','skill2','ult']:
  name=ID+'_voice_'+tag;clip='mlbb_heroes_clip_'+name
  d=ROOT/'sound/sfx'
  shutil.copyfile(SRC/'media'/f'take_{tag}.wav',d/(clip+'.wav'))
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.0,clip=clip,volume=.68)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
 sounds(entries);write(override,entries)
def main():
 e=load();idle=body(e);effects(e);icons(e,idle);media()
 d=json.loads((ROOT/'champion/mlbb_hylos.data_champion').read_text().replace('hylos','thamuz'))
 d.update(sprite='asset/mlbb_heroes/sprite/thamuz_carrier',view_buffs=buffs,view_effects=views)
 d.update(category='Melee',tags=['AD','Melee','Heal','CC'])
 d['stat'].update(hp=870,attack=104,magic_power=0,defence=31,magic_resistance=23,move_speed=1060,hp_regen=7)
 d['growth'].update(hp=103,attack=6,magic_power=0,defence=4,magic_resistance=3,move_speed=4)
 for key,cd,dur,start,r,mode,target in [('attack',60,20,8,24000,'Targeting','Enemy'),('skill',300,18,1,84000,'Position','EnemyWithoutTower'),('skill2',480,24,1,55000,'Position','EnemyWithoutTower'),('ult',2400,18,1,30000,'None','EnemyChampion')]:
  d[key].update(cooltime=cd,duration=dur,start_timing=start,range=r,casting_type=mode,casting_target=target,can_use_with_move=key=='ult',effect={'type':'Native','effect_ref':'mlbb_heroes:thamuz_'+key})
 audit['events']=dict(attack=8,throw=8,lift=4,land=14,transform=8,pulse=30,lava=45,spin=30,fly=1)
 write(ROOT/'champion/mlbb_thamuz.data_champion',d)
 write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
