"""Compile the owner's Fanny PNGs. Run from the source ZIP with Python 3 and Pillow."""
from pathlib import Path
from PIL import Image
import csv, json, sys
ROOT=Path(__file__).resolve().parents[1]
ART=ROOT/"source/fanny/visuals"
ROWS=[]
def frames(name,w,h,n):
    im=Image.open(ART/(name+".png")).convert("RGBA")
    assert im.width%w==im.height%h==0, name
    cells=[im.crop((x,y,x+w,y+h)) for y in range(0,im.height,h) for x in range(0,im.width,w)]
    assert [bool(c.getbbox()) for c in cells]==[True]*n+[False]*(len(cells)-n), name
    return cells[:n]
def pad(f,size,xy=None):
    x,y=xy or ((size[0]-f.width)//2,(size[1]-f.height)//2)
    dst=Image.new("RGBA",size)
    dst.paste(f,(x,y))
    assert dst.getchannel("A").histogram()[1:]==f.getchannel("A").histogram()[1:], "Unexpected clipping"
    return dst
def track(cells,ms):
    times=ms if isinstance(ms,list) else [ms/len(cells)]*len(cells)
    assert len(times)==len(cells) and min(times)>0
    return list(zip(cells,times))
def put(path,clips):
    w,h=next(iter(clips.values()))[0][0].size
    sheet=Image.new('RGBA',(w*max(map(len,clips.values())),h*len(clips)))
    anims={}
    for j,(tag,clip) in enumerate(clips.items()):
        entries=[]
        for i,(f,t) in enumerate(clip):
            assert f.size==(w,h) and f.getbbox()
            sheet.paste(f,(w*i,h*j))
            entries.append(dict(duration=t/1000,data=dict(x=w*i,y=h*j,w=w,h=h)))
        anims[tag]=dict(frames=entries)
    sheet.save(ROOT/(path+"#sheet.png"))
    (ROOT/(path+"#anim.fanim")).write_text(json.dumps(dict(anims=anims),indent=2)+"\n")
def vest(f):
    pts=[(x,y) for x in range(72) for y in range(72) if f.getpixel((x,y))[:3] in ((42,35,87),(83,78,162))]
    return tuple(round(sum(q)/len(q),2) for q in zip(*pts)) if pts else (None,None)
def main():
    # 1-based source frames. Keep the two alternating support legs.
    # Walk 1 is standing. 12/13 reprise 2/3 and break the cyclic phase.
    body={}
    for tag,name,count,choice,ms in [
        ("idle","fanny-idle",9,None,1400),
        ("run","fanny-walk",13,range(2,12),480),
        ("attack","fanny-basicattack",13,None,[35,40,45,40,32]+[(20000/60-192)/8]*8),
        ("skill","fanny-skill1",13,None,[24,23,23,25]+[205/9]*9),
        # The launch flash covers anticipation. Every restart opens in a pull.
        # Avoid twelve standing frames before the first readable lunge.
        ("skill2","fanny_skill2",21,range(13,22),[24,26,32,34,34,36,38,38,38]),
        ("ult","fanny-ult",13,None,[21,21,22,51,56]+[(32000/60-171)/8]*8),
        ("hit","fanny-hit",9,None,375),("dead","fanny-death",9,None,1280)]:
        src=frames(name,72,72,count)
        ids=list(choice or range(1,count+1))
        cells=[]
        for i in ids:
            f=src[i-1]
            x,y=vest(f)
            # The 88-pixel frame flips around x=43.5. Keep grounded strides on
            # this axis. Leave vertical bob and authored blade follow-through intact.
            dx,dy=10,-6
            if tag=="run":
                dx=round(43.5-x)
            if tag=="skill2":
                dx,dy=round(43.5-x),round(32-y)
            cells.append(pad(f,(88,72),(dx,dy)))
            ROWS.append([tag,name,i,*f.getbbox(),x,y,dx,dy])
        body[tag]=track(cells,ms)
        elapsed=0
        for row,(_,dt) in zip(ROWS[-len(cells):],body[tag]):
            row.extend([round(elapsed,4),round(dt,4)])
            elapsed+=dt
    put("sprite/fanny",body)
    def fx(name,w,h,n,size,ms,xy=None):
        src=frames(name,w,h,n)
        return track([pad(f,(size,size),xy) for f in src],ms)
    for asset,name,tag,w,h,n,size,ms,xy in [
        ("tornado","03_s1_tornado_strike","skill",100,100,9,128,320,None),
        ("cable_start","04_s2_cable_start","skill",64,52,7,64,120,None),
        ("cable_impact","07_s2_anchor_impact","impact",24,24,4,48,200,None),
        ("cut_throat","08_ult_cut_throat","ult",128,128,9,128,300,None),
        # Sheet 09 stays in the editable set. Pose five already includes its own sword arc.
        ("shared_hit","10_shared_hit","spark",72,72,6,72,120,None),
        ("takeoff","11_ult_takeoff","leave",72,72,5,96,145,(12,-2))]:
        put("effects/fanny_"+asset,{tag:fx(name,w,h,n,size,ms,xy)})
    put("effects/fanny_prey_mark",{"mark_"+str(k):fx("0%d_passive_prey_mark_%d"%(k,k),60,64,9,64,450,(2,-22)) for k in [1,2]})
    tether={}
    for kind,n,png,w in [('wire',12,"06_s2_cable_wire",32),("hook",24,"05_s2_cable_hook",24)]:
        img=pad(frames(png,w,16,1)[0],(48,48))
        if kind=='hook':tether['hook']=track([img],200)
        for i in range(n):
            tether[kind+"_"+str(i)]=track([img.rotate(-15*i)],1000/60)
    put("effects/fanny_hook",{"hook":tether.pop("hook"),**tether})
    for rel,indent in [("champion/fanny.data_champion",1),("override/fanny_native.data_champion",2)]:
        f=ROOT/rel
        d=json.loads(f.read_text())
        # The native hit already plays the finishing slash once, at contact.
        d["ult"]["effect"]["effects"]=[e for e in d["ult"]["effect"]["effects"] if e.get("name")!="mlbb_fanny_cut_throat"]
        for kind,key in [("takeoff","leave"),("shared_hit","spark")]:
            name="mlbb_fanny_"+kind
            if not any(e["name"]==name for e in d["view_effects"]):
                d["view_effects"].append(dict(type="Animation",name=name,anim="asset/mlbb_heroes/effects/fanny_"+kind,tag=key,z=2))
        f.write_text(json.dumps(d,ensure_ascii=False,indent=indent)+"\n")
    if len(sys.argv)>1:
        with open(sys.argv[1],"w",newline="") as file:
            csv.writer(file).writerows([["tag","sheet","source_1","left","top","right_exclusive","bottom_exclusive","vest_x","vest_y","dx","dy","start_ms","duration_ms"],*ROWS])
if __name__=="__main__":
    main()
