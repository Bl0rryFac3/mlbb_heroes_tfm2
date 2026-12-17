"""Compile the owner's mounted Barats sheets. Requires Pillow and ffmpeg."""
import json, subprocess
from pathlib import Path
from PIL import Image,ImageDraw,ImageOps
from build_popol_preview import svg
from compile_minotaur import ROOT,pack,place,split,write
SRC=ROOT/'source/barats'
ID='mlbb_barats'
P=(56,65)
SIZE=(112,80)
MAP={'facing':'right','source_foot':[52,74],'render_foot':P,'body':{},'effects':{},'ticks_per_second':60}
tracks={
 'idle':('barats-idle',[7]*9),'run':('barats-walk',[3]*13),
 'hit':('barats-hit',[2]*9),'dead':('barats-death',[3]*8+[40]),
 'bite':('barats-basicattack',[2,2,2,1,1,2,2,2,2,2,2,3,3]),
 'stomp':('barats-passivebiguybasicattack',[2]*5+[4]*4),
 'oil':('barats-skill1',[3,3,5,4,4,4,4,5,4]),
 'launch':('barats-skill2',[3]*8+[2]),
 'charge':('ult-chargeprepare',[2]*9),'rush':('ult-forwardash',[1]*6+[2]*3),
 'swallow':('ult-biteandswallow',[2]*9),'hold':('ult-enemyswallowed',[5]*6+[6]*3),
 'spit':('ult-spitenemy',[2]*3+[3]*4+[2,2])
}
def body():
 buffs=[]; base={}
 for name,(stem,times) in tracks.items():
  frames=split(stem,(120,88),len(times),MAP['body'],source=SRC)
  MAP['body'][stem].update(tag=name,ticks=times)
  base[name]=(frames,times)
 split('Barats_Rider_23x27',(23,27),1,MAP['body'],source=SRC)
 MAP['body']['Barats_Rider_23x27']['use']='reference only, already mounted'
 for level,height in enumerate(range(39,50)):
  anim={}
  for tag,(images,times) in base.items():
   out=[]
   for im in images:
    scale=height/57.
    size=tuple(round(v*scale) for v in im.size)
    pos=P[0]-round(52*scale),P[1]-round(74*scale)
    out.append(place(im.resize(size,Image.Resampling.NEAREST),SIZE,pos))
   for side,clip in [('r',out),('l',[ImageOps.mirror(im) for im in out])]:
    anim[tag+side]=clip,times
    if tag in ['bite','stomp']:anim[tag+'release'+side]=clip[6 if tag=='bite' else 5:],times[6 if tag=='bite' else 5:]
  if level==0:
   idle=anim['idler'][0][0]
   blank=Image.new('RGBA',SIZE)
   carrier={k:([blank],[1])for k in ['main','run','hit','attack','skill','skill2','ult']}
   # A standard still in the unhovered tile. Grid hover advances past
   # that frame, so also export nine idle frames for the roster preview.
   for i,img in enumerate(anim['idler'][0]):
    (ROOT/'icons'/f'barats_draft_idle_{i}.svg').write_text(svg(img.crop((25,21,87,67))))
   still=place(idle,SIZE,(0,-24))
   carrier.update(idle=([still,blank],[1,1]),dead=anim['deadr'])
   pack('sprite','barats_carrier',carrier,P)
   p=ROOT/'sprite/barats_carrier#anim.fanim';a=json.loads(p.read_text())
   seq=a['anims']['idle']['frames'];seq[0]['duration']=.000001;seq[1]['duration']=86400.;write(p,a)
   idle.crop((33,22,79,66)).save(ROOT/'icons/mlbb_barats_portrait.png')
   anim['biter'][0][6].crop((49,23,92,66)).save(ROOT/'icons/mlbb_barats_attack.png')
  ref=pack('effects',f'barats_body_{level}',anim,P)
  for tag in anim:buffs.append(dict(type='Animated',name=f'mlbb_barats_body_{level}{tag}',anim=ref,tag=tag,z=1))
 return buffs
# Pixel grid drawn at native size. The third fang hangs one pixel lower.
# Draw the enamel over the socket. A half fang has an amber root and a dark tip.
FANG=(".#####.","#aaabb#","#caaab#","#caaab#",".#aab#.",".#aab#.","..#ab#.","..#a#..","...#...")
def fangs(value,shine):
 im=Image.new('RGBA',(46,82))
 for j in range(5):
  v=value-2*j
  for y,row in enumerate(FANG):
   for x,k in enumerate(row):
    if k=='.':continue
    if k=='#':rgb=(30,17,30)
    elif v<=0 or (v==1 and y>=4):
     rgb={'c':(122,93,78),'a':(75,55,59),'b':(52,38,49)}[k]
    elif value==10:
     rgb={'c':(255,255,226),'a':(255,208,62) if y<4 else (255,158,36),'b':(202,77,25)}[k]
     if shine==j and y<=4:rgb=(255,255,228)
    elif v==1:rgb={'a':(255,153,44),'c':(255,221,111),'b':(197,74,27)}[k]
    else:rgb={'c':(255,255,249),'a':(255,238,183),'b':(224,151,73)}[k]
    im.putpixel((4+8*j+(x if j<3 else 6-x),7+[0,1,2,1,0][j]+y),rgb+(255,))
 return im
