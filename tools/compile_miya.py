"""Build Miya's runtime files from the supplied animation grids and media."""
from __future__ import annotations

import hashlib
import json
import math
import subprocess
import wave

from PIL import Image, ImageDraw

from compile_minotaur import ROOT, pack, place, write

ID = 'mlbb_miya'
SOURCE = ROOT / 'source' / 'miya'
BODY = (96, 80)
PIVOT = (48, 62)
BODY_FILES = {
    'idle': ('miya-idle', (52, 46), 9, [8] * 9),
    'run': ('miya-run', (72, 72), 9, [4] * 9),
    'hit': ('miya-hit', (72, 72), 5, [2] * 5),
    'dead': ('miya-death', (72, 72), 9, [5] * 8 + [30]),
    'attack': ('miya-basic attack', (72, 72), 9, [2] * 8 + [4]),
    'skill': ('miya-S1 — Moon Arrow activation', (72, 72), 9, [1] * 6 + [2] * 3),
    'skill2': ('miya-S2 — Arrow of Eclipse', (72, 72), 9, [1, 1, 1, 1, 2, 2, 3, 4, 5]),
    'ult': ('miya-Ultimate — Hidden Moonlight', (72, 72), 9, [1, 1, 1, 1, 1, 1, 2, 1, 1]),
}
ICONS = {
    'passive': 'Moon_Blessing.png',
    'skill': 'Moon_Arrow.png',
    'skill2': 'Arrow_of_Eclipse.png',
    'ult': 'Hidden_Moonlight.png',
}
VOICES = {
    'basic': ('Audio011-v2-basic01.ogg', .54, 'Committed basic projectile'),
    'skill': ('Audio011-v2-basic02.ogg', .56, 'Effort-grunt proxy at Moon Arrow activation'),
    'skill2': ('Audio011-v2-basic03.ogg', .60, 'Effort-grunt proxy at Arrow of Eclipse release'),
    'ult': ('Audio011-v2-ult02.ogg', .65, 'Accepted Hidden Moonlight cast'),
}


def read_frames(name, cell, count, audit):
    path = SOURCE / 'received' / (name + '.png')
    with Image.open(path) as image:
        sheet = image.convert('RGBA')
    w, h = cell
    assert sheet.width % w == sheet.height % h == 0, name
    frames = [sheet.crop((x, y, x+w, y+h))
              for y in range(0, sheet.height, h) for x in range(0, sheet.width, w)]
    assert [i for i, frame in enumerate(frames) if frame.getbbox()] == list(range(count)), name
    audit['sheets'][path.name] = {
        'sha256': hashlib.sha256(path.read_bytes()).hexdigest(),
        'sheet': sheet.size,
        'cell': cell,
        'bounds': [frame.getbbox() for frame in frames],
    }
    return frames[:count]


def body_atlas(audit):
    clips = {}
    for tag, (name, cell, count, timing) in BODY_FILES.items():
        frames = read_frames(name, cell, count, audit)
        if tag == 'attack':
            frames[3].paste((0, 0, 0, 0), (54, 26, 72, 42))
        if tag == 'skill2':
            frames[6].paste((0, 0, 0, 0), (55, 0, 72, 31))
        offset = (22, 17) if tag == 'idle' else (13, 4)
        clips[tag] = ([place(frame, BODY, offset) for frame in frames], timing)
    assert sum(clips['attack'][1][:3]) == 6
    assert sum(clips['skill2'][1][:6]) == 8
    audit['body'] = {
        'pivot': PIVOT,
        'cell': BODY,
        'frame_ticks': {tag: timing for tag, (_, timing) in clips.items()},
    }
    return pack('sprite', 'miya', clips, PIVOT), clips


