"""Compile the owner's Hayabusa sheets and the default ultimate take."""
import hashlib
import json
from pathlib import Path
import subprocess

from PIL import Image, ImageOps

from compile_minotaur import ROOT, pack, place, split, write

SOURCE = ROOT / 'source/hayabusa'
ID = 'mlbb_hayabusa'
FOOT = (36, 58)
VOICE = 'Hayabusa.revamp.ult01.ogg'
VOICE_URL = 'https://static.wikia.nocookie.net/mobile-legends/images/7/76/' + VOICE
ICONS = {
    'passive': ('passive', 'f/f4/Ninjutsu_Trace_of_Shadow.png'),
    'skill': ('skill-1', '5/59/Ninjutsu_Phantom_Shuriken.png'),
    'skill2': ('skill-2', 'c/c7/Ninjutsu_Quad_Shadow.png'),
    'ult': ('skill-3', '5/5e/Ougi_Shadow_Kill.png'),
}


def body(audit):
    tracks = {}
    pivot = (48, 66)
    for name, sheet, times in [
        ('idle', 'idle', [7] * 9),
        ('run', 'walk', [3] * 9),
        ('attack', 'basic attack', [1] * 9 + [2, 3, 3, 5]),
        ('hit', 'hit', [1, 2, 2, 2, 2, 2, 2, 2, 3]),
        ('dead', 'death', [2, 2, 3, 3, 3, 4, 4, 5, 40]),
        ('skill', 'skill1', [1, 1, 2, 2, 2, 2, 2, 2, 4]),
        ('skill2', 'skill2', [1, 1, 1, 2, 2, 1, 2, 2, 4]),
        ('shadow_arrival', 'skill2recastarrival', [1, 1, 1, 1, 1, 1, 2, 2, 2]),
        ('ult', 'ultvanish', [1] * 9),
        ('ult_reappear', 'ultreappear', [1, 1, 1, 1, 1, 1, 2, 2, 2]),
    ]:
        frames = sheet_cels(sheet, len(times), audit)
        tracks[name] = ([place(frame, (96, 80), (pivot[0]-FOOT[0], pivot[1]-FOOT[1])) for frame in frames],
                        times)
    pack('sprite', 'hayabusa', tracks, pivot)
    audit['body_pivot'] = pivot
    audit['body_tracks_ticks'] = {tag: times for tag, (_, times) in tracks.items()}


def sheet_cels(name, count, audit):
    return split('hayabusa-' + name, (72, 72), count, audit, source=SOURCE)


def effects(audit):
    result = []

    def track(name, images, ticks, pivot, mirrored=False, z=2):
        art = {name: (images, ticks)}
        if mirrored:
            art = {'right': (images, ticks), 'left': ([ImageOps.mirror(im) for im in images], ticks)}
        asset = pack('effects', 'hayabusa_' + name, art, pivot)
        for tag in art:
            key = name + '_' + tag if mirrored else name
            result.append(dict(type='Animation', name=f'{ID}_{key}', anim=asset,
                               tag=tag, z=z, is_follow=False))

    blade_frames = sheet_cels('skill1vfx', 5, audit)
    for i, frame in enumerate(blade_frames):
        # Keep the authored spin centered while the logical projectile moves.
        image = frame.resize((40, 40), Image.Resampling.NEAREST)
        track(f'shuriken_{i}', [image], [1], (20, 32))

    phantoms = sheet_cels('skill2vfx', 5, audit)
    track('phantom', [phantoms[3]], [4], FOOT, mirrored=True)
    track('rear', [phantoms[1]], [4], FOOT)
    track('attached', [phantoms[4]], [4], (23, 53))
    swap = sheet_cels('ultvanish', 9, audit)[-3:]
    # Only the dissipating fragments play on departure. The arrival body is
    # already carried by the native champion animation.
    track('swap', swap, [2, 2, 2], FOOT)
    slashes = sheet_cels('ultvfx', 7, audit)
    track('cut', slashes, [1, 1, 1, 1, 1, 1, 1], (36, 56), mirrored=True)

    embers = sheet_cels('passivemarkvfx', 5, audit)
    ember = embers[2].crop((33, 29, 39, 42))
    dim = Image.blend(ember, Image.new('RGBA', ember.size, (20, 16, 31, 255)), .80)
    dim.putalpha(ember.getchannel('A'))
    for n in range(1, 5):
        strip = Image.new('RGBA', (54, 74))
        for i in range(4):
            # Scale the mark to four compact, readable pips at gameplay zoom.
            pip = (ember if i < n else dim).resize((5, 9), Image.Resampling.NEAREST)
            strip.paste(pip, (13 + i * 8, 11), pip)
        track(f'marks_{n}', [strip], [4], (27, 68), z=8)
    return result