def flare(i):
 im=Image.new('RGBA',(72,90));d=ImageDraw.Draw(im)
 for side in (-1,1):
  for rise,delay in [(-1,0),(1,2),(0,1)]:
   t=i-delay
   if not 0<=t<=5:continue
   for k in range(max(0,2*t-4),2*t+1):
    x=36+side*(21+k);y=18+rise*(3+k//2)
    d.point((x,y),fill='#ffa21f' if t>3 or k<2*t-1 else '#ffffcd')
    if t<=3 and k==2*t:d.point((x,y-1),fill='#fff184')
 return im
def effects(buffs):
 views=[]
 for p in sorted((SRC/'received').glob('[0-9]*.png')):
  n=int(p.stem[:2]);count=8 if n in [4,15,19] else 9
  if n==2:
   clips={}
   for value in range(1,11):
    scan=[-1,0,1,2,3,4] if value==10 else [-1]
    clips[str(value)]=([fangs(value,j) for j in scan],[42,5,5,5,5,5] if value==10 else [6])
   ref=pack('effects','barats_meter',clips,(23,78))
   for value in clips:buffs.append(dict(type='Animated',name='mlbb_barats_grow_'+value,anim=ref,tag=value,z=8))
   MAP['effects'][p.stem]=dict(pivot=[23,78],use='Original sheet retired. Five fangs, one half per stack. Zero hides the meter.')
   continue
  if n==3:
   frames=[flare(i) for i in range(8)]
   ticks=[2,2,2,2,2,3,3,4]
   ref=pack('effects','barats_fx_3',{'0':(frames,ticks)},(36,85))
   views.append(dict(type='Animation',name='mlbb_barats_fx_3_0',anim=ref,tag='0',z=8,is_follow=True))
   MAP['effects'][p.stem]=dict(pivot=[36,85],use='Original sheet retired. Paired sparks on reaching ten.',ticks=ticks)
   continue
  imgs=split(p.stem,(72,72),count,MAP['effects'],source=SRC)
  directional=n in [5,6,8,9,11,12,13,17,18]
  above={1:18,3:65,5:22,7:8,9:21,14:20,15:19,16:24,18:20,20:43}.get(n,0)
  origin=58 if n in [11,12]else 36
  canvas=(128,144);pivot=(64,64+above)
  def render(im,angle):
   im=place(im,canvas,(64-origin,64-36))
   return im.rotate(-angle,center=(64,64),resample=Image.Resampling.NEAREST) if angle else im
  times=[2]*count
  if n==11: times=[3]*8+[6]
  if n==16: times=[5]*6+[6]*3
  if n==17: times=[3]*6+[2]*3
  if n==20: times=[6]*9
  if n==9: times=[1]
  clips={}
  for side in range(8 if directional else 1):
   if n==9:
    for j in range(9):clips[f'{side}_{j}']=([render(imgs[j],side*45)],times)
   else:clips[str(side)]=([render(im,side*45)for im in imgs],times)
  ref=pack('effects',f'barats_fx_{n}',clips,pivot)
  for tag in clips:views.append(dict(type='Animation',name=f'mlbb_barats_fx_{n}_{tag}',anim=ref,tag=tag,z=8 if n in [3,20] else 2,is_follow=n in [3,16,20]))
  MAP['effects'][p.stem].update(pivot=pivot,source_anchor=[origin,36],ticks=times,directions=8 if directional else 1)
 return views
def media():
 override=ROOT/'mod.override_info';entries=json.loads(override.read_text())
 for key,stem in zip(['passive','skill','skill2','ult'],['passive','skill-1','skill-2','skill-3']):
  im=Image.open(SRC/'media'/f'{stem}.webp').convert('RGBA');assert im.width>=48
  im.save(ROOT/'icons'/f'{ID}_{key}.png')
 for tag,num in zip(['basic','skill','skill2','ult'],['014','015','008','001']):
  name=ID+'_voice_'+tag;clip='mlbb_heroes_clip_'+name
  d=ROOT/'sound/sfx'
  subprocess.run(['ffmpeg','-v','error','-y','-i',str(SRC/'media'/f'vo_1991_{num}.mp3'),'-ac','1','-ar','44100','-acodec','pcm_s16le',str(d/(clip+'.wav'))],check=True)
  write(d/(name+'.sound_info'),dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
  for k in (clip,name):entries['asset/base/sound/sfx/'+k]={'remapping':'asset/mlbb_heroes/sound/sfx/'+k,'type':'override'}
 write(override,entries)
def main():
 buffs=body();views=effects(buffs);media()
 d=json.loads((ROOT/'champion/mlbb_paquito.data_champion').read_text().replace('paquito','barats'))
 d.update(category='Tank',tags=['AD','Melee','CC','Tank'],sprite='asset/mlbb_heroes/sprite/barats_carrier',view_buffs=buffs,view_effects=views)
 d['stat'].update(hp=910,attack=88,defence=32,magic_resistance=23,move_speed=1020)
 d['growth'].update(hp=112,attack=4,defence=5,magic_resistance=3)
 for slot,cd,t,lock,r in [('attack',70,10,26,24000),('skill',420,1,36,36000),('skill2',660,1,26,58000),('ult',1560,1,30,60000)]:
  d[slot].update(cooltime=cd,start_timing=t,duration=lock,range=r)
 d['ult'].update(casting_target='EnemyChampion',casting_type='Targeting')
 d['skill2'].update(casting_type='Targeting')
 write(ROOT/'champion/mlbb_barats.data_champion',d)
 MAP['events']={'basic':10,'s1':[5,8,23,32,36],'s2':[6,16,26,46,54],'rush':[18,29],'after_bite':[0,18,48,66,72,80]}
 write(SRC/'frame_map.json',MAP)
if __name__=='__main__':main()
