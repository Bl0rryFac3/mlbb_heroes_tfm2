"""Helcurt. Run from the extracted source with Pillow and FFmpeg installed."""
import json,subprocess
from PIL import Image,ImageOps,ImageDraw
from build_popol_preview import svg
from compile_minotaur import ROOT, write, pack, split, place
SRC=ROOT/'source/helcurt'
ID='mlbb_helcurt'
N=Image.Resampling.NEAREST
audit={'facing':'right','body_pivot':[50,65],'render_pivot':[42,54],'fps':60,'body':{},'effects':{}}
views=[];buffs=[]
def view(name,ref,tag,z,follow=False):
 views.append(dict(type='Animation',name=ID+'_'+name,anim=ref,tag=tag,z=z,is_follow=follow))
def buff(name,ref,tag,z):
 buffs.append(dict(type='Animated',name=ID+'_'+name,anim=ref,tag=tag,z=z))
def body():
 anim={}
 for tag,stem,t in [
 ('idle','idle',[7]*9),('run','walk',[3]*13),('stalk','passiveprowlermovement',[3]*13),
 ('crouch','passiveshadowofstyx',[4]*9),('attack','basickattack',[2,2,1,1,1,1,2,1,1,2,2,2,2]),
 ('hit','hit',[2]*9),('dead','death',[4]*8+[30]),('skill','skill1',[2,2,2,1,2,1,1,2,2]),
 ('skill2','skill2',[2]*9),('ult','ult',[1]*9)]:
  name='helcurt-'+stem
  ims=split(name,(100,72),len(t),audit['body'],source=SRC)
  if tag=='crouch':ims+=ims[-2:0:-1];t+=t[-2:0:-1]
  audit['body'][name].update(tag=tag,ticks=t)
  frames=[im.resize((84,60),N)for im in ims]
  for side,clip in [('r',frames),('l',[ImageOps.mirror(im)for im in frames])]:
   anim[tag+side]=clip,t
   if tag=='attack':anim['release'+side]=clip[6:],t[6:]
 ref=pack('effects','helcurt_body',anim,(42,54))
 for tag in anim:buff('body_'+tag,ref,tag,1)
 idle=anim['idler'][0][0];blank=Image.new('RGBA',(84,60))
 for i,img in enumerate(anim['idler'][0]):
  (ROOT/'icons'/f'helcurt_draft_idle_{i}.svg').write_text(svg(img.crop((7,3,67,57))))
 carrier={k:([blank],[1])for k in ['main','run','hit','attack','skill','skill2','ult']}
 carrier.update(idle=([place(idle,(84,60),(0,-7)),blank],[1,1]),dead=anim['deadr'])
 pack('sprite','helcurt_carrier',carrier,(42,54))
 p=ROOT/'sprite/helcurt_carrier#anim.fanim';a=json.loads(p.read_text())
 seq=a['anims']['idle']['frames'];seq[0]['duration']=.000001;seq[1]['duration']=86400.;write(p,a)
 idle.crop((9,6,60,57)).save(ROOT/'icons/mlbb_helcurt_portrait.png')
 anim['attackr'][0][6].crop((32,4,76,48)).save(ROOT/'icons/mlbb_helcurt_attack.png')
def read(n):
 f=next((SRC/'received').glob('%02d_*.png'%n))
 ims=split(f.stem,(72,72),8 if n in (11,15,16) else 9,audit['effects'],source=SRC)
 return ims,audit['effects'][f.stem]
