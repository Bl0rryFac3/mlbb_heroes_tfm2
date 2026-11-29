"""Cut the supplied Saber sheets and compile the Windows runtime assets."""
import hashlib
import json
import math
import subprocess
import wave

from PIL import Image

from compile_minotaur import ROOT, pack, place, svg, write

ID = 'mlbb_saber'
SOURCE = ROOT / 'source/saber'
PIVOT = (48, 63)
BODY = (96, 80)

BODY_FILES = {
    'idle': 'saber-idle', 'run': 'saber-walk',
    'attack': 'saber-basic attack a', 'attack_b': 'saber-basic attack b',
    'hit': 'saber-hit', 'dead': 'saber-death', 'skill': 'saber-skill1',
    'dash': 'S2 — Charge', 'empowered': 'S2 — Empowered basic',
    'approach': 'Ultimate — Approach ·', 'lift': 'Ultimate — Lift and first cut',
    'second': 'Ultimate — Second cut', 'final': 'Ultimate — Finisher',
    'landing': 'Ultimate — Landing',
}


def compile_body(audit):
    body = {}
    for tag, file in BODY_FILES.items():
        count = 5 if tag in ('hit', 'approach', 'lift', 'second') else 9
        body[tag] = [place(frame, BODY, (12, 4))
                     for frame in split_from_saber(file, (72, 72), count, audit)]
    clips = {
        'idle': (body['idle'], [8] * 9),
        'run': (body['run'], [4] * 9),
        'attack': (body['attack'], [2, 2, 2, 2, 2, 2, 2, 2, 4]),
        'attack_b': (body['attack_b'], [4, 4, 2, 2, 1, 1, 1, 1, 4]),
        'hit': (body['hit'], [2] * 5),
        'dead': (body['dead'], [5] * 8 + [30]),
        'skill': (body['skill'], [2, 2, 2, 2, 3, 3, 3, 2, 2]),
        'skill2': (body['dash'][:2], [3, 3]),
        'dash_land': (body['dash'][8:], [5]),
        'empowered': (body['empowered'], [2, 2, 2, 2, 3, 2, 2, 2, 3]),
        'ult': (body['approach'][:4], [2] * 4),
        'ult_hit1': (body['approach'][4:] + body['lift'][1:], [2, 3, 3, 3, 4]),
        'ult_hit2': (body['second'][1:] + body['final'][:4], [3, 2, 2, 2, 2, 2, 2, 2]),
        'ult_hit3': (body['final'][4:] + body['landing'][1:], [2, 2, 2, 2, 2] + [1] * 8),
        'saber_recover': (body['idle'][:1], [2]),
    }
    # Travel clips reuse the supplied motion. Repeating the last distinct pose gives
    # a whole number of simulation ticks for each legal travel duration.
    for ticks in range(1, 11):
        travel = body['dash'][2:8]
        frames = [travel[i * len(travel) // ticks] for i in range(ticks)]
        clips[f'dash_{ticks}'] = (frames, [1] * ticks)
    assert sum(clips['attack'][1][:4]) == sum(clips['attack_b'][1][:2]) == 8
    assert sum(clips['ult_hit1'][1]) == 15 and sum(clips['ult_hit2'][1]) == 17
    audit['body'] = {'pivot': PIVOT, 'cell': BODY, 'frame_ticks':
                     {tag: ticks for tag, (_, ticks) in clips.items()}}
    return pack('sprite', 'saber', clips, PIVOT), body


def split_from_saber(name, cell, count, audit):
    path = SOURCE / 'received' / f'{name}.png'
    with Image.open(path) as image:
        sheet = image.convert('RGBA')
    w, h = cell
    assert sheet.width % w == sheet.height % h == 0, path
    frames = [sheet.crop((x, y, x + w, y + h))
              for y in range(0, sheet.height, h) for x in range(0, sheet.width, w)]
    assert [i for i, f in enumerate(frames) if f.getbbox()] == list(range(count)), name
    audit['inputs'][name] = dict(sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                                  sheet=sheet.size, cell=cell,
                                  alpha_bounds=[f.getbbox() for f in frames])
    return frames[:count]


def compile_effects(audit):
    views = []
    def binding(name, anim, tag='play', z=1):
        views.append(dict(type='Animation', name=f'{ID}_{name}', anim=anim, tag=tag,
                          is_follow=False, z=z))

    def strip(name, cell, count):
        return split_from_saber(name, cell, count, audit)

    strip('Basic attack A', (49, 49), 9)
    strip('Basic attack B', (49, 48), 9)
    single = strip('Saber_S2_Empowered_Crescent', (42, 50), 1)
    crescent = strip('S2 empowered cut · striking hand', (42, 50), 9)
    audit['crescent_first_is_reference'] = single[0].tobytes() == crescent[0].tobytes()
    spark = strip('S1 impact · victim', (16, 16), 6)
    orbit = strip('S1 orbit blade · individual sword slot', (60, 52), 9)
    blade = strip('S1 launched sword · projectile', (64, 52), 9)
    wake = strip('S2 dash wake · actual travel path', (58, 36), 3)

    anim = pack('effects', 'saber_impact', {'play': (spark, [2] * 6)}, (8, 8))
    binding('impact', anim)
    # The render point follows the simulation position. Pivot around each supplied blade's center.
    orbit_clips = {
        f'blade_{i}': ([place(f, (68, 60), (4, 4))], [1])
        for i, f in enumerate(orbit[:8])
    }
    anim = pack('effects', 'saber_orbit', orbit_clips, (33, 33))
    for i, tag in enumerate(orbit_clips):
        for layer, z in [('front', 2), ('back', -1)]:
            binding(f'orbit_{layer}_{i}', anim, tag, z)
    for layer, frames, size, anchor, pad, ticks, degrees in [
        ('shot', blade[:3], (96, 96), (48, 48), (17, 19), [1, 1, 1], range(0, 360, 45)),
        ('wake', wake, (112, 112), (56, 56), (13, 40), [2, 2, 2], range(0, 360, 45)),
        ('crescent', crescent, (64, 60), (32, 30), (24, 5), [1, 1, 1, 1, 1, 2, 2, 2, 2], (0, 180)),
    ]:
        clips = {}
        for i, angle in enumerate(degrees):
            posed = [place(f, size, pad) for f in frames]
            if layer == 'crescent' and angle == 180:
                posed = [f.transpose(Image.Transpose.FLIP_LEFT_RIGHT) for f in posed]
            else:
                posed = [f.rotate(-angle, resample=Image.Resampling.NEAREST) for f in posed]
            clips[f'dir_{i}'] = (posed, ticks)
        anim = pack('effects', f'saber_{layer}', clips, anchor)
        for i, tag in enumerate(clips):
            binding(f'{layer}_{i}', anim, tag)
    return views


def compile_icons(body):
    for i, frame in enumerate(body['idle']):
        (ROOT / 'icons' / f'saber_draft_idle_{i}.svg').write_text(svg(frame))
    body['idle'][0].crop((30, 17, 69, 57)).save(ROOT / 'icons' / f'{ID}_portrait.png')
    icon = body['attack'][4].crop(body['attack'][4].getbbox())
    tile = Image.new('RGBA', (64, 64), '#171923')
    tile.alpha_composite(icon, ((64 - icon.width) // 2, (64 - icon.height) // 2))
    tile.save(ROOT / 'icons' / f'{ID}_attack.png')
    for slot, file in [('passive', "Enemy's_Bane"), ('skill', 'Orbiting_Swords'),
                       ('skill2', 'Charge'), ('ult', 'Triple_Sweep')]:
        with Image.open(SOURCE / 'media' / f'{file}.png') as official:
            official.convert('RGBA').save(ROOT / 'icons' / f'{ID}_{slot}.png')


def compile_voices(audit):
    overrides_path = ROOT / 'mod.override_info'
    overrides = json.loads(overrides_path.read_text())
    sound = ROOT / 'sound/sfx'
    for slot, filename, volume in [('basic', 'Audio031-basic01.ogg', .58),
                                    ('ult', 'Audio031-ult.ogg', .67)]:
        event = f'{ID}_voice_{slot}'
        clip = f'mlbb_heroes_clip_{event}'
        path = sound / f'{clip}.wav'
        subprocess.run(['ffmpeg', '-v', 'error', '-y', '-i', str(SOURCE / 'media' / filename),
                        '-ac', '1', '-ar', '22050', '-c:a', 'pcm_s16le', str(path)], check=True)
        write(sound / f'{event}.sound_info', {'plays': [{'delay': 0, 'clip': clip, 'volume': volume}]})
        for name in (event, clip):
            overrides[f'asset/base/sound/sfx/{name}'] = {
                'remapping': f'asset/mlbb_heroes/sound/sfx/{name}', 'type': 'override'}
        with wave.open(str(path)) as recording:
            duration = recording.getnframes() / recording.getframerate()
        audit['voices'][slot] = dict(source=filename, duration=duration,
                                     lock_ticks=math.ceil(duration * 60) + 2)
    write(overrides_path, overrides)


def main():
    audit = {'inputs': {}, 'voices': {}}
    sprite, body = compile_body(audit)
    views = compile_effects(audit)
    compile_icons(body)
    compile_voices(audit)
    path = ROOT / 'champion' / f'{ID}.data_champion'
    stats = 'hp attack magic_power defence magic_resistance move_speed hp_regen stack crit_chance'.split()
    data = dict(id=ID, category='Assassin', tags=['AD', 'Melee', 'CC'], sprite=sprite, anim_prefix='',
                stat=dict(zip(stats, [810, 96, 0, 25, 22, 1100, 6, 0, 0])),
                growth=dict(zip(stats, [100, 7, 0, 4, 3, 5, 0, 0, 0])),
                passive=dict(passive_ref='mlbb_heroes:saber_passive'), view_effects=views,
                skill_icons=[f'asset/mlbb_heroes/icons/{ID}_{slot}'
                             for slot in ('skill', 'skill2', 'ult')])
    for slot, effect, duration, cd, distance, cast, target in [
        ('attack', 'basic', 20, 60, 23_000, 'Targeting', 'Enemy'),
        ('skill', 'orbit', 23, 300, 38_000, 'None', 'EnemyWithoutTower'),
        ('skill2', 'charge', 21, 240, 45_000, 'Direction', 'EnemyWithoutTower'),
        ('ult', 'ultimate', 58, 1320, 50_000, 'Targeting', 'EnemyChampion'),
    ]:
        data[slot] = dict(action_name=slot, description=f'#asset/base/text/champion?description.{ID}.{slot}',
                          duration=duration, cooltime=cd, start_timing=0, cancelable=slot == 'attack',
                          range=distance, casting_type=cast, casting_target=target,
                          can_use_with_move=False, attack_type='BaseAttack' if slot == 'attack' else 'Skill',
                          effect=dict(type='Native', effect_ref=f'mlbb_heroes:saber_{effect}'))
    write(path, data)
    write(SOURCE / 'frame_map.json', audit)


if __name__ == '__main__':
    main()
