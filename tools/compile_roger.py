"""Pack the owner sheets and Roger's fixed-pivot combat view bindings."""
from pathlib import Path
import json
from PIL import Image, ImageOps

from compile_minotaur import ROOT, pack, place, split, write

ID = 'mlbb_roger'
SOURCE = ROOT / 'source/roger'
BODY_SIZE = (96, 80)
FOOT = (34, 58)
PIVOT = (48, 65)
RELEASE = {'h_basic': 7, 'w_basic': 7, 'h_skill': 6, 'w_skill': 6,
           'h_skill2': 5, 'w_skill2': 5, 'entry': 5, 'exit': 5}
ACTIONS = {
    'h_idle': ('roger-idle', [6] * 9),
    'h_run': ('roger-walk', [3] * 9),
    'h_basic': ('roger-basic', [7, 2, 2, 2, 2, 2, 2, 2, 2]),
    'h_skill': ('roger-skill1', [2, 2, 2, 3, 3, 2, 3, 3, 4]),
    'h_skill2': ('skill2', [2, 2, 2, 2, 2, 2, 2, 2, 4]),
    'w_idle': ('wolf-idle', [6] * 9),
    'w_run': ('wolf-walk', [3] * 9),
    'w_skill': ('wolf-skill1', [1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 5]),
    'w_skill2': ('wolf-skill2', [2, 2, 2, 2, 2, 2, 2, 2, 4]),
    'entry': ('human to wolf', [2, 2, 2, 2, 2, 2, 3, 3, 6]),
    'exit': ('wolf to human', [2, 2, 2, 2, 2, 2, 3, 3, 6]),
}
HIT_ACTIONS = {
    # The omitted human cels contain a muzzle flash and ejected particles.
    'h_hit': ('human-hit', [0, 3, 4, 5, 6, 7, 8], [2, 2, 2, 3, 3, 2, 2]),
    'w_hit': ('wolf-hit', list(range(9)), [1, 2, 2, 2, 2, 2, 2, 2, 1]),
}
DEFEAT_SHEETS = {'h': 'human-death', 'w': 'wolf-death'}
DEFEAT_TICKS = [3, 3, 3, 3, 3, 3, 5, 5, 12, 4, 4]


