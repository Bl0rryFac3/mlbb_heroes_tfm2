"""Compile the owner's Hylos sheets, aligned at the ground pivot. Pillow and FFmpeg."""
import json,subprocess,math
from PIL import Image, ImageDraw
from compile_minotaur import ROOT, write, pack, split, place
SRC=ROOT/'source/hylos'
ID='mlbb_hylos'
audit={'facing':'right','body_pivot':[36,58],'fps':60,'body':{},'effects':{}}
views=[];buffs=[]
def body():
 clips={}
 for tag,stem,frames in [
  ('idle','idle',[7]*9),('run','walk',[3]*13),('attack','basicattack',[2]*5+[1,1]+[2]*5+[3]),
  ('hit','hit',[2]*9),('dead','death',[4]*8+[30]),('skill','skill1',[1]*6+[2]*3),
  ('skill2','skill2',[1]*6+[2]*3),('ult','ult',[2,2,2,3,3,3,3,3,3])]:
  name='hylos-'+stem
  ims=split(name,(72,72),len(frames),audit['body'],source=SRC)
  audit['body'][name].update(tag=tag,ticks=frames)
  clips[tag]=(ims,frames)
 pack('sprite','hylos',{k:([place(im,(72,80),(0,0)) for im in ims],t) for k,(ims,t) in clips.items()},(36,58))
 audit['body_canvas']=[72,80]
 clips['idle'][0][0].crop((6,5,66,65)).save(ROOT/'icons/mlbb_hylos_portrait.png')
 clips['attack'][0][7].crop((34,12,72,50)).save(ROOT/'icons/mlbb_hylos_attack.png')
def read(n):
 f=next((SRC/'received').glob('%02d_*.png'%n))
 ims=split(f.stem,(72,72),8 if n in (1,3) else 9,audit['effects'],source=SRC)
 return ims,audit['effects'][f.stem]
def view(name,ref,tag,z,follow=False):
 views.append(dict(type='Animation',name=ID+'_'+name,anim=ref,tag=tag,z=z,is_follow=follow))
def effects():
 for n,name,size,pivot,ticks,z in [
 (1,'contact',(40,40),(20,40),[1]*8,4),(2,'ready',(72,96),(36,81),[5]*9,5),
 (3,'impact',(80,80),(40,60),[2]*8,5),(4,'stun',(72,100),(36,95),[5]*8+[8],6),
 (5,'open',(84,144),(42,72),[2]*9,0),(6,'ring',(80,240),(40,120),[7]*8+[4],0),
 (7,'pulse',(108,190),(54,95),[2]*9,1),(12,'heal',(100,100),(50,72),[3]*9,4)]:
  frames,a=read(n)
  a.update(tag=name,ticks=ticks,pivot=pivot,canvas=size)
  if n in (2,4):frames=[place(im,size,(0,0)) for im in frames]
  else:frames=[im.resize(size,Image.Resampling.NEAREST)for im in frames]
  ref=pack('effects','hylos_'+name,{'play':(frames,ticks)},pivot)
  if n in (2,6):buffs.append(dict(type='Animated',name=ID+'_'+name,anim=ref,tag='play',z=z))
  else:view(name,ref,'play',z,n in (5,7,12))
 stack,a=read(8)
 clips={}
 for n in range(1,9):
  im=Image.new('RGBA',(40,84));d=ImageDraw.Draw(im)
  for j in range(4):
   x=5+8*j
   d.polygon([(x+3,3),(x+7,7),(x+3,11),(x-1,7)],fill='#071630')
   d.polygon([(x+3,4),(x+6,7),(x+3,10),(x,7)],fill='#275376')
   if n>2*j:
    jewel=stack[n-1].crop((32,31,41,42)).resize((7,7),Image.Resampling.NEAREST)
    if n==2*j+1:jewel=jewel.crop((0,0,4,7))
    im.alpha_composite(jewel,(x,4))
    if n>2*j+1:d.polygon([(x+3,4),(x+6,7),(x+3,10),(x,7)],outline='#ffd465' if n==8 else '#72fffc')
    else:d.line((x,7,x+3,7),fill='#72fffc')
  clips[str(n)]=([im],[6])
 ref=pack('effects','hylos_pips',clips,(20,80))
 for tag in clips:view('p'+tag,ref,tag,9)
 a.update(tags=list(clips),pivot=[20,80],interval=6)
 # Reuse the path cells on the timeline. Its source points right.
 road=[]
 for n in [9,10,11]:
  ims,a=read(n)
  a.update(pivot=[128,128],headings=16,role=['aim','open','travel'][n-9])
  road.extend(ims)
 for side in range(16):
  seq=[]
  for i,im in enumerate(road):
   crop=im.crop((2,28,70,45) if i>=18 else (2,24,72,48))
   crop=crop.resize((130,46),Image.Resampling.NEAREST)
   frame=place(crop,(256,256),(116,105))
   frame=frame.rotate(-side*22.5,resample=Image.Resampling.NEAREST,center=(128,128))
   seq.append(frame)
  name=f'hylos_road_{side}'
  ref=pack('effects',name,{'play':(seq,[1]*9+[3]*9+[6]*9)},(128,128))
  f=ROOT/'effects'/(name+'#anim.fanim')
  data=json.loads(f.read_text());frames=data['anims']['play']['frames']
  frames.extend(frames[-9:]*5)
  assert round(sum(x['duration'] for x in frames)*60)==360
  write(f,data);view('road_'+str(side),ref,'play',0)

def media():
 override=ROOT/'mod.override_info';entries=json.loads(override.read_text())
 for key,stem in zip(['passive','skill','skill2','ult'],['passive','skill-1','skill-2','skill-3']):
  im=Image.open(SRC/'media'/f'{stem}.webp').convert('RGBA');assert im.width>=48
  im.save(ROOT/'icons'/f'{ID}_{key}.png')
 for tag,num in zip(['basic','skill','skill2','ult'],['016','002','004','018']):
  name=ID+'_voice_'+tag;clip='mlbb_heroes_clip_'+name
  d=ROOT/'sound/sfx'
  subprocess.run(['ffmpeg','-v','error','-y','-i',str(SRC/'media'/f'vo_1491_{num}.mp3'),'-ac','1','-ar','44100','-acodec','pcm_s16le',str(d/(clip+'.wav'))],check=True)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
 write(override,entries)
def main():
 body();effects();media()
 d=json.loads((ROOT/'champion/mlbb_minotaur.data_champion').read_text().replace('minotaur','hylos'))
 d.update(category='Tank',tags=['AP','Melee','CC','Heal','Tank'],sprite='asset/mlbb_heroes/sprite/hylos',view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=960,attack=85,magic_power=0,defence=36,magic_resistance=28,move_speed=1020,hp_regen=8)
 d['growth'].update(hp=115,attack=4,magic_power=0,defence=5,magic_resistance=3)
 for key,cd,dur,start,r,mode,target in [('attack',70,25,12,24000,'Targeting','Enemy'),('skill',540,12,1,56000,'None','EnemyWithoutTower'),('skill2',60,12,1,36000,'None','EnemyWithoutTower'),('ult',2160,24,9,100000,'Position','EnemyChampion')]:
  d[key].update(cooltime=cd,duration=dur,start_timing=start,range=r,casting_type=mode,casting_target=target,can_use_with_move=key in ('skill','skill2'),effect={'type':'Native','effect_ref':'mlbb_heroes:hylos_'+key})
  audit['body'][next(k for k,v in audit['body'].items() if v['tag']==key)]['commit_tick']=start
 write(ROOT/'champion/mlbb_hylos.data_champion',d)
 write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
