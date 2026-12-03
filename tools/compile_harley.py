"""Build Harley's body, spell sprites, icons and native action definitions."""
from __future__ import annotations

import hashlib
import json

from PIL import Image

from compile_minotaur import ROOT, pack, place, write

ID = "mlbb_harley"
SOURCE = ROOT / "source/harley"
PIVOT = (48, 67)
BODY_CELL = (96, 80)
ICONS = {"passive": 4240, "skill": 4210, "skill2": 4220, "ult": 4230}
BODY = {
    "idle": ("harley-idle.png", [8] * 9),
    "run": ("harley-walk.png", [4] * 9),
    "hit": ("Harley-hit.png", [2] * 5),
    "dead": ("harley-death.png", [4, 4, 5, 5, 5, 6, 6, 5, 24]),
    "skill": ("harley-skill1.png", [2, 2, 2, 2, 11, 11, 5, 3, 4]),
    "skill2": ("harley -skill2.png", [2, 2, 2, 4, 4, 2, 2, 3, 3]),
    "ult": ("harley-ult.png", [2, 2, 2, 2, 2, 2, 4, 4, 7]),
}


def sheet(name, cell, audit):
    path = SOURCE / "received" / name
    image = Image.open(path).convert("RGBA")
    w, h = cell
    assert image.width % w == image.height % h == 0, name
    frames = [image.crop((x, y, x + w, y + h))
              for y in range(0, image.height, h) for x in range(0, image.width, w)]
    audit[name] = dict(sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                       sheet=image.size, cell=cell,
                       occupied=[index + 1 for index, frame in enumerate(frames) if frame.getbbox()])
    return frames


def body(audit):
    clips = {action: (sheet(name, (72, 72), audit)[:len(ticks)], ticks)
             for action, (name, ticks) in BODY.items()}
    launch = clips["skill"][0]
    portrait = clips["idle"][0][0]
    clips["attack"] = ([portrait, launch[1], launch[2], launch[3], launch[1], portrait],
                       [3, 3, 2, 4, 4, 4])
    for frame, left in zip(launch[4:7], (41, 46, 51)):
        frame.paste((0, 0, 0, 0), (left, 26, 72, 48))
    escape = clips["skill2"][0]
    # The native teleport supplies departure and arrival effects; retain the body after it moves.
    escape[5:7] = [escape[7], escape[8]]
    r = clips["ult"][0]
    for frame in r[7:]:
        frame.paste((0, 0, 0, 0), (57, 16, 72, 50))
    recast = sheet("harley-skill2recast.png", (72, 72), audit)
    clips["skill2_return"] = ([recast[3], recast[2], recast[1], recast[0]], [3, 4, 3, 6])
    audit["body_timing_ticks"] = {action: ticks for action, (_, ticks) in clips.items()}
    return pack("sprite", "harley", {
        action: ([place(frame, BODY_CELL, (13, 6)) for frame in frames], ticks)
        for action, (frames, ticks) in clips.items()
    }, PIVOT), portrait


def effects(audit):
    views, projectiles = [], []

    def view(name, clips, pivot, layer=3):
        key = f"{ID}_{name}"
        asset = pack("effects", key, clips, pivot)
        for tag in clips:
            views.append(dict(type="Animation", name=key if tag == "play" else f"{key}_{tag}",
                              anim=asset, tag=tag, z=layer, is_follow=False))

    def shot(name, frames, ticks, pivot):
        key = f"{ID}_{name}"
        asset = pack("effects", key, {"play": (frames, ticks)}, pivot)
        projectiles.append(dict(type="Animated", name=key, anim=asset, tag="play",
                                z=2, repeat=True))

    def scaled(frames, factor=2):
        return [frame.resize((frame.width * factor, frame.height * factor),
                             Image.Resampling.NEAREST) for frame in frames]

    bolt = sheet("harley-basic attack.png", (24, 24), audit)[:5]
    # The final two cels are fading trails with no visible tip. Loop the first three.
    shot("bolt", scaled(bolt[:3]), [1, 1, 1], (34, 22))
    contact = scaled(sheet("contact-vfx.png", (24, 24), audit)[:4])
    view("contact", {"play": (contact, [2, 2, 3, 3])}, (24, 24))
    smoke = scaled(sheet("smoke-vfx.png", (24, 24), audit)[:5])
    view("smoke", {"play": (smoke, [2, 2, 3, 3, 4])}, (24, 26))
    hat = sheet("skill2-vfx.png", (40, 24), audit)[:5]
    view("hat", {str(i): ([frame], [3]) for i, frame in enumerate(hat)}, (20, 20), 2)
    card = sheet("skill1card-vfx.png", (72, 72), audit)[0]
    centered = Image.new("RGBA", (40, 40))
    centered.paste(card.crop((26, 34, 43, 41)), (11, 17))
    # Owner flight art points slightly up-right. Flatten it before mapping screen-space angles.
    forward = centered.rotate(-10, resample=Image.Resampling.NEAREST)
    view("card", {str(i): ([forward.rotate(-i * 10, resample=Image.Resampling.NEAREST)], [1])
                  for i in range(36)}, (20, 20), 3)
    ring = sheet("ult flight-vfx.png", (64, 32), audit)
    shot("ring_flight", ring[:3], [2, 2, 2], (32, 20))
    view("ring_attached", {str(i): ([frame], [3]) for i, frame in enumerate(ring[3:])},
         (32, 17), 2)
    detonation = sheet("ult detonation-vfx.png", (64, 32), audit)[:8]
    view("detonation", {"play": (detonation, [2, 2, 2, 3, 3, 3, 3, 4])}, (32, 17))
    return views, projectiles, bolt[2]


