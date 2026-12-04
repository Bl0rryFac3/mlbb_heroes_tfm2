"""Install a single default combat take for each Roger cue."""
from pathlib import Path
import json
import math
import subprocess
import wave

from compile_minotaur import ROOT, write

TAKES = dict(basic='003', skill='011', skill2='008', wolf_skill='014',
             wolf_skill2='005', ult='007', wolf_ult='013')


def main():
    routes_path = ROOT / 'mod.override_info'
    routes = json.loads(routes_path.read_text())
    audit = {}
    for slot, number in TAKES.items():
        sample = f'vo_1391_{number}'
        event = f'mlbb_roger_voice_{slot}'
        clip = 'mlbb_heroes_clip_' + event
        folder = ROOT / 'sound/sfx'
        wav = folder / (clip + '.wav')
        subprocess.run(['ffmpeg', '-nostdin', '-v', 'error', '-y', '-i',
                        str(ROOT / 'source/roger/voices' / (sample + '.mp3')),
                        '-ac', '1', '-ar', '22050', '-c:a', 'pcm_s16le', str(wav)], check=True)
        with wave.open(str(wav)) as file:
            length = math.ceil(file.getnframes() * 60 / file.getframerate()) + 2
        audit[slot] = {'source_file': sample + '.mp3', 'voice_event': event, 'lock_ticks': length}
        write(folder / (event + '.sound_info'), {'plays': [{'delay': 0, 'clip': clip,
             'volume': .5 if slot == 'basic' else .64}]})
        for asset in (event, clip):
            routes['asset/base/sound/sfx/' + asset] = {'type': 'override', 'remapping': 'asset/mlbb_heroes/sound/sfx/' + asset}
    write(routes_path, routes)
    write(ROOT / 'source/roger/voices/selection.json', audit)


if __name__ == '__main__':
    main()
