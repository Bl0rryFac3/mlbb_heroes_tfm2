"""Novaria. Run from the extracted source with Pillow and FFmpeg installed."""
import json,subprocess
from PIL import Image,ImageOps,ImageDraw
from build_popol_preview import svg
from compile_minotaur import ROOT, write, pack, split, place
SRC=ROOT/'source/novaria'
ID='mlbb_novaria'
N=Image.Resampling.NEAREST
audit={'facing':'right','body_pivot':[36,55],'render_pivot':[36,55],'fps':60,'body':{},'effects':{}}
views=[];buffs=[]
def view(name,ref,tag,z,follow=False):
 views.append(dict(type='Animation',name=ID+'_'+name,anim=ref,tag=tag,z=z,is_follow=follow))
def buff(name,ref,tag,z):
 buffs.append(dict(type='Animated',name=ID+'_'+name,anim=ref,tag=tag,z=z))
def read(n):
 p=next((SRC/'received').glob('18*animated.png' if n==18 else f'{n:02d}_*.png'))
 return split(p.stem,(216 if n==18 else 72,72),8 if n in (2,4,13,17) else 9,audit['effects'],source=SRC)
def stamp(img,cel,x,y):
 img.alpha_composite(cel,(x-36,y-36))
def body():
 anim={}
 sphere,glow,catch=read(10),read(14),read(13)
 for tag,stem,t in [
 ('idle','idle',[8]*9),('run','movement',[3,3,3,2,3,3,3,3,2,3,3,2,3]),
 ('attack','basicattack',[2,2,1,1,1,1,1,1,2,2,2,2,2]),
 ('skill','skill1astralmeteor',[3,3,2,2,2,2,2,2,2]),
 ('skill2','skill2astalrecallsummon',[2,2,2,1,1,2,1,1,2]),
 ('glide','skill2astralmovement',[3,3,3,3,4,4,5,5,6]),
 ('catch','skill2catch',[1]*8),('held','skill2heldidle',[6]*9),
 ('carry','skill2heldmovement',[4]*9),('fire','skill2recastshatter',[2]*9),
 ('ult','ult',[2,2,2,2,2,2,1,1,2,2,2,2,2]),
 ('hit','hit',[1,1,1,1,1,1,2,2]),('dead','death',[6]*9)]:
  name='novaria-'+stem
  frames=split(name,(72,72),max(9,len(t)),audit['body'],source=SRC)
  idx=list(range(len(frames)))
  if tag=='hit':idx.remove(1)
  if tag=='catch':idx.remove(5)
  frames=[place(frames[i],(72,72),(-1,-5)) for i in idx]
  audit['body'][name].update(tag=tag,ticks=t,indices=idx)
  # Each orb track stays phase-locked when an attack or Meteor cuts into a moving hold.
  anchors=[]
  for i,im in enumerate(frames):
   pts=[(x,y) for x in range(44,68) for y in range(13,34) if im.getpixel((x,y))[3]>128 and max(im.getpixel((x,y))[:3])>75]
   x=max([a for a,b in pts] or [49]);y=min([b for a,b in pts if a>=x-2] or [27])
   anchors.append((min(61,x+4),max(11,y-10)))
  audit['body'][name]['orb']=anchors
  for orb in [False,True]:
   out=[f.copy() for f in frames]
   if orb:
    for j,(img,(x,y)) in enumerate(zip(out,anchors)):
     stamp(img,glow[j%9],x,y);stamp(img,sphere[j%9],x,y)
     if tag=='catch':stamp(img,catch[j],x,y)
   for side,ims in [('r',out),('l',[ImageOps.mirror(a) for a in out])]:
    suffix=('orb' if orb else '')+side
    anim[tag+suffix]=ims,t
    if tag=='attack':anim['flick'+suffix]=ims[6:],t[6:]
    if tag=='fire':anim['release'+suffix]=ims[4:],t[4:]
 for side in 'rl':
  subset={k:v for k,v in anim.items() if k.endswith(side)}
  ref=pack('effects','novaria_body_'+side,subset,(36,55))
  for key in subset:buff('body_'+key,ref,key,1)
 blank=Image.new('RGBA',(72,72))
 idle=anim['idler'][0][0]
 for j,img in enumerate(anim['idler'][0]):(ROOT/'icons'/f'novaria_draft_idle_{j}.svg').write_text(svg(img.crop((9,2,63,56))))
 carrier={k:([blank],[1]) for k in ['main','run','hit','attack','skill','skill2','ult']}
 carrier.update(idle=([place(idle,(72,72),(0,2)),blank],[1,1]),dead=anim['deadr'])
 pack('sprite','novaria_carrier',carrier,(36,55))
 p=ROOT/'sprite/novaria_carrier#anim.fanim';a=json.loads(p.read_text())
 seq=a['anims']['idle']['frames'];seq[0]['duration']=.000001;seq[1]['duration']=86400.;write(p,a)
 idle.crop((12,6,60,54)).save(ROOT/'icons/mlbb_novaria_portrait.png')
 read(1)[0].crop((26,25,48,47)).resize((88,88),N).save(ROOT/'icons/mlbb_novaria_attack.png')
