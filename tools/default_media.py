"""Reproduce the private 265 default-skin art and voice bank from local sources."""
from pathlib import Path
import json, re, subprocess, wave, math, array
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]

def write(p,obj):
    p.write_text(json.dumps(obj, ensure_ascii=False, indent=2)+'\n', encoding='utf8')

def apply(hero):
    src = ROOT/'source'/hero/'media'
    overrides=ROOT/'mod.override_info'
    entries=json.loads(overrides.read_text(encoding='utf8'))
    out={overrides}
    for tag, stem in zip(('passive','skill','skill2','ult'),('passive','skill-1','skill-2','skill-3')):
        p=ROOT/'icons'/f'mlbb_{hero}_{tag}.png'
        im=Image.open(src/(stem+'.webp')).convert('RGBA')
        assert im.size==(100,100)
        im.save(p)
        out.add(p)
    engine=ROOT/'sdk/candidate/audio.rs'
    rust=engine.read_text(encoding='utf8')
    new=[]
    for tag,rec in json.loads((src/'default.json').read_text(encoding='utf8')).items():
        assert rec['skin_name']=='Default'
        actor='lieh' if tag.startswith('lieh_') else hero
        name=f"mlbb_{actor}_voice_{tag.split('_')[-1]}"
        clip='mlbb_heroes_clip_'+name
        folder=ROOT/'sound/sfx'
        wav=folder/(clip+'.wav')
        event=folder/(name+'.sound_info')
        pcm=subprocess.check_output(['ffmpeg','-v','error','-i',str(src/Path(rec['mp3_path']).name),'-ac','1','-ar','44100','-f','f32le','-'])
        x=array.array('f',pcm)
        scale=26000/max(map(abs,x))
        frames=array.array('h',(round(i*scale) for i in x))
        # Keep the original words at their original speed. Fade only the quiet
        # reverb tail (below 1% of peak). Recompute the lock from the actual WAV.
        end_ms = {'mlbb_yin_voice_ult':1850, 'mlbb_lieh_voice_skill':1750,
                  'mlbb_lieh_voice_skill2':1400}.get(name)
        if end_ms:
            end = end_ms * 44100 // 1000
            fade = 4410
            assert end <= len(frames) and max(map(abs,frames[end-fade:])) <= 260
            del frames[end:]
            for j in range(fade):
                frames[end-fade+j]=round(frames[end-fade+j]*(fade-1-j)/(fade-1))
        with wave.open(str(wav),'wb') as f:
            f.setparams((1,2,44100,0,'NONE',''))
            f.writeframes(frames.tobytes())
        ticks=math.ceil(len(frames)*60/44100)
        out.update((wav,event))
        write(event,dict(plays=[dict(delay=0.0,clip=clip,volume=0.68)]))
        for key in [name,clip]:
            entries['asset/base/sound/sfx/'+key]=dict(remapping='asset/mlbb_heroes/sound/sfx/'+key,type='override')
        line=f'"{name}" => {ticks},'
        rust,n=re.subn('"'+name+r'" => \d+,',line,rust)
        if not n: new.append("        "+line+"\n")
    if new:
        i=rust.index('        "mlbb_thamuz_voice_basic"')
        rust=rust[:i]+''.join(new)+rust[i:]
    engine.write_text(rust,encoding='utf8')
    write(overrides,entries)
    return out

if __name__=='__main__':
    for hero in ('alice','thamuz','yin'):apply(hero)
