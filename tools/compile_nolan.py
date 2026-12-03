"""Compile Nolan's owner-provided sheets, with matching screen and combat anchors."""
from PIL import Image, ImageOps
import json

from compile_minotaur import ROOT, pack, place, split, write

ID = "mlbb_nolan"
SOURCE = ROOT / "source/nolan"
CELL = (96, 80)
FOOT = (34, 58)
PIVOT = (48, 65)
BODY = {
    "idle": ("nolan-idle", [6] * 9),
    "run": ("nolan-walk", [3] * 13),
    "attack": ("nolan-basic attack", [2, 1, 1, 2, 1, 1, 2, 2, 2, 2, 2, 2, 6]),
    "hit": ("nolan-hit", [1, 1, 1, 1, 1, 1, 1, 1, 2]),
    "dead": ("nolan-death", [4, 4, 4, 4, 5, 5, 5, 5, 24]),
    "skill": ("nolan-skill1", [3, 2, 3, 2, 3, 3, 3, 3, 3]),
    "skill2": ("nolan-skill2", [2, 2, 3, 2, 3, 3, 3, 4, 4]),
    "ult": ("nolan-ult", [3, 3, 2, 2, 3, 2, 3, 2, 2, 2, 4, 4, 6]),
}


def prepare(audit):
    tracks = {}
    for tag, (file, ticks) in BODY.items():
        frames = split(file, (72, 72), len(ticks), audit, source=SOURCE)
        frames = [place(f, CELL, (PIVOT[0] - FOOT[0], PIVOT[1] - FOOT[1])) for f in frames]
        tracks[tag] = (frames, ticks)
    return pack("sprite", "nolan", tracks, PIVOT)


def effects(audit):
    bindings = []

    def bind(name, tracks, anchor, layer):
        anim = pack("effects", f"nolan_{name}", tracks, anchor)
        for tag in tracks:
            event = f"{ID}_{name}" if tag == "play" else f"{ID}_{name}_{tag}"
            bindings.append(dict(type="Animation", name=event, anim=anim, tag=tag,
                                 z=layer, is_follow=False))

    def rotated(frame, angle):
        canvas = place(frame, (96, 96), (12, 12))
        return canvas.rotate(-angle * 15, resample=Image.Resampling.NEAREST)

    rift = split("Shared rift · Passive, S1, and S2", (72, 72), 9, audit, source=SOURCE)
    bind("rift_open", {str(i): ([rotated(f, i) for f in rift[:5]], [2] * 5)
                       for i in range(12)}, (48, 48), 0)
    bind("rift_idle", {str(i): ([rotated(rift[6], i)], [9])
                       for i in range(12)}, (48, 48), 0)
    ult = split("Fracture · Ultimate", (72, 72), 12, audit, source=SOURCE)
    bind("rift_arm", {"play": (ult[:5] + [ult[4]], [3] * 6)}, (36, 36), 1)
    bind("rift_burst", {"play": (ult[5:], [2, 2, 2, 2, 2, 3, 3])}, (36, 36), 1)
    leap = split("nolan-passive", (72, 72), 13, audit, source=SOURCE)
    trail = []
    for i, original in enumerate(leap[4:9]):
        frame = original.copy()
        alpha = frame.getchannel("A").point(lambda x: x * (72 - i * 12) // 255)
        frame.putalpha(alpha)
        trail.append(frame)
    bind("leap", {"right": (trail, [2] * 5),
                  "left": ([ImageOps.mirror(f) for f in trail], [2] * 5)}, (34, 58), 0)
    return bindings


def champion(sprite, view_effects):
    data = dict(id=ID, category="Assassin", tags=["AD", "Melee", "CC"], sprite=sprite,
                anim_prefix="", view_effects=view_effects,
                passive=dict(passive_ref=f"mlbb_heroes:{ID}_passive"),
                skill_icons=[f"asset/mlbb_heroes/icons/{ID}_{slot}" for slot in ("skill", "skill2", "ult")],
                stat=dict(hp=820, attack=94, magic_power=0, defence=24, magic_resistance=21,
                          move_speed=1085, hp_regen=6, stack=0, crit_chance=0),
                growth=dict(hp=100, attack=6, magic_power=0, defence=4, magic_resistance=3,
                            move_speed=4, hp_regen=0, stack=0, crit_chance=0))
    for slot, windup, duration, cooldown, reach, casting, eligible in (
        ("attack", 10, 26, 58, 24000, "Targeting", "Enemy"),
        ("skill", 10, 25, 300, 32000, "Direction", "EnemyWithoutTower"),
        ("skill2", 7, 26, 390, 30000, "Direction", "EnemyWithoutTower"),
        ("ult", 8, 38, 1680, 29000, "Direction", "EnemyWithoutTower"),
    ):
        data[slot] = dict(action_name=slot, start_timing=windup, duration=duration,
                          cooltime=cooldown, range=reach, casting_type=casting,
                          casting_target=eligible, cancelable=False, can_use_with_move=False,
                          attack_type="BaseAttack" if slot == "attack" else "Skill",
                          description=f"#asset/base/text/champion?description.{ID}.{slot}",
                          effect=dict(type="Native", effect_ref=f"mlbb_heroes:{ID}_{slot}"))
    write(ROOT / "champion" / f"{ID}.data_champion", data)


def main():
    audit = dict(source_facing="right", foot=FOOT, packed_pivot=PIVOT, body=BODY,
                 release_ticks=dict(attack=10, expansion=10, gauge_start=7, gauge_arrival=17,
                                    fracture=[8, 13, 18], retreat=29, rift_fuse=18),
                 baked_effects="Body clips retain their sword and travel streaks. The separate sheets provide ground rifts and bursts.",
                 leap="The passive sheet supplies a translucent afterimage at departure. The native basic remains the contact pose.")
    champion(prepare(audit), effects(audit))
    for slot, slug in (("passive", "passive"), ("skill", "skill-1"),
                      ("skill2", "skill-2"), ("ult", "skill-3")):
        Image.open(SOURCE / "media" / f"{slug}.webp").convert("RGBA").save(ROOT / "icons" / f"{ID}_{slot}.png")
    idle = Image.open(SOURCE / "received/nolan-idle.png").convert("RGBA")
    idle.crop((14, 11, 52, 49)).save(ROOT / "icons" / f"{ID}_portrait.png")
    idle.crop((14, 18, 52, 56)).save(ROOT / "icons" / f"{ID}_attack.png")
    path = ROOT / "style/champion_view.champion_view"
    style = json.loads(path.read_text())
    style["entries"][ID] = {"face": {"x": 0, "y": -38}, "center": {"x": 0, "y": -16},
                            "banpick_center": {"x": 0, "y": -11}}
    write(path, style)
    write(SOURCE / "frame_map.json", audit)


if __name__ == "__main__":
    main()
