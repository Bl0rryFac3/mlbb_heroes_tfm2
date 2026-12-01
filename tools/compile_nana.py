"""Pack verified Nana artwork and media from the editable source."""
from __future__ import annotations

import json
import math
import subprocess
import wave

from PIL import Image, ImageOps

from compile_minotaur import ROOT, pack, place, split as minotaur_split, write

SOURCE = ROOT / "source/nana"
ID = "mlbb_nana"
BODY_SIZE = (96, 80)
BODY_PIVOT = (48, 65)

CLIPS = {
    "idle": ("nana-idle", 9, [8] * 9),
    "run": ("nana-walk", 13, [3] * 13),
    "hit": ("nana-hit", 5, [2] * 5),
    "dead": ("nana-death", 9, [5] * 8 + [24]),
    "attack": ("nana-basic", 13, [2] * 13),
    "skill": ("nana-skill1", 9, [2, 2, 2, 3, 3, 4, 3, 3, 4]),
    "skill2": ("nana-skill2", 9, [3] * 9),
    "ult": ("nana-ult", 9, [3] * 9),
}

ICONS = {
    "passive": "Molina's_Gift.webp",
    "skill": "Magic_Boomerang.webp",
    "skill2": "Molina_Smooch.webp",
    "ult": "Molina_Blitz.webp",
}

VOICES = {
    "skill": ("Audio051-skill.ogg", 0.55),
    "ult": ("Audio051-ult.ogg", 0.62),
}

SOUND_ALIASES = {
    "basic": ("mlbb_gusion_sfx_attack", 0.45),
    "smooch": ("mlbb_gusion_sfx_s2_throw", 0.44),
    "gift": ("mlbb_atlas_reunion", 0.44),
}


def split(name, cell, count, audit):
    # Keep the same alpha and grid validation as the other owner art imports.
    return minotaur_split(name, cell, count, audit, source=SOURCE)


def clips(audit):
    poses = {}
    for tag, (name, count, ticks) in CLIPS.items():
        frames = split(name, (72, 72), count, audit)
        if tag == "attack":
            # The released basic is already a separate connected component in these poses.
            for i, left in enumerate((56, 64, 67, 69, 69, 70, 71), start=4):
                frames[i].paste((0, 0, 0, 0), (left, 19, 72, 45))
        if tag == "skill2":
            # The last two source poses contain a detached brown blade.
            for i in (7, 8):
                frames[i].paste((0, 0, 0, 0), (51, 0, 72, 38))
        poses[tag] = ([place(frame, BODY_SIZE, (13, 0)) for frame in frames], ticks)

    return poses


RELEASE_TICKS = {"attack": 8, "skill": 12, "skill2": 18, "ult": 12}
MOLINA_PIVOT = (36, 46)


def replacement_body(poses, audit):
    # The static preview reads the first idle frame. Match animation advances
    # past it into a transparent carrier, as with Popol and Kupa.
    blank = Image.new("RGBA", BODY_SIZE)
    carrier_tracks = {tag: ([blank], [1]) for tag in (*poses, "main")}
    carrier_tracks["idle"] = ([poses["idle"][0][0], blank], [1, 1])
    carrier_tracks["dead"] = poses["dead"]
    carrier = pack("sprite", "nana_carrier", carrier_tracks, BODY_PIVOT)
    header = ROOT / "sprite/nana_carrier#anim.fanim"
    animation = json.loads(header.read_text())
    preview, match = animation["anims"]["idle"]["frames"]
    preview["duration"] = 0.000001
    match["duration"] = 86400.0
    write(header, animation)

    tracks = {}
    for motion, (frames, ticks) in poses.items():
        if motion == "dead":
            continue
        tracks[motion] = (frames, ticks)
        if motion in RELEASE_TICKS:
            skip = RELEASE_TICKS[motion]
            for i, length in enumerate(ticks):
                if skip < length:
                    tracks[motion + "_release"] = (frames[i:], [length - skip, *ticks[i + 1:]])
                    break
                skip -= length
    for tag, (frames, ticks) in tuple(tracks.items()):
        tracks[tag + "_left"] = ([ImageOps.mirror(frame) for frame in frames], ticks)
    body = pack("effects", "nana_body", tracks, BODY_PIVOT)
    bindings = [dict(type="Animated", name=f"mlbb_nana_body_{tag}", anim=body, tag=tag, z=1)
                for tag in tracks]

    idle = split("molina-idle", (72, 72), 9, audit)
    run = split("molina-chase", (72, 72), 9, audit)
    molina = pack("effects", "nana_molina_body", {
        "idle": (idle, [5] * 9), "right": (run, [3] * 9),
        "left": ([ImageOps.mirror(frame) for frame in run], [3] * 9),
    }, MOLINA_PIVOT)
    bindings.extend(dict(type="Animated", name=f"mlbb_nana_gift_{tag}", anim=molina, tag=tag, z=1)
                    for tag in ("idle", "left", "right"))
    return carrier, bindings


