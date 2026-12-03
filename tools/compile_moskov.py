"""Compile Moskov's source cels, in-game cards and release cues."""
from __future__ import annotations

import hashlib
import json
import subprocess

from PIL import Image

from compile_minotaur import ROOT, pack, place, split, write

SOURCE = ROOT / "source/moskov"
ID = "mlbb_moskov"
BODY = {
    "idle": ("moskov-idle", [8] * 9),
    "run": ("moskov-walk", [3] * 13),
    "hit": ("moskov-hit", [1, 2, 2, 2, 2]),
    "dead": ("moskov-death", [3, 4, 5, 5, 6, 6, 5, 5, 30]),
    "attack": ("moskov-basic", [1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 2, 3, 5]),
    "skill": ("moskov-skill1", [2] * 7 + [3, 7]),
    "skill2": ("moskov-skill2", [2, 2, 2, 2, 2, 3, 3, 3, 5]),
    "ult": ("moskov-ult", [2, 2, 2, 3, 3, 3, 3, 3, 2, 2, 3, 4, 8]),
}
ICONS = {
    "passive": "Spear_of_Quiescence.png",
    "skill": "Abyss_Walker.png",
    "skill2": "Spear_of_Misery.png",
    "ult": "Spear_of_Destruction.png",
}
VOICES = {
    "basic": ("Audio311-basic03.ogg", .44),
    "skill": ("Audio311-skill01.ogg", .56),
    "skill2": ("Audio311-skill02.ogg", .60),
    "ult": ("Audio311-ult01.ogg", .62),
}


def cels(name, cell, audit):
    path = SOURCE / "received" / (name + ".png")
    image = Image.open(path).convert("RGBA")
    w, h = cell
    assert image.width % w == image.height % h == 0, name
    frames = [image.crop((x, y, x + w, y + h))
              for y in range(0, image.height, h) for x in range(0, image.width, w)]
    occupied = [i for i, frame in enumerate(frames) if frame.getbbox()]
    audit[name] = dict(sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                       sheet=image.size, cell=cell, occupied_cels=[i + 1 for i in occupied])
    return frames


def body(audit):
    clips = {
        action: (split(name, (72, 72), len(ticks), audit, source=SOURCE), ticks)
        for action, (name, ticks) in BODY.items()
    }
    idle = clips["idle"][0][0]
    clips = {action: ([place(frame, (96, 80), (13, 7)) for frame in images], ticks)
             for action, (images, ticks) in clips.items()}
    return pack("sprite", "moskov", clips, (47, 65)), idle


def effects(audit):
    views, projectiles = [], []
    spear = cels("skill2-projectile", (72, 72), audit)
    ult = cels("ult-vfx", (72, 72), audit)
    basic = spear[0].crop((13, 33, 70, 44)).resize((37, 9), Image.Resampling.NEAREST)
    for name, frames, ticks, pivot, repeat in (
        ("spear", [basic], [2], (30, 4), True),
        ("misery_spear", spear, [1] * 9, (61, 38), False),
        ("destruction_spear", ult, [1, 1, 1, 2, 2, 2, 2, 2, 2], (61, 36), False),
    ):
        key = f"{ID}_{name}"
        asset = pack("effects", key, {"play": (frames, ticks)}, pivot)
        projectiles.append(dict(type="Animated", name=key, anim=asset, tag="play", z=2,
                                repeat=repeat))
    impact = cels("skill2-collision", (24, 24), audit)[:8]
    for name, frames, ticks in (
        ("collision", [f.resize((48, 48), Image.Resampling.NEAREST) for f in impact],
         [2, 2, 2, 3, 3, 3, 3, 3]),
        ("arrival", [f.resize((48, 48), Image.Resampling.NEAREST) for f in impact[1:6]],
         [2, 2, 2, 3, 3]),
    ):
        key = f"{ID}_{name}"
        asset = pack("effects", key, {"play": (frames, ticks)}, (24, 24))
        views.append(dict(type="Animation", name=key, anim=asset, tag="play", z=3,
                          is_follow=False))

    trail = cels("skill1-trail", (72, 72), audit)[:6]
    tracks = {str(i): ([f.rotate(-i * 15) for f in trail], [1, 1, 2, 2, 2, 2])
              for i in range(24)}
    key = f"{ID}_departure"
    asset = pack("effects", key, tracks, (36, 36))
    views.extend(dict(type="Animation", name=f"{key}_{i}", anim=asset, tag=str(i), z=2,
                      is_follow=False) for i in range(24))
    return views, projectiles, basic