def effect_atlases(audit):
    effects, buffs, projectiles = [], [], []

    def effect(name, asset, tag='play', z=1):
        effects.append(dict(type='Animation', name=f'{ID}_{name}', anim=asset,
                            tag=tag, is_follow=False, z=z))

    def read(name, count, cell=(48, 48)):
        return read_frames(name, cell, count, audit)

    for name, sheet in (
        ('primary', 'basic arrow'),
        ('shadow', 'Passive shadow arrow'),
        ('split', 'S1 secondary arrow'),
    ):
        frames = read(sheet, 5)
        asset = pack('effects', f'miya_{name}', {'flight': (frames, [2] * 5)}, (24, 24))
        projectiles.append(dict(type='Animated', name=f'{ID}_{name}_arrow', anim=asset,
                                tag='flight', z=1, repeat=True))

    shards = read('S2 radial shard', 5)
    clips = {}
    for direction, degrees in enumerate(range(0, 360, 60)):
        for index, frame in enumerate(shards):
            rotated = frame.rotate(-degrees, resample=Image.Resampling.NEAREST, center=(24, 24))
            clips[f'{direction}_{index}'] = ([rotated], [1])
    asset = pack('effects', 'miya_shard', clips, (24, 24))
    for tag in clips:
        effect(f'shard_{tag}', asset, tag)

    echo = read('miya-Passive — Moonlight Shadow', 8, (72, 72))[1:6]
    echo[1].paste((0, 0, 0, 0), (54, 26, 72, 43))
    for frame in echo:
        frame.putalpha(frame.getchannel('A').point(lambda value: round(value * .88)))
    effect('echo_right', pack('effects', 'miya_echo_right', {'play': (echo, [3, 3, 3, 4, 5])}, (35, 58)))
    left = [frame.transpose(Image.Transpose.FLIP_LEFT_RIGHT) for frame in echo]
    effect('echo_left', pack('effects', 'miya_echo_left', {'play': (left, [3, 3, 3, 4, 5])}, (36, 58)))

    eclipse = read('S2 descending strike and impact', 8, (72, 72))
    eclipse_clips = {f'fall_{i}': ([frame], [1]) for i, frame in enumerate(eclipse[:4])}
    eclipse_clips['impact'] = (eclipse[4:], [2, 2, 3, 3])
    asset = pack('effects', 'miya_eclipse', eclipse_clips, (36, 65))
    for tag in eclipse_clips:
        effect(tag, asset, tag)

    warning = Image.new('RGBA', (40, 40))
    draw = ImageDraw.Draw(warning)
    draw.ellipse((2, 11, 37, 28), fill=(70, 143, 239, 36), outline=(109, 202, 255, 170))
    effect('warning', pack('effects', 'miya_warning', {'play': ([warning], [1])}, (20, 20)), z=-1)

    root = read('S2 root', 9)
    root_asset = pack('effects', 'miya_root', {'play': (root, [6] * 9)}, (24, 24))
    buffs.append(dict(type='Animated', name=f'{ID}_root', anim=root_asset, tag='play', z=-1))

    reveal = read('Ultimate reveal', 5)
    pulse = [reveal[i] for i in (4, 0, 1, 2, 3)]
    effect('reveal', pack('effects', 'miya_reveal', {'play': (pulse, [2, 2, 2, 2, 2])}, (24, 24)))
    spark = [frame.resize((24, 24), Image.Resampling.NEAREST) for frame in pulse[:3]]
    effect('spark', pack('effects', 'miya_spark', {'play': (spark, [2, 2, 2])}, (12, 12)))
    # The ultimate body contains the crescent. Keep the alternate overlay as source only.
    read('Ultimate crescent', 9)

    for stacks in range(1, 6):
        marker = Image.new('RGBA', (38, 68))
        draw = ImageDraw.Draw(marker)
        for index in range(5):
            x = 3 + index * 7
            fill = (127, 232, 255, 255) if index < stacks else (34, 52, 80, 255)
            draw.rectangle((x, 4, x+4, 9), fill=fill, outline=(16, 22, 42, 255))
        name = f'miya_stacks_{stacks}'
        asset = pack('effects', name, {'play': ([marker], [240])}, (19, 64))
        buffs.append(dict(type='Animated', name=f'mlbb_{name}', anim=asset, tag='play', z=1))
    audit['moon_blessing'] = {
        'marker_cell': [38, 68], 'marker_pivot': [19, 64], 'stack_window_ticks': 240,
        'shadow_body_ticks': [3, 3, 3, 4, 5], 'shadow_release_offset_ticks': 3,
        'shadow_horizontal_offset': 28000,
    }

    return effects, buffs, projectiles