def champion(views):
    data = dict(id=ID, category='Assassin', tags=['AD', 'Melee'], sprite='asset/mlbb_heroes/sprite/hayabusa',
                anim_prefix='', passive={'passive_ref': f'mlbb_heroes:{ID}_passive'},
                view_effects=views, skill_icons=[f'asset/mlbb_heroes/icons/{ID}_{name}'
                                               for name in ('skill', 'skill2', 'ult')],
                stat=dict(hp=815, attack=90, magic_power=0, defence=23, magic_resistance=21,
                          move_speed=1135, hp_regen=6, stack=0, crit_chance=0),
                growth=dict(hp=95, attack=6, magic_power=0, defence=4, magic_resistance=3,
                            move_speed=5, hp_regen=0, stack=0, crit_chance=0))
    for name, effect, tick, active, cd, length in (
        ('attack', 'attack', 9, 22, 58, 24000),
        ('skill', 'skill', 6, 14, 270, 70000),
        ('skill2', 'skill2', 1, 13, 960, 100000),
        ('ult', 'ult', 1, 12, 1920, 43000),
    ):
        basic = name == 'attack'
        data[name] = dict(action_name=name, duration=active, start_timing=tick, cooltime=cd, range=length,
                          casting_type='Targeting' if basic else 'Position',
                          casting_target='Enemy' if basic else 'EnemyWithoutTower',
                          cancelable=False, can_use_with_move=False, attack_type='BaseAttack' if basic else 'Skill',
                          effect={'type': 'Native', 'effect_ref': f'mlbb_heroes:{ID}_{effect}'},
                          description=f'#asset/base/text/champion?description.{ID}.{name}')
    write(ROOT / 'champion' / f'{ID}.data_champion', data)


def media():
    audit = {}
    for slot, (file, wiki) in ICONS.items():
        icon = SOURCE/'media'/(file+'.png')
        image = Image.open(icon)
        image.convert('RGBA').save(ROOT/'icons'/f'{ID}_{slot}.png')
        audit[slot] = 'https://static.wikia.nocookie.net/mobile-legends/images/' + wiki
    write(SOURCE/'media'/'selection.json', audit)
    img = Image.open(SOURCE/'received'/'hayabusa-idle.png').convert('RGBA')
    img.crop((18, 10, 53, 45)).save(ROOT/'icons'/f'{ID}_portrait.png')
    img.crop((23, 24, 54, 55)).save(ROOT/'icons'/f'{ID}_attack.png')

    event = f'{ID}_voice_ult'
    clip = f'mlbb_heroes_clip_{event}'
    original = SOURCE/'voices'/VOICE
    wav = ROOT/'sound/sfx'/(clip + '.wav')
    subprocess.run(['ffmpeg', '-nostdin', '-v', 'error', '-y', '-i', str(original),
                    '-ac', '1', '-ar', '22050', '-c:a', 'pcm_s16le', str(wav)], check=True)
    write(ROOT/'sound/sfx'/(event + '.sound_info'),
          {'plays': [{'delay': 0, 'clip': clip, 'volume': .64}]})
    path = ROOT/'mod.override_info'
    routes = json.loads(path.read_text())
    for key in (event, clip):
        routes[f'asset/base/sound/sfx/{key}'] = {
            'type': 'override', 'remapping': f'asset/mlbb_heroes/sound/sfx/{key}'}
    write(path, routes)
    write(SOURCE/'voices'/'selection.json', {
        'basic': {'fallback': 'mlbb_gusion_sfx_attack', 'trigger': 'basic hit'},
        'skill': {'fallback': 'mlbb_gusion_sfx_s2_throw', 'trigger': 'Phantom Shuriken release'},
        'skill2': {'fallback': 'mlbb_gusion_sfx_ult_recast', 'trigger': 'Quad Shadow opening dash'},
        'ult': {'source_file': VOICE, 'source_url': VOICE_URL, 'voice_event': event,
                'sha256': hashlib.sha256(original.read_bytes()).hexdigest(),
                'trigger': 'first committed Shadow Kill slash'},
    })


def main():
    audit = {'source_facing': 'right', 'source_body_foot': FOOT}
    body(audit)
    champion(effects(audit))
    media()
    write(SOURCE/'frame_map.json', audit)


if __name__ == '__main__':
    main()