def effects():
 for n,name,total,z,anchor in [(2,'hit',10,4,53),(3,'eye',36,7,100),(4,'arrival',10,3,51),(5,'field',40,0,36),(6,'core',30,3,55),(7,'pulse',20,0,36),(8,'collapse',16,4,50),(9,'spawn',10,4,57),(16,'impact',10,5,57),(17,'splash',12,2,36),(20,'fade',10,0,36)]:
  frames=read(n);l=len(frames)
  t=[(j+1)*total//l-j*total//l for j in range(l)]
  ref=pack('effects','novaria_'+name,{'play':(frames,t)},(36,anchor))
  view(name,ref,'play',z)
 for n,y,z in [(10,68,4),(12,60,0),(19,36,0)]:
  clips={str(i):([f],[1]) for i,f in enumerate(read(n))}
  ref=pack('effects',f'novaria_{n}',clips,(36,y))
  for i in clips:view('e%d_%s'%(n,i),ref,i,z)
 for n,dur,cy in [(1,8,65),(11,10,68),(15,10,65),(18,20,0)]:
  frames=read(n);clips={}
  for i in range(32):
   for j in range(dur):
    if n==18:
     ix=next(k for k,end in enumerate([2,4,6,8,11,13,15,17,20]) if j<end)
     # Normalize the painted crest, not the transparent 216-pixel canvas.
     w=round(2*(12+34*j/19)*216/181);h=round(w/3)
     f=place(frames[ix].resize((w,h),N),(128,128),(64-w//2,64-round(h/4)))
     f=f.rotate(-90-i*11.25,resample=N,center=(64,64))
    else:
     f=frames[round(j*8/(dur-1))]
     if n==1 and j>3:f=f.rotate(90,resample=N)
     if n==11:f=place(f,(72,72),(37-f.getbbox()[2],0))
     if n==15:f=place(f,(72,72),(-15,0))
     f=f.rotate(-i*11.25,resample=N)
    clips[f'{i}_{j}']=([f],[1])
  for group in range(4 if n==18 else 1):
   subset={k:v for k,v in clips.items() if n!=18 or int(k.split('_')[0])//8==group}
   suffix=f'_{group}' if n==18 else ''
   ref=pack('effects',f'novaria_d{n}'+suffix,subset,(64,64) if n==18 else (36,cy))
   for k in subset:view(f'd{n}_'+k,ref,k,0 if n==18 else 4)
 hud={str(i):([Image.open(SRC/'received'/f'distance_{i}.png').convert('RGBA')],[12]) for i in range(9)}
 ref=pack('effects','novaria_meter',hud,(16.5,73))
 for tag in hud:buff('meter_'+tag,ref,tag,9)
def sounds(entries):
 import math,random,struct,wave
 # Short original chimes and pitched air. No speech in these ten cues.
 rng=random.Random(2191)
 for tag,hz,end,secs,air in [('bolt',1150,650,.16,.05),('hit',970,450,.14,.25),('place',560,260,.42,.24),('collapse',260,63,.6,.58),('draw',270,720,.45,.22),('catch',740,1100,.19,.03),('shatter',1320,240,.32,.34),('impact',380,110,.36,.54),('wave',250,652,.52,.41),('ring',840,1220,.34,.08)]:
  name=ID+'_'+tag;clip='mlbb_heroes_clip_'+name
  data=bytearray();low=0.
  for j in range(round(44100*secs)):
   t=j/44100;u=t/secs;low=.82*low+.18*rng.uniform(-1,1)
   angle=math.tau*t*(hz+(end-hz)*u/2)
   f=(math.sin(angle)+.38*math.sin(1.502*angle)+.19*math.sin(2.004*angle))*(1-air)+low*air*4
   data+=struct.pack('<h',int(9700*f*min(1,t*180)*(1-u)**2))
  d=ROOT/'sound/sfx'
  with wave.open(str(d/(clip+'.wav')),'wb')as file:file.setparams((1,2,44100,0,'NONE',''));file.writeframes(data)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.,clip=clip,volume=.56)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
def media():
 override=ROOT/'mod.override_info';entries=json.loads(override.read_text())
 for key,stem in zip(['passive','skill','skill2','ult'],['passive','skill-1','skill-2','skill-3']):
  im=Image.open(SRC/'media'/f'{stem}.webp').convert('RGBA');assert im.width>=48
  im.save(ROOT/'icons'/f'{ID}_{key}.png')
 for tag,num in zip(['basic','skill','skill2','ult'],['026','028','025','033']):
  name=ID+'_voice_'+tag;clip='mlbb_heroes_clip_'+name
  d=ROOT/'sound/sfx'
  subprocess.run(['ffmpeg','-v','error','-y','-i',str(SRC/'media'/f'vo_2191_{num}.mp3'),'-ac','1','-ar','44100','-acodec','pcm_s16le',str(d/(clip+'.wav'))],check=True)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
 sounds(entries);write(override,entries)
def main():
 body();effects();media()
 d=json.loads((ROOT/'champion/mlbb_helcurt.data_champion').read_text().replace('helcurt','novaria'))
 d.update(category='Magician',tags=['AP','Magic','Range','CC'],sprite='asset/mlbb_heroes/sprite/novaria_carrier',view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=720,attack=80,magic_power=60,defence=18,magic_resistance=22,move_speed=1020,hp_regen=6)
 d['growth'].update(hp=95,attack=3,magic_power=8,defence=3,magic_resistance=3,move_speed=4)
 for key,cd,dur,start,r,mode,target in [('attack',90,20,8,62000,'Targeting','Enemy'),('skill',480,20,1,72000,'Position','EnemyWithoutTower'),('skill2',540,14,1,132000,'Position','EnemyWithoutTower'),('ult',2160,24,1,145000,'Position','EnemyChampion')]:
  d[key].update(cooltime=cd,duration=dur,start_timing=start,range=r,casting_type=mode,casting_target=target,can_use_with_move=key=='skill2',effect={'type':'Native','effect_ref':'mlbb_heroes:novaria_'+key})
 audit['events']=dict(attack=8,skill=[10,30,50,70,90,110,130],draw=4,shatter=8,echo=10)
 write(ROOT/'champion/mlbb_novaria.data_champion',d)
 write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
