"""Build Paquito's native tracks and card from the owner-supplied sheets."""

import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageOps
from compile_minotaur import ROOT, pack, place, split, write

SOURCE = ROOT / "source" / "paquito"
ID = "mlbb_paquito"
PIVOT = (48, 67)
BODY = [
    ("idle", "paquito-idle", (32, 45), [7] * 9),
    ("run", "paquito-walk", (72, 72), [3] * 13),
    ("attack", "paquito-basicattack", (72, 72), [2] * 13),
    ("hit", "paquito--hit", (72, 72), [2] * 9),
    ("dead", "paquito-death", (72, 72), [3] * 8 + [40]),
    ("skill", "paquito-skill1", (72, 72), [2] * 9),
    ("skill_enhanced", "paquito-skill1enchanced", (72, 72), [2] * 9),
    ("skill2", "paquito-skill2", (72, 72), [2] * 8 + [3]),
    ("ult", "paquito-ult", (72, 72), [2, 4, 1, 2, 1, 2, 2] + [2] * 6),
    ("ult_enhanced", "paquito-ultenhanced", (72, 72), [2, 4, 1, 2, 1, 2, 2] + [2] * 6),
]


def body(audit):
    tracks = {}
    for tag, name, cell, times in BODY:
        images = split(name, cell, len(times), audit, source=SOURCE)
        pivot = (16, 44) if cell[0] == 32 else (38, 60)
        frames = [place(image, (96, 82), (PIVOT[0] - pivot[0], PIVOT[1] - pivot[1])) for image in images]
        tracks[tag] = (frames, times)
    split("paquito-skill2normal", (32, 45), 1, audit, source=SOURCE)
    pack("sprite", "paquito", tracks, PIVOT)
    return tracks


def effects(audit):
    views = []
    buffs = []
    for name, source, count, pivot, mirrored, follow in (
        ("ready", "01_champ_stance_ready", 7, (36, 93), False, True),
        ("punch", "02_heavy_left_punch_contact", 9, (37, 57), True, False),
        ("shield", "03_heavy_left_punch_shield", 9, (36, 62), False, True),
        ("jab", "04_jab_travel", 8, (38, 63), True, True),
        ("jab_enhanced", "04_jab_travel", 8, (38, 63), True, True),
        ("elbow", "05_knockout_elbow", 9, (36, 58), True, False),
        ("haymaker", "06_knockout_haymaker", 9, (42, 56), True, False),
        ("uppercut", "07_knockout_uppercut", 8, (37, 53), True, False),
    ):
        images = split(source, (72, 72), count, audit, source=SOURCE)
        chosen = images
        times = [2] * count
        if name == "shield":
            times[4] = 9
        if name == "jab_enhanced":
            chosen = [ImageOps.colorize(im.convert("L"), "#ad511b", "#ffffd6").convert("RGBA") for im in images]
            for im, original in zip(chosen, images, strict=True):
                im.putalpha(original.getchannel("A"))
        if name == "uppercut":
            # The authored body already shows the slash. Use the fading tip only.
            chosen = chosen[6:]
            times = times[6:]
        layers = {"play": (chosen, times)}
        if mirrored:
            layers = {"right": (chosen, times), "left": ([ImageOps.mirror(im) for im in chosen], times)}
        # A larger canvas preserves the overhead positioning of the ready spark.
        if pivot[1] > 71:
            layers = {key: ([place(im, (72, 98), (0, 0)) for im in arr], ticks)
                      for key, (arr, ticks) in layers.items()}
        ref = pack("effects", f"paquito_{name}", layers, pivot)
        for tag in layers:
            key = f"{name}_{tag}" if mirrored else name
            views.append(dict(type="Animation", name=f"{ID}_{key}", anim=ref,
                              tag=tag, z=8 if name == "ready" else 2, is_follow=follow))

    for stacks in (1, 2, 3):
        art = Image.new("RGBA", (36, 75))
        draw = ImageDraw.Draw(art)
        for i in range(3):
            x = 7 + i * 8
            draw.rounded_rectangle((x, 8, x + 6, 13), radius=1,
                                   fill=("#ffe088" if stacks == 3 else "#f5a83c") if i < stacks else "#362635",
                                   outline="#391e29")
            if i < stacks:
                draw.line((x + 2, 9, x + 4, 9), fill="#fff4c1")
        ref = pack("effects", f"paquito_stack_{stacks}", {"play": ([art], [6])}, (18, 69))
        buffs.append(dict(type="Animated", name=f"{ID}_stack_{stacks}", anim=ref, tag="play", z=8))
    return views, buffs


def champion(audit):
    tracks = body(audit)
    views, buffs = effects(audit)
    for key in ("passive", "skill", "skill2", "ult"):
        with Image.open(SOURCE / "media" / f"{key}.png") as icon:
            icon.convert("RGBA").save(ROOT / "icons" / f"{ID}_{key}.png")
    tracks["idle"][0][0].crop((29, 20, 68, 62)).save(ROOT / "icons" / f"{ID}_portrait.png")
    tracks["attack"][0][4].crop((29, 20, 73, 64)).save(ROOT / "icons" / f"{ID}_attack.png")

    data = dict(
        id=ID, category="Melee", tags=["AD", "Melee", "CC"],
        sprite="asset/mlbb_heroes/sprite/paquito", anim_prefix="",
        passive={"passive_ref": "mlbb_heroes:paquito_stance"},
        view_effects=views, view_buffs=buffs,
        skill_icons=[f"asset/mlbb_heroes/icons/{ID}_{key}" for key in ("skill", "skill2", "ult")],
        stat=dict(hp=835, attack=100, magic_power=0, defence=31, magic_resistance=24,
                  move_speed=1080, hp_regen=8, stack=0, crit_chance=0),
        growth=dict(hp=102, attack=5, magic_power=0, defence=3, magic_resistance=2,
                    move_speed=0, hp_regen=0, stack=0, crit_chance=0),
    )
    for name, native, tick, length, cd, reach in (
        ("attack", "basic", 8, 26, 54, 22_000),
        ("skill", "skill", 1, 18, 450, 36_000),
        ("skill2", "skill2", 1, 19, 420, 55_000),
        ("ult", "ult", 1, 26, 1080, 44_000),
    ):
        basic = name == "attack"
        data[name] = dict(action_name=name, duration=length, start_timing=tick,
                          cooltime=cd, range=reach, cancelable=basic, can_use_with_move=False,
                          casting_type="Targeting" if basic else "Position",
                          casting_target="Enemy" if basic else "EnemyWithoutTower",
                          attack_type="BaseAttack" if basic else "Skill",
                          effect=dict(type="Native", effect_ref=f"mlbb_heroes:paquito_{native}"),
                          description=f"#asset/base/text/champion?description.{ID}.{name}")
    write(ROOT / "champion" / f"{ID}.data_champion", data)


if __name__ == "__main__":
    frame_map = {"source_facing": "right", "body_pivot": PIVOT}
    frame_map["timing_ticks"] = {
        "basic_contact": 8, "s1_contact": 8, "s2_travel": [4, 12],
        "r_elbow": 6, "r_finish": 14, "r_recoil": [16, 22],
    }
    champion(frame_map)
    write(SOURCE / "frame_map.json", frame_map)