def effects(audit):
    effects = []

    def pack_effect(name, frames, ticks, pivot, tag="play", z=2):
        asset = pack("effects", name, {tag: (frames, ticks)}, pivot)
        effects.append(dict(type="Animation", name=name, anim=asset, tag=tag, z=z, is_follow=False))

    def pack_steps(name, frames, pivot, ticks, z=2):
        tracks = {f"f{i}": ([frame], [ticks]) for i, frame in enumerate(frames)}
        asset = pack("effects", name, tracks, pivot)
        effects.extend(dict(type="Animation", name=f"{name}_{i}", anim=asset, tag=tag, z=z, is_follow=False)
                       for i, tag in enumerate(tracks))

    basic = split("Basic attack · small boomerang", (16, 16), 5, audit)
    basic_animation = pack("effects", "nana_basic_projectile", {"play": (basic, [2] * 5)}, (8, 8))
    projectiles = [dict(type="Animated", name="nana_basic_projectile", anim=basic_animation, tag="play", z=2, repeat=True)]

    boomerang = split("S1 · Magic Boomerang", (32, 32), 9, audit)
    pack_steps("nana_boom", boomerang, (16, 16), 2)

    for name, tag, pivot, ticks, z in (
        ("nana_s2_warning", "nana_smooch_warning", (36, 36), [1] * 6 + [2, 2, 2], 0),
        ("nana_s2_landing", "nana_landing", (36, 36), [2] * 8 + [10], 0),
        ("nana_ult_warning", "nana_blitz_warning", (36, 36), [1] * 6 + [2, 2, 2], 0),
        ("nana_ult_paw", "nana_blitz_paw", (36, 43), [2] * 8 + [9], 2),
    ):
        pack_effect(tag, split(name, (72, 72), 9, audit), ticks, pivot, z=z)

    seed = split("molina-idle", (72, 72), 9, audit)
    chase = split("molina-chase", (72, 72), 9, audit)
    pack_steps("nana_seed_idle", seed, (36, 46), 3)
    pack_steps("nana_seed_right", chase, (36, 46), 3)
    pack_steps("nana_seed_left", [ImageOps.mirror(frame) for frame in chase], (36, 46), 3)
    pack_steps("nana_morph", split("nana_s2_enemy_morph", (72, 72), 9, audit), (36, 48), 3, z=4)
    pack_steps("nana_toss", split("molina-toss", (72, 72), 9, audit), (36, 46), 3)

    flash = split("nana_s2_landing", (72, 72), 9, audit)
    pack_effect("nana_transform", flash[:4] + flash[7:], [3, 3, 3, 3, 4, 4], (36, 42), z=3)
    sparks = [frame.crop((24, 24, 48, 48)) for frame in flash[:3]]
    pack_effect("nana_contact", sparks, [3, 3, 4], (12, 27), z=3)
    marker = [place(frame.resize((10, 10), Image.Resampling.NEAREST), (72, 72), (23, 11))
              for frame in sparks[:2]]
    ready = pack("effects", "nana_ready", {"play": (marker, [20, 20])}, (36, 65))
    buffs = [dict(type="Animated", name="mlbb_nana_gift_ready", anim=ready, tag="play", z=3)]
    # Retain the original view asset for saved champion data that still references it.
    poses = {"idle": (seed, [5] * 9), "left": ([ImageOps.mirror(frame) for frame in chase], [3] * 9),
             "right": (chase, [3] * 9)}
    pack("effects", "nana_gift_form", poses, (36, 78))
    return effects, projectiles, buffs


