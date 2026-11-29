"""Pack Vexana and the Eternal Guard's supplied RGBA sheets."""
import json

from PIL import Image

from compile_fanny_visuals import ROOT, pack, place

ART = ROOT / "source/vexana/visuals"


def frames(name, cell, count):
    with Image.open(ART / (name + ".png")) as source:
        image = source.convert("RGBA")
    w, h = cell
    if image.width % w or image.height % h:
        raise ValueError(f"Unexpected grid in {name}")
    poses = [
        image.crop((x, y, x + w, y + h))
        for y in range(0, image.height, h)
        for x in range(0, image.width, w)
    ]
    used = [i for i, pose in enumerate(poses) if pose.getchannel("A").getbbox()]
    if used != list(range(count)):
        raise ValueError(f"Unexpected occupied frames in {name}: {used}")
    return poses[:count]


def actor(name, clips, size, contacts):
    pack("champions", name, {tag: (poses, ticks / 60) for tag, (poses, ticks) in clips.items()}, size)
    file = ROOT / "champions" / (name + "#anim.fanim")
    atlas = json.loads(file.read_text())
    for tag, (frame, tick) in contacts.items():
        track = atlas["anims"][tag]["frames"]
        first = tick / (60 * frame)
        rest = (clips[tag][1] - tick) / (60 * (len(track) - frame))
        for i, entry in enumerate(track):
            entry["duration"] = first if i < frame else rest
    file.write_text(json.dumps(atlas, indent=2) + "\n")


def main():
    caster = {}
    for tag, name, cell, count, ticks, offset in [
        ("idle", "idle", (72, 72), 9, 72, (0, -5)),
        ("run", "walk", (72, 72), 13, 42, (0, -5)),
        ("attack", "basic", (52, 45), 13, 26, (13, 10)),
        ("skill", "skill1", (52, 45), 9, 27, (13, 10)),
        ("skill2", "skill2", (52, 45), 9, 24, (13, 10)),
        ("ult", "ult", (52, 45), 13, 36, (13, 10)),
    ]:
        caster[tag] = ([place(p, (72, 72), offset) for p in frames(f"vexana-{name}", cell, count)], ticks)
    neutral = caster["idle"][0][0]
    caster["hit"] = ([place(neutral, (72, 72), (2, 1)), neutral], 14)
    body = neutral.crop(neutral.getchannel("A").getbbox())
    collapse = [body.rotate(angle, expand=True, resample=Image.Resampling.NEAREST) for angle in (0, 30, 58, 90)]
    caster["dead"] = ([place(p, (72, 72), ((72 - p.width) // 2, 55 - p.height)) for p in collapse], 44)
    actor("mlbb_vexana", caster, (72, 72),
          {"attack": (6, 10), "skill": (4, 12), "skill2": (5, 15), "ult": (7, 20)})

    size = (100, 100)
    guard = {}
    for tag, name, ticks in [
        ("idle", "eternal-guard idle", 75),
        ("run", "eternal guard-walk", 30),
        ("attack", "eternal guard-basic", 20),
        ("spawn", "eternal guard-spawn", 18),
        ("hit", "eternal-guard hit", 18),
        ("dead", "eternal guard-death", 48),
    ]:
        poses = [place(p, size, (0, -8)) for p in frames(name, size, 9)]
        if tag == "spawn":
            # Lead with the supplied flash on the real landing tick.
            poses = poses[5:] + [poses[-1]]
        guard[tag] = (poses, ticks)
        if tag in ("run", "attack"):
            guard[tag + "_left"] = ([p.transpose(Image.Transpose.FLIP_LEFT_RIGHT) for p in poses], ticks)
    actor("mlbb_vexana_guard", guard, size, {"attack": (4, 8), "attack_left": (4, 8)})

    for dest, name, cell, count, ticks in [
        ("basic_shot", "Vexana_Basic_Projectile", (20, 16), 5, 12),
        ("curse_visual", "Vexana_Nether_Touch_Marker (2)", (24, 16), 9, 42),
        ("curse_burst", "Vexana_Nether_Touch_Death_Burst", (48, 48), 9, 21),
        ("claw_burst", "Vexana_Deathly_Grasp_Burst", (56, 52), 9, 24),
        ("blast_warning", "Skill 2 · Cursed Blast ground", (48, 24), 9, 48),
        ("blast_impact", "Vexana_Cursed_Blast_Impact", (48, 48), 9, 26),
    ]:
        poses = frames(name, cell, count)
        pack("effects", f"vexana_{dest}", {"play": (poses, ticks / 60)}, cell)

    claw = frames("Skill 1 · Deathly Grasp projectile", (52, 52), 9)[0]
    for direction in range(8):
        pose = claw.rotate(-45 * direction, resample=Image.Resampling.NEAREST)
        pack("effects", f"vexana_claw_{direction}", {"play": ([pose], 1 / 60)}, (52, 52))


if __name__ == "__main__":
    main()
