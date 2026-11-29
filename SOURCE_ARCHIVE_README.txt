MLBB Heroes v3.4.0 contains 34 heroes and targets Teamfight Manager 2 0.7.4. Install with mlbb_heroes_1.1.209_windows_saber_hotfix.zip. The Mods menu shows 1.1.209.

Saber's supplied sheets and source media are in source/saber. Rebuild with python tools/compile_saber.py using Pillow and FFmpeg. See docs/SABER_1209_PLAYTEST.md for the Saber hotfix and docs/release/v3.4.0/BUILD_v3.4.0.md for the published baseline.

The Rust crate is in sdk/candidate and the matching stable SDK is in sdk/mod-api-stable. Run cargo test --locked --manifest-path sdk/candidate/Cargo.toml.

Minotaur's original sprites, voice takes, skill icons, and source hashes are under source/minotaur. Run python tools/compile_minotaur.py with Pillow and FFmpeg to rebuild the atlases, icons, and voice events. See docs/MINOTAUR_1204_PLAYTEST.md for the tuning and in-game checks.

The compact bank keeps a single recording per retained cue. Run python tools/compact_voice_bank.py to audit the WAVs and sound event routes. If rebuilding other heroes from original media, reapply the compact bank before packaging.

Vexana notes are in docs/release/v3.3.0. See VEXANA_GUARD_1206_PLAYTEST.md for the Guard follow-up.

Original Vexana character and VFX sheets are in source/vexana/visuals. Rebuild with python tools/compile_vexana_visuals.py. Original English voice cues are in source/vexana/audio.
