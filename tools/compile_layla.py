"""Compile Layla's owner sheets and shortlist media for the mod."""
from __future__ import annotations

import json
import subprocess

from PIL import Image, ImageDraw

from compile_minotaur import ROOT, pack, place, split, write

SOURCE = ROOT / "source/layla"
ID = "mlbb_layla"
BEAM_STRIP = (4, 50, 129, 82)
BEAM_WIDTHS = (18, 25, 30, 27, 20, 9, 3)
BEAM_TICKS = (2, 2, 3, 3, 3, 3, 3)
CLIPS = {
    "idle": ("layla-idle", [8] * 9),
    "run": ("layla-walk", [3] * 13),
    "hit": ("layla-hit", [2] * 5),
    "dead": ("layla-death", [5] * 8 + [24]),
    "attack": ("layla-basic", [2, 2, 2, 2, 3, 3, 3, 3, 4]),
    "skill": ("layla-skill1", [5, 5, 3, 2, 2, 2, 3, 3, 3]),
    "skill2": ("layla-skill2", [6, 7, 3, 2, 2, 2, 3, 3, 3]),
    "ult": ("layla-ult", [4, 4, 4, 3, 3, 3, 4, 5, 14]),
}
VOICES = {
    "basic": ("Audio181-basic01.ogg", 0.40),
    "skill": ("Audio181-skill01.ogg", 0.55),
    "skill2": ("Audio181-skill02.ogg", 0.55),
    "ult": ("Audio181-ult02.ogg", 0.62),
}
ICONS = {
    "passive": "layla-1840.webp",
    "skill": "Malefic_Bomb.png",
    "skill2": "Void_Projectile.png",
    "ult": "Destruction_Rush.png",
}


def frames(name, cell, count, audit):
    return split(name, cell, count, audit, source=SOURCE)


def pack_body(audit):
    clips = {}
    for tag, (name, ticks) in CLIPS.items():
        source = frames(name, (72, 72), len(ticks), audit)
        # Keep the connected launch flashes in the body animation.
        clips[tag] = ([place(frame, (96, 80), (17, 7)) for frame in source], ticks)
    return pack("sprite", "layla", clips, (48, 65)), clips["idle"][0][0]