def champion(sprite, views, projectiles):
    data = dict(id=ID, category="Magician", tags=["AP", "Range"], sprite=sprite, anim_prefix="",
                stat=dict(hp=760, attack=72, magic_power=62, defence=20, magic_resistance=20,
                          move_speed=1100, hp_regen=6, stack=0, crit_chance=0),
                growth=dict(hp=95, attack=4, magic_power=8, defence=3, magic_resistance=3,
                            move_speed=4, hp_regen=0, stack=0, crit_chance=0),
                skill_icons=[f"asset/mlbb_heroes/icons/{ID}_{slot}"
                             for slot in ("skill", "skill2", "ult")],
                passive=dict(passive_ref=f"mlbb_heroes:{ID}_passive"),
                view_effects=views, view_projectiles=projectiles)
    for slot, windup, duration, cooldown, reach, casting, eligible in (
        ("attack", 8, 20, 76, 52_000, "Targeting", "Enemy"),
        ("skill", 8, 42, 480, 64_000, "Direction", "EnemyWithoutTower"),
        ("skill2", 6, 24, 660, 36_000, "Position", "EnemyChampion"),
        ("ult", 12, 27, 2520, 72_000, "Targeting", "EnemyChampion"),
    ):
        data[slot] = dict(action_name=slot,
                          description=f"#asset/base/text/champion?description.{ID}.{slot}",
                          start_timing=windup, duration=duration, cooltime=cooldown,
                          range=reach, cancelable=False, can_use_with_move=False,
                          casting_type=casting, casting_target=eligible,
                          attack_type="BaseAttack" if slot == "attack" else "Skill",
                          effect={"type": "Native", "effect_ref": f"mlbb_heroes:{ID}_{slot}"})
    write(ROOT / "champion" / f"{ID}.data_champion", data)


def sound_routes(audit):
    file = ROOT / "mod.override_info"
    routes = json.loads(file.read_text())
    tuning = {
        "card_wave": ("mlbb_gusion_sfx_s1_throw", 0.24),
        "card_contact": ("mlbb_gusion_sfx_attack", 0.16),
        "ring_pulse": ("mlbb_gusion_sfx_s1_recast", 0.10),
    }
    for cue, (existing, volume) in tuning.items():
        event = f"{ID}_sfx_{cue}"
        clip = f"mlbb_heroes_clip_{existing}"
        assert (ROOT / "sound/sfx" / f"{clip}.wav").is_file()
        write(ROOT / "sound/sfx" / f"{event}.sound_info",
              {"plays": [{"delay": 0, "clip": clip, "volume": volume}]})
        routes[f"asset/base/sound/sfx/{event}"] = {
            "type": "override",
            "remapping": f"asset/mlbb_heroes/sound/sfx/{event}",
        }
    temporary = file.with_suffix(".tmp")
    write(temporary, routes)
    temporary.replace(file)
    audit["effect_sounds"] = tuning


def main():
    audit = dict(source_facing="right", source_foot_pivot=[35, 61], packed_pivot=PIVOT,
                 basic="Wand poses from S1 plus separate projectile from harley-basic attack.png",
                 anchors=dict(wand_world=9000, hat="original foot position",
                              ring="target ground"),
                 release_ticks=dict(attack=8, cards=[8, 19, 30], blink=6, ring=12),
                 impact="first swept collision for cards; native target contact for bolt and ring",
                 detonation_after_contact=240,
                 removed=dict(skill="baked card groups in cels 5–7",
                              skill2="particle-only cels 6–7",
                              skill2_return="three hat-only cels, two blanks",
                              ult="airborne ring in cels 8–9",
                              card_vfx="grouped cards and flash cels"))
    sprite, portrait = body(audit)
    views, projectiles, bolt = effects(audit)
    for slot, number in ICONS.items():
        Image.open(SOURCE / "media" / f"harley-{number}.webp").convert("RGBA").save(
            ROOT / "icons" / f"{ID}_{slot}.png")
    portrait.crop((18, 14, 52, 48)).save(ROOT / "icons" / f"{ID}_portrait.png")
    place(bolt, (48, 32), (11, 5)).save(ROOT / "icons" / f"{ID}_attack.png")
    audit["icon_media"] = {slot: f"harley-{number}.webp" for slot, number in ICONS.items()}
    champion(sprite, views, projectiles)
    sound_routes(audit)
    write(SOURCE / "frame_map.json", audit)


if __name__ == "__main__":
    main()