def effects():
 for n,name,size,pivot,t,z in [
 (1,'aura',(100,72),(50,36),[4]*9,0),(5,'departure',(96,88),(48,45),[1]*9,2),
 (7,'ring',(116,108),(58,54),[2]*9,0),(8,'fear',(74,106),(37,105),[3]*9,8),
 (9,'windup',(74,74),(37,56),[1]*9,4),(11,'impact',(50,50),(25,42),[1]*8,5),
 (13,'sigil',(100,124),(50,123),[3]*9,7),(14,'night',(150,116),(75,60),[4]*9,0),
 (16,'heal',(62,62),(31,50),[2]*8,5)]:
  ims,a=read(n);a.update(name=name,canvas=size,pivot=pivot,ticks=t)
  out=[im.resize(size,N)for im in ims]
  ref=pack('effects','helcurt_'+name,{'play':(out,t)},pivot)
  if n in (1,14):buff(name,ref,'play',z)
  else:view(name,ref,'play',z,n in (9,13,16))
 for i in (6,15):
  _,a=read(i);a.update(use='omitted, baked into body')
 fog,a=read(2);fade,b=read(4)
 out=fog+(fog[6:]+fog[7:5:-1])*4+fade
 ticks=[2]*9+[4]*20+[2]*8+[6]
 assert sum(ticks)==120
 a.update(ticks=ticks,pivot=[52,80],hold='reuse spread 6-8');b.update(tag='fog tail')
 ref=pack('effects','helcurt_fog',{'play':([x.resize((104,160),N)for x in out],ticks)},(52,80))
 view('fog',ref,'play',0)
 ims,a=read(10);clips={}
 for i in range(32):
  for j in range(8):
   blade=ims[j].crop((20,20,52,52)).resize((22,22),N)
   clips[f'{i}_{j}']=([blade.rotate(-i*11.25,resample=N)],[1])
 a.update(pivot=[11,31],orientations=32,step=6000,ticks=8)
 ref=pack('effects','helcurt_dart',clips,(11,31))
 for tag in clips:view('dart_'+tag,ref,tag,5)
 ims,a=read(12);a.update(pivot=[22,77],slots=5)
 clips={}
 for n in range(6):
  frames=[]
  for light in range(3 if n==5 else 1):
   im=Image.new('RGBA',(44,80));d=ImageDraw.Draw(im)
   for j in range(5):
    x=2+8*j
    d.polygon([(x,9),(x+1,4),(x+7,1),(x+5,8),(x+2,10)],fill='#0d071b',outline='#dfa3fe' if light==2 else '#7c6396')
    if j<n:
     im.alpha_composite(ims[4+light].crop((32,33,40,40)),(x,3))
     d.polygon([(x+1,8),(x+2,5),(x+6,3),(x+4,7)],fill=['#bf57ff','#dd82ff','#efb5ff'][light])
     d.line((x+3,5,x+6,3),fill='#f7dfff')
   frames.append(im)
  clips[str(n)]=(frames,[24,8,6] if n==5 else [10])
 ref=pack('effects','helcurt_meter',clips,(22,77))
 for tag in clips:buff('meter_'+tag,ref,tag,9)

def media():
 override=ROOT/'mod.override_info';entries=json.loads(override.read_text())
 for key,stem in zip(['passive','skill','skill2','ult'],['passive','skill-1','skill-2','skill-3']):
  im=Image.open(SRC/'media'/f'{stem}.webp').convert('RGBA');assert im.width>=48
  im.save(ROOT/'icons'/f'{ID}_{key}.png')
 for tag,num in zip(['basic','skill','skill2','ult'],['006','007','011','001']):
  name=ID+'_voice_'+tag;clip='mlbb_heroes_clip_'+name
  d=ROOT/'sound/sfx'
  subprocess.run(['ffmpeg','-v','error','-y','-i',str(SRC/'media'/f'vo_1511_{num}.mp3'),'-ac','1','-ar','44100','-acodec','pcm_s16le',str(d/(clip+'.wav'))],check=True)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
 write(override,entries)
def main():
 body();effects();media()
 d=json.loads((ROOT/'champion/mlbb_hylos.data_champion').read_text().replace('hylos','helcurt'))
 d.update(category='Assassin',tags=['AD','Melee','CC'],sprite='asset/mlbb_heroes/sprite/helcurt_carrier',view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=790,attack=94,magic_power=0,defence=22,magic_resistance=20,move_speed=1100,hp_regen=6)
 d['growth'].update(hp=96,attack=6,magic_power=0,defence=4,magic_resistance=3)
 for key,cd,dur,start,r,mode,target in [('attack',58,20,8,23000,'Targeting','Enemy'),('skill',720,15,1,52000,'Position','EnemyWithoutTower'),('skill2',240,18,1,48000,'Position','EnemyWithoutTower'),('ult',1920,4,1,90000,'None','EnemyChampion')]:
  d[key].update(cooltime=cd,duration=dur,start_timing=start,range=r,casting_type=mode,casting_target=target,can_use_with_move=key=='ult',effect={'type':'Native','effect_ref':'mlbb_heroes:helcurt_'+key})
  audit['body'][next(k for k,v in audit['body'].items() if v['tag']==key)]['commit_tick']=start
 audit['events']=dict(attack=8,blink=6,impact=9,stingers=[7,9,11,13,15],night=1)
 write(ROOT/'champion/mlbb_helcurt.data_champion',d)
 write(SRC/'frame_map.json',audit)
if __name__=='__main__':main()