def media(poses):
    icons = ROOT / "icons"
    for slot, name in ICONS.items():
        with Image.open(SOURCE / "media" / name) as original:
            picture = original.convert("RGBA")
            assert picture.size == (100, 100), (name, picture.size)
            picture.save(icons / f"{ID}_{slot}.png", format="PNG")
    portrait = poses["idle"][0][0].crop((34, 19, 63, 48))
    portrait.save(icons / f"{ID}_portrait.png")
    basic = ROOT / "effects" / "nana_basic_projectile#sheet.png"
    with Image.open(basic) as sheet:
        clip = sheet.crop((0, 0, 16, 16)).resize((48, 48), Image.Resampling.NEAREST)
    clip.save(icons / f"{ID}_attack.png")

    audio_root = ROOT / "sound" / "sfx"
    overrides_path = ROOT / "mod.override_info"
    routes = json.loads(overrides_path.read_text())
    audit = {}
    for slot, (name, volume) in VOICES.items():
        event = f"{ID}_voice_{slot}"
        clip = f"mlbb_heroes_clip_{event}"
        wav_path = audio_root / (clip + ".wav")
        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", "-i", str(SOURCE / "media" / name),
                        "-ac", "1", "-ar", "22050", "-c:a", "pcm_s16le", str(wav_path)], check=True)
        write(audio_root / (event + ".sound_info"), {"plays": [{"delay": 0, "clip": clip, "volume": volume}]})
        for asset in (event, clip):
            routes[f"asset/base/sound/sfx/{asset}"] = {
                "remapping": f"asset/mlbb_heroes/sound/sfx/{asset}", "type": "override"
            }
        with wave.open(str(wav_path)) as voice:
            ticks = math.ceil(60 * voice.getnframes() / voice.getframerate()) + 2
        audit[slot] = {"source": f"https://mobile-legends.fandom.com/wiki/File:{name}", "lock_ticks": ticks}
    for slot, (source, volume) in SOUND_ALIASES.items():
        event = f"{ID}_sfx_{slot}"
        info = json.loads((audio_root / (source + ".sound_info")).read_text())
        for play in info["plays"]:
            play["volume"] = volume
        write(audio_root / (event + ".sound_info"), info)
        routes[f"asset/base/sound/sfx/{event}"] = {
            "remapping": f"asset/mlbb_heroes/sound/sfx/{event}", "type": "override"
        }
        audit[slot] = {"source": source, "kind": "existing combat SFX"}
    write(overrides_path, routes)
    return audit


def champion(sprite, fx, projectiles, buffs):
    stats = dict(attack=76, magic_power=60, hp=800, defence=20, magic_resistance=24,
                 move_speed=1040, hp_regen=6, stack=0, crit_chance=0)
    growth = dict(attack=3, magic_power=8, hp=95, defence=3, magic_resistance=3,
                  move_speed=4, hp_regen=0, stack=0, crit_chance=0)
    data = dict(id=ID, category="Magician", sprite=sprite, anim_prefix="",
                tags=["AP", "Magic", "Range", "CC"], stat=stats, growth=growth,
                skill_icons=[f"asset/mlbb_heroes/icons/{ID}_{s}" for s in ("skill", "skill2", "ult")],
                view_effects=fx, view_projectiles=projectiles, view_buffs=buffs,
                passive={"passive_ref": f"mlbb_heroes:{ID}_passive", "params": {}}, stack_skill_index=0)
    for slot, release, duration, cooldown, distance in (
        ("attack", 8, 26, 90, 64_000), ("skill", 12, 26, 480, 78_000),
        ("skill2", 18, 27, 720, 72_000), ("ult", 12, 27, 2160, 83_000),
    ):
        attack = slot == "attack"
        data[slot] = dict(action_name=slot, description=f"#asset/base/text/champion?description.{ID}.{slot}",
                          duration=duration, cooltime=cooldown, range=distance, start_timing=release,
                          cancelable=False, casting_type="Targeting" if attack else "Position",
                          casting_target="Enemy" if attack else "EnemyWithoutTower", can_use_with_move=False,
                          attack_type="BaseAttack" if attack else "Skill",
                          effect=dict(type="Native", effect_ref=f"mlbb_heroes:{ID}_{slot}"))
    write(ROOT / "champion" / f"{ID}.data_champion", data)


def main():
    audit = {}
    body = clips(audit)
    pack("sprite", "nana", body, BODY_PIVOT)
    sprite, bodies = replacement_body(body, audit)
    visuals, projectiles, buffs = effects(audit)
    champion(sprite, visuals, projectiles, [*buffs, *bodies])
    write(SOURCE / "frame_map.json", dict(
        sources=audit, body_facing="right", body_anchor=BODY_PIVOT,
        body_tracks={name: ticks for name, (_, ticks) in body.items()},
        cast_ticks={"basic": 8, "skill1": 12, "skill2_toss": 18, "skill2_land": 30, "ult": [24, 48, 72]},
        notes={
            "basic": "Frames 5–11 have detached source pixels. Removed from runtime body after release.",
            "skill1": "Frame 6 contains the connected swing. The independent boomerang begins at release.",
            "skill2": "Frames 8–9 contain a detached blade. Removed from runtime body.",
            "molina_gift": "The match carrier is transparent. A single body uses Nana art normally and ground-aligned Molina art throughout the passive. Entry and exit retain the original effect.",
            "molina_pivot": MOLINA_PIVOT,
        }, icons=ICONS, audio=media(body),
    ))


if __name__ == "__main__":
    main()