def media(portrait, basic, audit):
    icons = ROOT / "icons"
    for slot, name in ICONS.items():
        with Image.open(SOURCE / "media" / name) as image:
            image.convert("RGBA").save(icons / f"{ID}_{slot}.png")
    portrait.crop((13, 11, 51, 49)).save(icons / f"{ID}_portrait.png")
    attack_icon = place(basic, (48, 30), (5, 10))
    attack_icon.save(icons / f"{ID}_attack.png")
    audit["icon_sources"] = {slot: f"https://mobile-legends.fandom.com/wiki/File:{name}"
                             for slot, name in ICONS.items()}

    info = ROOT / "mod.override_info"
    routes = json.loads(info.read_text())
    root = ROOT / "sound" / "sfx"
    for slot, (name, volume) in VOICES.items():
        event = f"{ID}_voice_{slot}"
        clip = f"mlbb_heroes_clip_{event}"
        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", str(SOURCE / "media" / name),
                        "-ac", "1", "-ar", "22050", "-c:a", "pcm_s16le", str(root / (clip + ".wav"))],
                       check=True)
        write(root / (event + ".sound_info"),
              {"plays": [{"delay": 0, "clip": clip, "volume": volume}]})
        for key in (event, clip):
            routes[f"asset/base/sound/sfx/{key}"] = {
                "type": "override", "remapping": f"asset/mlbb_heroes/sound/sfx/{key}"}
    write(info, routes)
    audit["voice_sources"] = {slot: f"https://mobile-legends.fandom.com/wiki/File:{name}"
                              for slot, (name, _) in VOICES.items()}


def champion(sprite, views, projectiles):
    data = dict(id=ID, category="Range", tags=["AD", "Range", "CC"], sprite=sprite,
                anim_prefix="",
                stat=dict(hp=820, attack=92, magic_power=0, defence=19, magic_resistance=18,
                          move_speed=1080, hp_regen=6, stack=0, crit_chance=0),
                growth=dict(hp=90, attack=6, magic_power=0, defence=3, magic_resistance=2,
                            move_speed=4, hp_regen=0, stack=0, crit_chance=0),
                skill_icons=[f"asset/mlbb_heroes/icons/{ID}_{s}" for s in ("skill", "skill2", "ult")],
                passive={"passive_ref": f"mlbb_heroes:{ID}_passive"},
                view_effects=views, view_projectiles=projectiles)
    for slot, windup, duration, cooldown, reach, casting, eligibility in (
        ("attack", 20, 30, 56, 60_000, "Targeting", "Enemy"),
        ("skill", 14, 24, 480, 33_000, "Direction", "EnemyChampion"),
        ("skill2", 13, 24, 660, 57_000, "Targeting", "EnemyChampion"),
        ("ult", 25, 40, 2880, 200_000, "Direction", "EnemyWithoutTower"),
    ):
        data[slot] = dict(action_name=slot,
                          description=f"#asset/base/text/champion?description.{ID}.{slot}",
                          start_timing=windup, duration=duration, cooltime=cooldown, range=reach,
                          cancelable=False, can_use_with_move=False, casting_type=casting,
                          casting_target=eligibility,
                          attack_type="BaseAttack" if slot == "attack" else "Skill",
                          effect={"type": "Native", "effect_ref": f"mlbb_heroes:{ID}_{slot}"})
    write(ROOT / "champion" / f"{ID}.data_champion", data)


def main():
    audit = dict(facing="right", source_foot_pivot=(34, 58), body_pivot=(47, 65),
                 body_ticks={action: ticks for action, (_, ticks) in BODY.items()},
                 owner_filenames={
                     "moskov-hit.png": "pixellab-Animate-a-quick-hit-reaction-u-1796110375719.png",
                     "moskov-death.png": "pixellab-Animate-a-one-shot-defeat-usin-1796110403121.png",
                 },
                 release_ticks=dict(attack=20, skill=14, skill2=13, ult=25),
                 basic_spear=dict(source="skill2-projectile.png", cel=1, crop=[13, 33, 70, 44],
                                  release_hand=(59, 34), tip_pivot=(30, 4)),
                 recovery=dict(attack=30, skill=24, skill2=24, ult=40),
                 unshipped=dict(shadow="pixellab-Use-the-master-silhouette-with-1796100673819.png",
                                recast="moskov-ultrecast.png", recast_cels=9))
    sprite, portrait = body(audit)
    views, projectiles, basic = effects(audit)
    champion(sprite, views, projectiles)
    media(portrait, basic, audit)
    write(SOURCE / "frame_map.json", audit)


if __name__ == "__main__":
    main()
