"""Pack Argus's supplied originals for the Windows candidate."""
from __future__ import annotations

import hashlib
import json
import math
import shutil
import subprocess
import wave

from PIL import Image, ImageOps

from compile_minotaur import ROOT, pack, place, write

ID = 'mlbb_argus'
SOURCE = ROOT / 'source' / 'argus'
CELL = (96, 84)
PIVOT = (48, 65)
CLIPS = {
    'idle': ('argus-idle', (46, 45), 9, [8] * 9),
    'run': ('argus-walk', (72, 72), 9, [4] * 9),
    'hit': ('argus-hit', (72, 72), 9, [2] * 9),
    'dead': ('argus-death', (72, 72), 9, [5] * 8 + [30]),
    'attack': ('argus-basic attack a', (72, 72), 9, [2] * 8 + [4]),
    'demonic_slash': ('argus- empowered attack', (72, 72), 9, [2] * 8 + [4]),
    'ult': ('argus-ult opening wings', (72, 72), 13, [1] * 13),
    'ult_close': ('argus-closing wings', (72, 72), 9, [2] * 9),
    'ult_idle': ('argus-idle wings', (72, 72), 13, [4] * 13),
    'ult_hit': ('argus- hit with wings', (72, 72), 5, [2] * 5),
    'grip_master': ('argus-skill1', (72, 72), 9, [2] * 9),
    'skill2': ('argus-skill2', (72, 72), 9, [2, 2, 2, 3, 4, 2, 2, 3, 3]),
}
ICONS = {'passive': 'Warmonger', 'skill': 'Demonic_Grip',
         'skill2': 'Meteoric_Sword', 'ult': 'Eternal_Evil'}
STAT_KEYS = 'hp attack magic_power defence magic_resistance move_speed hp_regen stack crit_chance'.split()
STATS = [860, 105, 0, 26, 22, 1090, 6, 0, 30]
GROWTH = [96, 6, 0, 4, 3, 4, 0, 0, 0]


def body_atlas(audit):
    clips = {}
    directional_walk = {}
    for tag, (name, (w, h), count, ticks) in CLIPS.items():
        path = SOURCE / 'received' / (name + '.png')
        with Image.open(path) as src:
            sheet = src.convert('RGBA')
        assert sheet.width % w == sheet.height % h == 0, path
        cells = [sheet.crop((x, y, x + w, y + h))
                 for y in range(0, sheet.height, h) for x in range(0, sheet.width, w)]
        assert [i for i, cell in enumerate(cells) if cell.getbbox()] == list(range(count)), path
        # Idle is cropped by (9, 14) from the animation grid reference pose.
        offset = (20, 21) if tag == 'idle' else (11, 7)
        frames = [place(cell, CELL, offset) for cell in cells[:count]]
        audit['animations'][tag] = {
            'source': path.name,
            'sha256': hashlib.sha256(path.read_bytes()).hexdigest(),
            'sheet': sheet.size, 'source_cell': [w, h], 'occupied': count,
            'offset': offset, 'bounds': [cell.getbbox() for cell in cells[:count]],
            'ticks': ticks,
        }
        if tag == 'run':
            # The source strides left. Keep a transparent stock run track and
            # let the movement visual select the east or west track explicitly.
            assert 2 * PIVOT[0] == CELL[0]
            directional_walk['run_left'] = (frames, ticks)
            directional_walk['run_right'] = ([ImageOps.mirror(frame) for frame in frames], ticks)
            frames = [Image.new('RGBA', CELL)] * count
            audit['animations'][tag]['tracks'] = {
                'run': 'transparent', 'run_left': 'source', 'run_right': 'mirrored_x',
            }
        clips[tag] = (frames, ticks)
    frames, _ = clips.pop('grip_master')
    # First-cast claw gesture and recast's baked-in slash use distinct poses.
    clips['skill'] = (frames[:7], [2, 2, 3, 2, 2, 2, 3])
    clips['grip_dash'] = ([frames[6], frames[8]], [3, 5])
    clips['grip_slash'] = ([frames[7], frames[8], clips['idle'][0][0]], [3, 5, 4])
    audit['grip'] = {
        'release_tick': 7,
        'first_cast_source_frames': list(range(1, 8)),
        'dash_source_frames': [7, 9],
        'slash_source_frames': [8, 9],
        'slash_contact': 'first frame after movement ends',
    }
    assert sum(clips['skill2'][1][:4]) == 9
    assert sum(clips['attack'][1][:7]) == 14
    assert sum(clips['demonic_slash'][1][:3]) == 6
    assert sum(clips['ult'][1]) == 13
    clips.update(directional_walk)
    return pack('sprite', 'argus', clips, PIVOT), clips