def wide_beam(frame, width):
    """Build a cyan envelope around the original beam core and keep its retracting tip."""
    left, top, right, bottom = frame.getbbox()
    texture = frame.crop((0, top, frame.width, bottom))
    _, _, strip_right, strip_bottom = BEAM_STRIP
    strip_width = strip_right - BEAM_STRIP[0]
    strip_height = strip_bottom - BEAM_STRIP[1]
    left = round(left * strip_width / frame.width)
    right = round(right * strip_width / frame.width) - 1
    strip = Image.new("RGBA", (strip_width, strip_height))
    pen = ImageDraw.Draw(strip)
    center = strip_height / 2 - 0.5
    taper = min(7, (right - left) / 3)
    for part, color in (
        (1.0, (27, 121, 228, 105)),
        (0.78, (53, 193, 254, 184)),
        (0.55, (124, 235, 255, 226)),
    ):
        edge = (width - 1) * part / 2
        tip = edge * .52
        pen.polygon(
            ((left, round(center - tip)), (left + taper, round(center - edge)),
             (right - taper, round(center - edge)), (right, round(center - tip)),
             (right, round(center + tip)), (right - taper, round(center + edge)),
             (left + taper, round(center + edge)), (left, round(center + tip))),
            fill=color,
        )
    core_height = max(1, round(width * .31))
    core = texture.resize((strip_width, core_height), Image.Resampling.NEAREST)
    strip.alpha_composite(core, (0, (strip_height - core_height) // 2))
    return place(strip, (132, 132), BEAM_STRIP[:2])

def pack_effects(audit):
    views, projectiles = [], []
    for slot, name, cell, count, pivot in (
        ("bolt", "Basic bolt-vfx", (24, 16), 5, (12, 8)),
        ("slug", "S1 slug  impact-vfx", (32, 20), 5, (16, 10)),
        ("orb", "S2 orb-vfx", (24, 24), 5, (12, 12)),
    ):
        key = f"{ID}_{slot}"
        asset = pack("effects", key, {"play": (frames(name, cell, count, audit), [2] * count)}, pivot)
        projectiles.append(dict(type="Animated", name=key, anim=asset, tag="play", z=2, repeat=True))
    for slot, name, cell, ticks, pivot in (
        ("spark", "basic contact-vfx", (20, 20), [2, 3, 4], (10, 10)),
        ("impact", "layla_s1_impact-vfx", (32, 32), [2, 3, 3, 4], (16, 16)),
        ("burst", "S2 follow-up burst-vfx", (32, 32), [2, 3, 4, 5], (16, 16)),
    ):
        key = f"{ID}_{slot}"
        source = frames(name, cell, len(ticks), audit)
        if slot == "burst":
            source = [frame.resize((48, 48), Image.Resampling.NEAREST) for frame in source]
            pivot = (24, 24)
        asset = pack("effects", key, {"play": (source, ticks)}, pivot)
        views.append(dict(type="Animation", name=key, anim=asset, tag="play", z=3, is_follow=False))

    mark = frames("s2 mark-vfx", (24, 24), 9, audit)
    asset = pack("effects", f"{ID}_mark",
                 {str(i): ([frame], [3]) for i, frame in enumerate(mark)}, (12, 12))
    views.extend(dict(type="Animation", name=f"{ID}_mark_{i}", anim=asset, tag=str(i),
                      z=3, is_follow=False) for i in range(len(mark)))

    aim = frames("Ult aim lane-vfx", (64, 24), 9, audit)
    aim = [place(frame.resize((125, 24), Image.Resampling.NEAREST), (132, 132), (4, 54))
           for frame in aim]
    # The body's baked flash covers release. Widen the seven traveling cel phases.
    original_beam = frames("ult beam-vfx", (64, 24), 9, audit)
    beam = [wide_beam(frame, width)
            for frame, width in zip(original_beam[2:], BEAM_WIDTHS, strict=True)]
    audit["beam_vfx"] = {
        "source": "ult beam-vfx.png", "source_frames": list(range(2, 9)),
        "duration_ticks": list(BEAM_TICKS), "width_pixels": list(BEAM_WIDTHS),
        "horizontal_strip": list(BEAM_STRIP),
    }
    for slot, strips, ticks in (
        ("aim", aim, [3, 3, 3, 3, 3, 3, 3, 2, 2]),
        ("beam", beam, BEAM_TICKS),
    ):
        tracks = {str(i): ([frame.rotate(-i * 15) for frame in strips], ticks) for i in range(24)}
        key = f"{ID}_{slot}"
        asset = pack("effects", key, tracks, (66, 66))
        views.extend(dict(type="Animation", name=f"{key}_{i}", anim=asset, tag=str(i),
                          z=1 if slot == "aim" else 3, is_follow=False) for i in range(24))
    return views, projectiles


def media(portrait, audit):
    icons = ROOT / "icons"
    for slot, filename in ICONS.items():
        src = SOURCE / "media" / filename
        with Image.open(src) as image:
            image.convert("RGBA").resize((100, 100), Image.Resampling.LANCZOS).save(
                icons / f"{ID}_{slot}.png")
    portrait.crop((27, 18, 61, 52)).save(icons / f"{ID}_portrait.png")
    with Image.open(SOURCE / "received/Basic bolt-vfx.png") as image:
        image.crop((0, 0, 24, 16)).resize((72, 48), Image.Resampling.NEAREST).save(
            icons / f"{ID}_attack.png")

    overrides_path = ROOT / "mod.override_info"
    routes = json.loads(overrides_path.read_text())
    root = ROOT / "sound/sfx"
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
                "remapping": f"asset/mlbb_heroes/sound/sfx/{key}", "type": "override"}
    write(overrides_path, routes)
    audit["icon_sources"] = {
        slot: ("https://metammo.com/images/mlbb/skills/layla-1840.webp" if slot == "passive"
               else f"https://mobile-legends.fandom.com/wiki/File:{filename}")
        for slot, filename in ICONS.items()
    }
    audit["voice_sources"] = {slot: f"https://mobile-legends.fandom.com/wiki/File:{name}"
                              for slot, (name, _) in VOICES.items()}


def champion(sprite, visuals, projectiles):
    data = dict(
        id=ID, category="Range", tags=["AD", "Range", "CC"], sprite=sprite, anim_prefix="",
        stat=dict(hp=780, attack=94, magic_power=0, defence=19, magic_resistance=18,
                  move_speed=1080, hp_regen=6, stack=0, crit_chance=0),
        growth=dict(hp=90, attack=6, magic_power=0, defence=3, magic_resistance=2,
                    move_speed=4, hp_regen=0, stack=0, crit_chance=0),
        skill_icons=[f"asset/mlbb_heroes/icons/{ID}_{slot}" for slot in ("skill", "skill2", "ult")],
        passive={"passive_ref": f"mlbb_heroes:{ID}_passive"}, view_effects=visuals,
        view_projectiles=projectiles,
    )
    for slot, release, duration, cooldown, reach, casting, eligible in (
        ("attack", 8, 24, 63, 68_000, "Targeting", "Enemy"),
        ("skill", 10, 28, 420, 96_000, "Direction", "EnemyWithoutTower"),
        ("skill2", 13, 31, 540, 68_000, "Targeting", "EnemyWithoutTower"),
        ("ult", 0, 44, 2760, 125_000, "Direction", "EnemyChampion"),
    ):
        data[slot] = dict(action_name=slot, description=f"#asset/base/text/champion?description.{ID}.{slot}",
                          start_timing=release, duration=duration, cooltime=cooldown, range=reach,
                          cancelable=False, can_use_with_move=False, casting_type=casting,
                          casting_target=eligible, attack_type="BaseAttack" if slot == "attack" else "Skill",
                          effect={"type": "Native", "effect_ref": f"mlbb_heroes:{ID}_{slot}"})
    write(ROOT / "champion" / f"{ID}.data_champion", data)


def main():
    audit = {"body_facing": "right", "body_pivot": (48, 65), "source_muzzle": (62, 38),
             "body_ticks": {name: ticks for name, (_, ticks) in CLIPS.items()},
             "release_ticks": {"attack": 8, "skill": 10, "skill2": 13, "ult": 25}}
    sprite, portrait = pack_body(audit)
    champion(sprite, *pack_effects(audit))
    media(portrait, audit)
    write(SOURCE / "frame_map.json", audit)


if __name__ == "__main__":
    main()
