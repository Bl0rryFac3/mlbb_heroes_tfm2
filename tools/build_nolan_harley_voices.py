"""Install the verified default combat clips in the shared voice bank."""
from pathlib import Path
import json
import subprocess

ROOT = Path(__file__).resolve().parents[1]
VOICES = {
    "harley": {"basic": "vo_1421_008", "skill": "vo_1421_002",
               "skill2": "vo_1421_012", "ult": "vo_1421_006"},
    "nolan": {"basic": "vo_2221_004", "skill": "vo_2221_022",
              "skill2": "vo_2221_014", "ult": "vo_2221_001"},
}


def write(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def main():
    override = ROOT / "mod.override_info"
    routes = json.loads(override.read_text())
    for hero, slots in VOICES.items():
        for slot, take in slots.items():
            event = f"mlbb_{hero}_voice_{slot}"
            clip = f"mlbb_heroes_clip_{event}"
            root = ROOT / "sound/sfx"
            path = ROOT / "source" / hero / "voices" / f"{take}.mp3"
            subprocess.run([
                "ffmpeg", "-loglevel", "error", "-y", "-i", str(path),
                "-ac", "1", "-ar", "22050", "-c:a", "pcm_s16le",
                str(root / f"{clip}.wav"),
            ], check=True)
            write(root / f"{event}.sound_info", {
                "plays": [{"delay": 0, "clip": clip, "volume": 0.52 if slot == "basic" else 0.65}],
            })
            for id in (event, clip):
                routes[f"asset/base/sound/sfx/{id}"] = {
                    "type": "override", "remapping": f"asset/mlbb_heroes/sound/sfx/{id}",
                }
    write(override, routes)


if __name__ == "__main__":
    main()