def effects(audit):
    views, buffs = [], []

    def cells(name, count):
        path = SOURCE / 'received' / (name + '.png')
        with Image.open(path) as artwork:
            sheet = artwork.convert('RGBA')
        frames = [sheet.crop((x, y, x + 72, y + 72))
                  for y in range(0, sheet.height, 72) for x in range(0, sheet.width, 72)]
        assert [i for i, frame in enumerate(frames) if frame.getbbox()] == list(range(count)), name
        audit['effects'][name] = {'sha256': hashlib.sha256(path.read_bytes()).hexdigest(),
                                  'frames': count, 'bounds': [frame.getbbox() for frame in frames[:count]]}
        return frames[:count]

    for prefix, source, count, offset in (
        ('claw', 'skill1-vfx', 9, 0), ('meteor_trail', 'skill2-vfx trail', 7, -35),
    ):
        frames = cells(source, count)
        clips = {}
        for i in range(8):
            # The claw already includes its chain. Align the projectile around its
            # own flight point before mirroring and rotating.
            directions = [frame.rotate(offset - i * 45, Image.Resampling.NEAREST,
                                       center=(36, 36)) for frame in frames]
            clips[str(i)] = ((directions[5:6] if prefix == 'claw' else directions),
                            [1] if prefix == 'claw' else [2, 2, 2, 2, 2, 2, 2])
        name = 'argus_' + prefix
        asset = pack('effects', name, clips, (36, 36))
        views.extend({'type': 'Animation', 'name': f'{ID}_{prefix}_{i}', 'anim': asset,
                      'tag': str(i), 'is_follow': False, 'z': 1} for i in range(8))

    mark = pack('effects', 'argus_meteor_mark',
                {'play': (cells('skill2-vfx mark', 9), [3] * 9)}, (36, 61))
    views.append({'type': 'Animation', 'name': f'{ID}_meteor_mark', 'anim': mark,
                  'tag': 'play', 'is_follow': True, 'z': 2})

    wings = pack('effects', 'argus_wings',
                 {'play': (cells('wings-idle', 9), [5] * 9)}, (37, 68))
    buffs.append({'type': 'Animated', 'name': f'{ID}_active_wings', 'anim': wings,
                  'tag': 'play', 'z': -1})
    return views, buffs


def media(clips, audit):
    icons = ROOT / 'icons'
    for slot, name in ICONS.items():
        shutil.copyfile(SOURCE / 'media' / (name + '.png'), icons / f'{ID}_{slot}.png')
    shutil.copyfile(SOURCE / 'media' / 'Demonic_Grip_2.png', icons / f'{ID}_grip_recast.png')
    clips['idle'][0][0].crop((37, 20, 71, 54)).save(icons / f'{ID}_portrait.png')
    clips['attack'][0][7].crop((20, 16, 82, 65)).save(icons / f'{ID}_attack.png')
    routes_path = ROOT / 'mod.override_info'
    routes = json.loads(routes_path.read_text())
    for slot, filename, volume in (
        ('basic', 'Argus.new.death03.ogg', .52),
        ('skill', 'Argus.new.move07.ogg', .62),
        ('skill2', 'Argus.new.move10.ogg', .62),
        ('ult', 'Argus.new.ult.ogg', .65),
    ):
        src = SOURCE / 'media' / filename
        sound = ROOT / 'sound' / 'sfx'
        event = f'{ID}_voice_{slot}'
        clip = 'mlbb_heroes_clip_' + event
        dst = sound / (clip + '.wav')
        subprocess.run(['ffmpeg', '-nostdin', '-v', 'error', '-y', '-i', str(src),
                        '-ac', '1', '-ar', '22050', '-c:a', 'pcm_s16le', str(dst)], check=True)
        write(sound / (event + '.sound_info'),
              {'plays': [{'delay': 0, 'clip': clip, 'volume': volume}]})
        for name in (event, clip):
            routes[f'asset/base/sound/sfx/{name}'] = {
                'remapping': f'asset/mlbb_heroes/sound/sfx/{name}', 'type': 'override',
            }
        with wave.open(str(dst)) as voice:
            ticks = math.ceil(60 * voice.getnframes() / voice.getframerate()) + 2
        audit['audio'][slot] = {
            'source': f'https://mobile-legends.fandom.com/wiki/File:{filename}',
            'sha256': hashlib.sha256(src.read_bytes()).hexdigest(),
            'lock_ticks': ticks,
        }
    write(routes_path, routes)


def champion(sprite, views, buffs):
    buffs.extend(
        {'type': 'Animated', 'name': f'{ID}_walk_{direction}', 'anim': sprite,
         'tag': f'run_{direction}', 'z': 1}
        for direction in ('left', 'right')
    )
    data = dict(id=ID, category='Melee', tags=['AD', 'Melee'], sprite=sprite, anim_prefix='',
                stat=dict(zip(STAT_KEYS, STATS)), growth=dict(zip(STAT_KEYS, GROWTH)),
                passive={'passive_ref': 'mlbb_heroes:argus_passive'},
                view_effects=views, view_buffs=buffs,
                skill_icons=[f'asset/mlbb_heroes/icons/{ID}_{slot}'
                             for slot in ('skill', 'skill2', 'ult')])
    for slot, duration, cooldown, distance, casting, target, moving, native in (
        ('attack', 20, 62, 26000, 'Targeting', 'Enemy', False, 'attack'),
        ('skill', 16, 540, 68000, 'Direction', 'EnemyWithoutTower', False, 'grip'),
        ('skill2', 23, 600, 58000, 'Direction', 'EnemyWithoutTower', False, 'sword'),
        ('ult', 13, 2700, 38000, 'None', 'EnemyWithoutTower', True, 'ult'),
    ):
        data[slot] = dict(action_name=slot, description=f'#asset/base/text/champion?description.{ID}.{slot}',
                          duration=duration, cooltime=cooldown, range=distance,
                          start_timing=13 if slot == 'attack' else 0,
                          cancelable=False, casting_type=casting, casting_target=target,
                          can_use_with_move=moving, attack_type='BaseAttack' if slot == 'attack' else 'Skill',
                          effect=dict(type='Native', effect_ref=f'mlbb_heroes:argus_{native}'))
    write(ROOT / 'champion' / f'{ID}.data_champion', data)


def main():
    audit = {'canvas': CELL, 'pivot': PIVOT, 'animations': {}, 'audio': {}, 'effects': {},
             'contact_frame': {'attack': 8, 'demonic_slash': 4, 'skill2': 5}}
    sprite, clips = body_atlas(audit)
    media(clips, audit)
    champion(sprite, *effects(audit))
    write(SOURCE / 'frame_map.json', audit)


if __name__ == '__main__':
    main()
