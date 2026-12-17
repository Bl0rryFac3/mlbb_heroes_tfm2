"""Build the Alice atlases, cards' icon assets, effects and audio from received cells."""
import json, math, shutil
from PIL import Image,ImageOps,ImageDraw
from build_popol_preview import svg
from compile_minotaur import ROOT, write, pack, split, place
SRC=ROOT/'source/alice'
ID='mlbb_alice'
N=Image.Resampling.NEAREST
audit={'facing':'right','pivot':[36,58],'fps':60,'body':{},'effects':{}}
views=[];buffs=[]
def view(name,ref,tag,z):
 views.append(dict(type='Animation',name=ID+'_'+name,anim=ref,tag=tag,z=z,is_follow=False))
def buff(name,ref,tag,z):
 buffs.append(dict(type='Animated',name=ID+'_'+name,anim=ref,tag=tag,z=z))
def ticks(n,t):return [(i+1)*t//n-i*t//n for i in range(n)]
def load():
 out={}
 for n in range(1,17):
  p=next((SRC/'received').glob(f'{n:02d}_*.png'))
  w={9:80,10:80,11:96,12:96,15:96}.get(n,72)
  out[n]=split(p.stem,(w,w),9,audit['effects'],source=SRC)
  audit['effects'][p.stem]['unique']=len(set(im.tobytes() for im in out[n]))
 return out
def body(e):
 anim={}
 for tag,stem,t in [
 ('idle','idle',[7]*9),('run','movement',[3]*13),
 ('attack','basicattack',[2,2,1,1,1,1,1,1,2,2,2,2,2]),
 ('skill','skill1crimsongleam',[2]*9),('shadow','skill1recast',[1]*9),
 ('skill2','skill2',[2]*9),('rise','ultriseandhold',[3,3,4,4,5,6,7,10,40]),
 ('land','ultlanding',[2]*4+[2,2,2,3,3]),('hit','hit',[1]*9),('dead','death',[4]*8+[34])]:
  name='alice-'+stem
  frames=split(name,(72,72),len(t),audit['body'],source=SRC)
  audit['body'][name].update(tag=tag,ticks=t,bounds=[f.getbbox() for f in frames])
  if tag=='skill':
   # The cast flash is hand-local. The real orb takes over on tick eight.
   for i,(x,y) in enumerate([(44,36),(45,36),(46,35),(52,33)]):
    frames[i].alpha_composite(e[4][i],(x-36,y-36))
  for side,ims in [('r',frames),('l',[ImageOps.mirror(a) for a in frames])]:
   anim[tag+side]=ims,t
   if tag=='attack':anim['strike'+side]=ims[6:],t[6:]
 for side in 'rl':
  subset={k:v for k,v in anim.items() if k.endswith(side)}
  ref=pack('effects','alice_body_'+side,subset,(36,58))
  for key in subset:buff('body_'+key,ref,key,1)
 blank=Image.new('RGBA',(72,72))
 idle=anim['idler'][0][0]
 for j,img in enumerate(anim['idler'][0]):(ROOT/'icons'/f'alice_draft_idle_{j}.svg').write_text(svg(img.crop((4,9,68,61))))
 carrier={k:([blank],[1]) for k in ['main','run','hit','attack','skill','skill2','ult']}
 carrier.update(idle=([idle,blank],[1,1]),dead=anim['deadr'])
 pack('sprite','alice_carrier',carrier,(36,58))
 p=ROOT/'sprite/alice_carrier#anim.fanim';a=json.loads(p.read_text())
 seq=a['anims']['idle']['frames'];seq[0]['duration']=.000001;seq[1]['duration']=86400.;write(p,a)
 idle.crop((4,4,68,68)).save(ROOT/'icons/mlbb_alice_portrait.png')
 return idle
def effects(e):
 for n,name,t,z,anchor,follow in [(1,'contact',10,4,57,0),(2,'ring',30,0,36,1),(7,'depart',12,3,57,0),(8,'arrive',12,4,57,0),(9,'sweep',18,2,40,1),(10,'scorch',12,4,40,0),(11,'boundary',30,0,48,1),(12,'vortex',30,0,48,1),(13,'armor',30,4,57,1),(14,'strike',12,4,43,0),(15,'rupture',16,3,48,0)]:
  ref=pack('effects','alice_'+name,{'play':(e[n],ticks(9,t))},(e[n][0].width//2,anchor))
  (buff if follow else view)(name,ref,'play',z)
 clips={str(i):([f],[1]) for i,f in enumerate(e[16])}
 ref=pack('effects','alice_bind',clips,(36,36))
 for tag in clips:view('root_'+tag,ref,tag,3)
 # A single sprite per tick for the trail and sphere. Rotate the tail only.
 clips={}
 for i in range(32):
  for j in range(9):
   fr=e[6][j].rotate(-11.25*i,resample=N)
   fr.alpha_composite(e[5][j])
   clips[f'{i}_{j}']=([fr],[1])
 ref=pack('effects','alice_flight',clips,(36,61))
 for key in clips:view('flight_'+key,ref,key,4)
 clips={}
 for i in range(16):
  for k in range(1,5):
   cells=[]
   for f in e[3]:
    a=f.crop((14,30,58,42)).resize((8*k,10),N)
    cells.append(place(a,(48,48),(24-4*k,19)).rotate(-22.5*i,resample=N))
   clips[f'{i}_{k}']=(cells,[1]*9)
 ref=pack('effects','alice_link',clips,(24,45))
 for key in clips:view('link_'+key,ref,key,4)
 hud={}
 for n in (1,2):
  im=Image.new('RGBA',(21,8));d=ImageDraw.Draw(im)
  for i,x in enumerate([5,15]):
   d.polygon([(x-5,4),(x,0),(x+5,4),(x,7)],fill='#250e24')
   d.polygon([(x-3,4),(x,1),(x+3,4),(x,6)],fill=('#ff2452' if i<n else '#685267'))
   if i<n:d.line((x-1,3,x,2),fill='#ffefbb')
  hud[str(n)]=([im],[30])
 ref=pack('effects','alice_meter',hud,(10.5,70))
 for tag in hud:buff('meter_'+tag,ref,tag,9)
def icons(e,idle):
 # Pixel badges derive only from the supplied art and local geometric accents.
 for key in ['attack','passive','skill','skill2','ult']:
  im=Image.new('RGBA',(48,48));d=ImageDraw.Draw(im)
  d.ellipse((0,0,47,47),fill='#140a24',outline='#ff9292',width=2)
  for r in range(21,0,-1):d.ellipse((24-r,24-r,23+r,23+r),fill=(137-5*r,7,48-r,255))
  def layer(n,j,w,h,x,y):
   f=e[n][j];f=f.crop(f.getbbox()).resize((w,h),N);im.alpha_composite(f,(x-w//2,y-h//2))
  if key=='skill':
   layer(6,1,24,14,16,27);layer(5,3,25,25,28,22)
  elif key=='passive':
   layer(2,1,40,13,24,30);im.alpha_composite(idle.crop((23,12,49,38)),(11,9))
  elif key=='attack':layer(1,2,32,29,24,24)
  elif key=='skill2':
   layer(9,7,41,17,24,26);layer(10,6,36,15,25,29)
   layer(1,1,13,11,29,16)
  else:
   layer(15,4,37,21,24,28);layer(14,3,13,30,24,19)
  im.resize((96,96),N).save(ROOT/'icons'/f'{ID}_{key}.png')
def sounds(entries):
 import math,random,struct,wave
 # Short blood pulses, sweeps and impacts. No speech in these ten cues.
 rng=random.Random(1041)
 for tag,hz,end,secs,air in [('contact',790,140,.13,.64),('gleam',290,670,.37,.23),('shadow',700,110,.32,.47),('banquet',169,88,.49,.32),('waltz',640,151,.41,.59),('scorch',930,189,.29,.63),('rise',127,488,1.52,.21),('land',192,49,.69,.72),('bind',780,168,.29,.38),('pulse',105,55,.18,.23)]:
  name=ID+'_'+tag;clip='mlbb_heroes_clip_'+name
  data=bytearray();low=0.
  for j in range(round(44100*secs)):
   t=j/44100;u=t/secs;low=.82*low+.18*rng.uniform(-1,1)
   angle=math.tau*t*(hz+(end-hz)*u/2)
   f=(math.sin(angle)+.38*math.sin(1.502*angle)+.19*math.sin(2.004*angle))*(1-air)+low*air*4
   data+=struct.pack('<h',int(9700*f*min(1,t*180)*(1-u)**2))
  d=ROOT/'sound/sfx'
  with wave.open(str(d/(clip+'.wav')),'wb')as file:file.setparams((1,2,44100,0,'NONE',''));file.writeframes(data)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.,clip=clip,volume=.19 if tag=="pulse" else .52)]))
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
 d=json.loads((ROOT/'champion/mlbb_hylos.data_champion').read_text().replace('hylos','alice'))
 d.update(sprite='asset/mlbb_heroes/sprite/alice_carrier',view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=900,attack=84,magic_power=30,defence=34,magic_resistance=27,move_speed=1020,hp_regen=7)
 d['growth'].update(hp=110,attack=4,magic_power=6,defence=5,magic_resistance=3,move_speed=4)
 for key,cd,dur,start,r,mode,target in [('attack',70,20,8,24000,'Targeting','Enemy'),('skill',600,18,1,126000,'Position','EnemyWithoutTower'),('skill2',228,18,1,35000,'None','EnemyWithoutTower'),('ult',2700,2,1,43000,'None','EnemyChampion')]:
  d[key].update(cooltime=cd,duration=dur,start_timing=start,range=r,casting_type=mode,casting_target=target,can_use_with_move=key in ('skill','ult'),effect={'type':'Native','effect_ref':'mlbb_heroes:alice_'+key})
 audit['events']=dict(attack=8,skill=8,flight=84,shadow=9,waltz=8,pulse=30,throne=90,recovery=12)
 write(ROOT/'champion/mlbb_alice.data_champion',d)
 write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