def media(clips, audit):
    icons = ROOT / 'icons'
    for slot, filename in ICONS.items():
        source = SOURCE / 'media' / filename
        with Image.open(source) as im:
            assert im.size == (100, 100)
            im.convert('RGBA').save(icons / f'{ID}_{slot}.png')
        page_name = filename.replace('_', '%20')
        audit['media'][filename] = {
            'sha256': hashlib.sha256(source.read_bytes()).hexdigest(),
            'source': f'https://mobile-legends.fandom.com/wiki/File:{page_name}',
        }
    idle = clips['idle'][0][0]
    idle.crop((33, 13, 70, 51)).save(icons / f'{ID}_portrait.png')
    pose = clips['attack'][0][4]
    pose = pose.crop(pose.getbbox())
    basic = Image.new('RGBA', (64, 64), '#171923')
    basic.alpha_composite(pose, ((64-pose.width)//2, (64-pose.height)//2))
    basic.save(icons / f'{ID}_attack.png')
    routes_path = ROOT / 'mod.override_info'
    routes = json.loads(routes_path.read_text())
    sound = ROOT / 'sound' / 'sfx'
    for slot, (filename, volume, trigger) in VOICES.items():
        source = SOURCE / 'media' / filename
        event = f'{ID}_voice_{slot}'
        clip = f'mlbb_heroes_clip_{event}'
        dest = sound / f'{clip}.wav'
        subprocess.run(['ffmpeg', '-nostdin', '-v', 'error', '-y', '-i', str(source),
                        '-ac', '1', '-ar', '22050', '-c:a', 'pcm_s16le', str(dest)], check=True)
        write(sound / f'{event}.sound_info', {'plays': [{'delay': 0, 'clip': clip, 'volume': volume}]})
        for name in (event, clip):
            routes[f'asset/base/sound/sfx/{name}'] = {
                'remapping': f'asset/mlbb_heroes/sound/sfx/{name}', 'type': 'override',
            }
        with wave.open(str(dest)) as wav:
            ticks = math.ceil(wav.getnframes() * 60 / wav.getframerate()) + 2
        audit['media'][filename] = {
            'sha256': hashlib.sha256(source.read_bytes()).hexdigest(),
            'source': f'https://mobile-legends.fandom.com/wiki/File:{filename}',
            'event': event, 'trigger': trigger, 'lock_ticks': ticks,
        }
    write(routes_path, routes)


def champion(sprite, effects, buffs, projectiles):
    stat_keys = 'hp attack magic_power defence magic_resistance move_speed hp_regen stack crit_chance'.split()
    data = dict(id=ID, category='Range', tags=['AD', 'Range', 'CC'], sprite=sprite, anim_prefix='',
                stat=dict(zip(stat_keys, [900, 94, 0, 19, 19, 1090, 6, 0, 0])),
                growth=dict(zip(stat_keys, [92, 5, 0, 3, 2, 4, 0, 0, 0])),
                passive=dict(passive_ref=f'mlbb_heroes:{ID}_passive'),
                view_effects=effects, view_buffs=buffs, view_projectiles=projectiles,
                skill_icons=[f'asset/mlbb_heroes/icons/{ID}_{slot}' for slot in ('skill', 'skill2', 'ult')])
    for slot, duration, cooldown, distance, casting, target, moving in (
        ('attack', 20, 56, 74000, 'Targeting', 'Enemy', False),
        ('skill', 12, 660, 74000, 'None', 'EnemyWithoutTower', False),
        ('skill2', 20, 540, 86000, 'Position', 'EnemyWithoutTower', False),
        ('ult', 10, 1800, 74000, 'None', 'EnemyWithoutTower', True),
    ):
        data[slot] = dict(action_name=slot, description=f'#asset/base/text/champion?description.{ID}.{slot}',
                          duration=duration, cooltime=cooldown, range=distance, start_timing=6 if slot == 'attack' else 0,
                          cancelable=slot == 'attack', casting_type=casting, casting_target=target,
                          can_use_with_move=moving, attack_type='BaseAttack' if slot == 'attack' else 'Skill',
                          effect=dict(type='Native', effect_ref=f'mlbb_heroes:{ID}_{slot}'))
    write(ROOT / 'champion' / f'{ID}.data_champion', data)


def main():
    audit = {'sheets': {}, 'media': {}, 'supplied_art': 'Owner-provided Miya animation and VFX sheets'}
    sprite, clips = body_atlas(audit)
    effects, buffs, projectiles = effect_atlases(audit)
    media(clips, audit)
    champion(sprite, effects, buffs, projectiles)
    write(SOURCE / 'frame_map.json', audit)


if __name__ == '__main__':
    main()