def fade(frame, opacity):
    result = frame.copy()
    result.putalpha(frame.getchannel('A').point(lambda value: value * opacity // 255))
    return result


def after_release(frames, ticks, at):
    for index, duration in enumerate(ticks):
        if at < duration:
            return frames[index:], [duration - at, *ticks[index + 1:]]
        at -= duration
    raise ValueError('release outside of its animation')


def make_body(audit):
    def pose(name, count):
        offset = (PIVOT[0] - FOOT[0], PIVOT[1] - FOOT[1])
        return [place(frame, BODY_SIZE, offset)
                for frame in split(name, (72, 72), count, audit, source=SOURCE)]

    tracks = {tag: (pose(name, len(ticks)), ticks) for tag, (name, ticks) in ACTIONS.items()}
    wolf = tracks['w_skill'][0]
    tracks['w_basic'] = ([wolf[i] for i in (0, 4, 6, 11, 12, 0)], [2, 2, 3, 3, 3, 9])
    for tag, (name, indices, ticks) in HIT_ACTIONS.items():
        frames = pose(name, 9)
        tracks[tag] = ([frames[index] for index in indices], ticks)
    deaths = {}
    for form, name in DEFEAT_SHEETS.items():
        frames = pose(name, 9)
        down = frames[-1]
        deaths[form] = ([*frames, fade(down, 160), fade(down, 64)], DEFEAT_TICKS)
    blank = Image.new('RGBA', BODY_SIZE)
    carrier_tracks = {tag: ([blank], [1]) for tag in ('run', 'hit', 'dead', 'attack', 'skill', 'skill2', 'ult', 'main')}
    carrier_tracks['idle'] = ([tracks['h_idle'][0][0], blank], [1, 1])
    carrier = pack('sprite', 'roger_carrier', carrier_tracks, PIVOT)
    header = ROOT / 'sprite/roger_carrier#anim.fanim'
    data = json.loads(header.read_text())
    data['anims']['idle']['frames'][0]['duration'] = .000001
    data['anims']['idle']['frames'][1]['duration'] = 86400.0
    write(header, data)
    for tag, tick in RELEASE.items():
        tracks[tag + '_release'] = after_release(*tracks[tag], tick)
    for tag, (frames, ticks) in tuple(tracks.items()):
        tracks[tag + '_left'] = ([ImageOps.mirror(frame) for frame in frames], ticks)
    art = pack('effects', 'roger_body', tracks, PIVOT)
    bindings = [dict(type='Animated', name=f'{ID}_body_{tag}', anim=art, tag=tag, z=1)
                for tag in tracks]
    return carrier, bindings, deaths, tracks['h_idle'][0][0]


def make_effects(audit, deaths):
    fx, missiles, view_buffs = [], [], []

    def source(name, count=9, dimensions=(72, 72)):
        return split(name, dimensions, count, audit, source=SOURCE)

    def bind(name, tracks, pivot, follow=False):
        asset = pack('effects', 'roger_' + name, tracks, pivot)
        fx.extend(dict(type='Animation', name=f'{ID}_{name}' + ('' if tag == 'play' else '_' + tag),
                       anim=asset, tag=tag, z=2, is_follow=follow) for tag in tracks)

    for name, file, pivot in (
        ('basic', 'human-basic attack projectile', (41, 56)),
        ('net', 'skill 1 vfx net', (38, 59)),
        ('bullet', 'skill 1 vfx bullet', (44, 57)),
    ):
        frames = source(file)
        asset = pack('effects', 'roger_projectile_' + name, {'play': (frames, [2] * 9)}, pivot)
        missiles.append(dict(type='Animated', name=f'{ID}_projectile_{name}', anim=asset,
                             tag='play', z=2, repeat=False))
    claw = source('wolf-vfxbasicimpact', 5, (32, 32))
    bind('claw', {'play': (claw[:3], [2, 2, 3])}, (16, 35))
    slash = source('wolf- skill1 vfx claw')
    bind('pounce', {'right': (slash, [1] * 9), 'left': ([ImageOps.mirror(f) for f in slash], [1] * 9)}, (41, 59))
    howl = source('wolf-skill2thirstorsomething')
    bind('howl', {'play': (howl, [2] * 9)}, (36, 61), follow=True)
    mark = source('wolf-skill 2 howl emblem on top of his head')
    emblem = pack('effects', 'roger_hunt', {'play': (mark, [3] * 9)}, (36, 98))
    view_buffs.append(dict(type='Animated', name=f'{ID}_hunt', anim=emblem, tag='play', z=3))
    for form, (frames, ticks) in deaths.items():
        bind('defeat_' + form, {'right': (frames, ticks),
                                 'left': ([ImageOps.mirror(f) for f in frames], ticks)}, PIVOT)
    return fx, missiles, view_buffs


def champion(sprite, effects, missiles, buffs):
    stat = dict(hp=850, attack=92, magic_power=0, defence=27, magic_resistance=22,
                move_speed=1080, hp_regen=7, stack=0, crit_chance=0)
    growth = dict(hp=105, attack=6, magic_power=0, defence=4, magic_resistance=3,
                  move_speed=4, hp_regen=0, stack=0, crit_chance=0)
    data = dict(id=ID, category='Melee', tags=['AD', 'Melee', 'Range'], sprite=sprite,
                anim_prefix='', view_effects=effects, view_projectiles=missiles, view_buffs=buffs,
                passive=dict(passive_ref=f'mlbb_heroes:{ID}_passive'), stat=stat, growth=growth,
                skill_icons=[f'asset/mlbb_heroes/icons/{ID}_{s}' for s in ('skill', 'skill2', 'ult')])
    for name, release, duration, cd, reach, aim, targets in (
        ('attack', 7, 23, 62, 24000, 'Targeting', 'Enemy'),
        ('skill', 6, 25, 480, 67000, 'Direction', 'EnemyWithoutTower'),
        ('skill2', 5, 20, 600, 0, 'None', 'EnemyWithoutTower'),
        ('ult', 5, 24, 480, 38000, 'Direction', 'EnemyWithoutTower'),
    ):
        data[name] = dict(action_name=name, duration=duration, start_timing=release,
                          cooltime=cd, range=reach, casting_type=aim, casting_target=targets,
                          cancelable=False, can_use_with_move=False,
                          attack_type='BaseAttack' if name == 'attack' else 'Skill',
                          effect=dict(type='Native', effect_ref=f'mlbb_heroes:{ID}_{name}'),
                          description=f'#asset/base/text/champion?description.{ID}.{name}')
    write(ROOT / 'champion' / f'{ID}.data_champion', data)


def main():
    audit = {}
    carrier, bodies, deaths, human = make_body(audit)
    effects, missiles, buffs = make_effects(audit, deaths)
    champion(carrier, effects, missiles, [*bodies, *buffs])
    for path in sorted((SOURCE / 'media').glob('*.png')):
        Image.open(path).convert('RGBA').save(ROOT / 'icons' / f'{ID}_{path.stem}.png')
    human.crop((32, 18, 62, 49)).save(ROOT / 'icons' / f'{ID}_portrait.png')
    human.crop((40, 29, 74, 58)).save(ROOT / 'icons' / f'{ID}_attack.png')
    write(SOURCE / 'frame_map.json', {
        'foot': FOOT, 'packed_pivot': PIVOT, 'source_facing': 'right', 'sheets': audit, 'body': ACTIONS,
        'hit': {tag: dict(sheet=name, source_frames=[i + 1 for i in indices], ticks=ticks)
                for tag, (name, indices, ticks) in HIT_ACTIONS.items()},
        'defeat': {tag: dict(sheet=name, source_frames=list(range(1, 10)), ticks=DEFEAT_TICKS,
                            tail='Two fades of the last cel') for tag, name in DEFEAT_SHEETS.items()},
        'timing': dict(RELEASE, open_fire_bullet=12, transform_commit=11, pounce_contact=[10, 13, 16]),
        'baked': 'Keep the flashes on attack cels and render flight after release. Skip human hit cels 2 and 3 with a muzzle flash and ejected particles.',
        'fallback': 'Grounded pounce poses supply the wolf basic.',
    })


if __name__ == '__main__':
    main()
