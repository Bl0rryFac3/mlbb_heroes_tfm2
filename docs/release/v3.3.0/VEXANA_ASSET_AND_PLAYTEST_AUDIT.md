# Vexana v3.3.0 Windows candidate audit

The rollback is published v3.2.0 / internal build 1.1.204. The released Windows archive matched all 2,192 files from the full source, including the DLL. The checked localization candidate SHA-256 is `30ec49934baa8fe6766cfd6cb12e41864b9c30056991551fa97275b9517eac61`. Its only change is `text/champion.i18n`, byte-identical to the one-member source patch. The new project starts from that localized baseline.

[Vexana Phase 0](https://app.notion.com/p/4269c01d37c98181b0fffcbd8a882c62) · [Roster localization audit](https://www.dropbox.com/preview/Shien%20Ken/MLBB_Heroes/04_docs/MLBB_Heroes_v3.2.0_Localization_Plan_and_Audit.md)

## Balance and timing

The authored combat values retain the Phase 0 budget. Vexana starts at 900 HP, 82 Attack, 40 Magic Power, 20 Armor, 20 Magic Resist and 900 movement speed. Growth is +100/+6/+18/+7/+4/+9 per level in that order. She retains the vanilla mage reference of 60,000 basic range and 90-tick basic interval. Relative to the shipped Valir, her starting HP, attack and magic power are 20, 2 and 5 higher. The Guard's HP is half Vexana’s authored HP, with inherited defenses, no regeneration and scripted melee. Verify its durability and its number of landed attacks before tuning.

| Event | Action time at 60 ticks/s | Resolution |
| --- | --- | --- |
| Basic | Windup 10t (0.167s), recovery 16t (0.267s), 90t interval | Release a homing projectile at 5,500 units/tick. Contact deals physical damage and applies curse to eligible targets. No separate basic impact was supplied. |
| Nether Touch | Mark 300t (5s) | Consume an owner-specific mark on observed death. A recent credited kill receipt can cover victims the engine already removed. An ally kill requires the marked corpse to remain observable. Expired marks and vanished/recycled entities without evidence do not burst. Process multiple existing marks deterministically. Burst hits do not create new marks. |
| Deathly Grasp | Windup 12t (0.200s), recovery 15t (0.250s), travel up to 15t (0.250s) | Sweep each segment in impact order at 5,000 units/tick. Each eligible unit can take one travel hit, and the first enemy champion stops the claw. Push lasts up to 8t (0.133s). Bloom after 12t (0.200s), then each affected champion can be feared once for 39t (0.650s). A miss ends at max range without a bloom. |
| Cursed Blast | Windup 15t (0.250s), recovery 9t (0.150s), warning 48t (0.800s) | Resolve the warning and one hit at the locked point regardless of the initial target's movement. |
| Eternal Guard | Windup 20t (0.333s), recovery 16t (0.267s), life 600t (10s) | Spawn on legal ground and apply landing damage and 36t (0.600s) knock-up. Shows the baked landing flash when the host exposes the new actor. Guard can start its first swing 18t (0.300s) after landing, connects 8t (0.133s) later, and can start subsequent swings every 72t (1.20s). Recheck visibility, reach, terrain, leash and CC at contact. Exit on death, expiry or owner death. |

Guard uses a targetable duration-limited native unit but its own engine attack profile is muted. Vexana's passive drives terrain-checked approach and one damaging strike. It follows directly along clear ground, returns toward Vexana when beyond the leash, and can stall behind terrain. It has no autonomous pathfinding detour or recall recast in this candidate. Guard movement animation, cleanup and health bars require an in-game check.

## Owner-supplied asset inventory

All 19 files decode with transparency (alpha range 0–255). Actors face screen-right at neutral. World effects are centered on the contact/cast point, except for the status marker attached to the victim and the projectile oriented along travel. Vexana and the Guard each have their own ground anchor. The caster's normalized anchor is near y=55 on the 72px canvas, and the Guard's neutral foot line is near y=76 on the 100px canvas.

| Exact filename | Sheet | Cells / usable | Use and review |
| --- | --- | --- | --- |
| vexana-idle.png | 216×216 | 72×72, 3×3 / 9 | Idle, approx. 45–46px height |
| vexana-walk.png | 288×288 | 72×72, 4×4 / 13 | Run, last three cells blank |
| vexana-basic.png | 208×180 | 52×45, 4×4 / 13 | Basic cast, baked staff swipe, cells touch staff/foot boundaries |
| vexana-skill1.png | 156×135 | 52×45, 3×3 / 9 | Claw cast, staff/robe touch some source edges |
| vexana-skill2.png | 156×135 | 52×45, 3×3 / 9 | Blast cast, staff/feet touch some source edges |
| vexana-ult.png | 208×180 | 52×45, 4×4 / 13 | Summon gesture, last three cells blank, art touches source edges |
| eternal guard-spawn.png | 300×300 | 100×100, 3×3 / 9 | Guard landing. Start on baked flash and recover on actual spawn. |
| eternal-guard idle.png | 300×300 | 100×100, 3×3 / 9 | Guard idle |
| eternal guard-walk.png | 300×300 | 100×100, 3×3 / 9 | Guard movement with both directions |
| eternal guard-basic.png | 300×300 | 100×100, 3×3 / 9 | Guard melee, baked sword arc at contact |
| eternal-guard hit.png | 300×300 | 100×100, 3×3 / 9 | Guard hit pose |
| eternal guard-death.png | 300×300 | 100×100, 3×3 / 9 | Guard death and dissolve at removal |
| Vexana_Basic_Projectile.png | 60×32 | 20×16, 3×2 / 5 | Basic projectile, final cell blank, trail touches side edge |
| Vexana_Nether_Touch_Marker (2).png | 72×48 | 24×16, 3×3 / 9 | Attached curse, some frames touch vertical edges |
| Vexana_Nether_Touch_Death_Burst.png | 144×144 | 48×48, 3×3 / 9 | Ground burst at death point |
| Skill 1 · Deathly Grasp projectile.png | 156×156 | 52×52, 3×3 / 9 | Uses first readable claw pose in eight directions for the per-tick sweep |
| Vexana_Deathly_Grasp_Burst.png | 168×156 | 56×52, 3×3 / 9 | Fixed impact bloom, large rings touch sides |
| Skill 2 · Cursed Blast ground.png | 144×72 | 48×24, 3×3 / 9 | Ground warning, ring reaches cell edges |
| Vexana_Cursed_Blast_Impact.png | 144×144 | 48×48, 3×3 / 9 | Beam and ground burst, strike reaches cell edges |

No dedicated Vexana hit or death sheets were present. The candidate uses a brief recoil and a rotated fall derived from the supplied idle. No second Guard sword arc or landing flash is layered over the baked art.

## Media and localization checks

| Slot | Icon source | Default voice recording and cue |
| --- | --- | --- |
| Basic | Host card fallback | `Audio381-basic01.ogg` at projectile release |
| Passive | `Nether Touch.png` in Champ Info | No voice cue |
| Skill 1 | `Deathly Grasp.png` | `Audio381-skill01.ogg` at claw release |
| Skill 2 | `Cursed Blast.png` | `Audio381-skill02.ogg` when the warning starts |
| Ultimate | `Eternal Guard.png` | `Audio381-attack04.ogg` on Vexana's summon cast |

Verified four 100×100 icon images and four mono Vorbis source recordings. The run-time audio bank contains one WAV per cue. Champ Info reads the same localized champion slots and discovers passive icons by the `<hero>_passive.png` filename. [Vexana wiki](https://mobile-legends.fandom.com/wiki/Vexana) · [Default audio](https://mobile-legends.fandom.com/wiki/Vexana/Audio#Default)

Each of the eight locales has 33 names, 165 descriptions and 132 ability titles. Existing 32-hero values match the audited localization patch. Vexana's numeric literals, title/tooltip headings and balanced color markup were checked across all eight locale rows. Live readability, regional naming preferences and Champ Info rendering need an in-client check.

## Live TFM2 0.7.4 checklist

- First confirm that the match opens with Vexana and that the Guard animates on arrival, movement, swing, hit and expiry. Test a summon near a wall, a target just outside the leash, a target leaving visibility during windup, and owner death before the swing. Compare one displayed strike with one damage receipt per eligible target.
- Test Nether Touch with Vexana and an ally each getting the last hit on a marked champion, lane minion and ordinary camp. Check simultaneous marked deaths, minute-long sessions, two Vexanas, replays and absent or reused IDs. If a marked minion is removed before an ally kill becomes observable, document the limit without treating absence as a death.
- Check claw at point-blank and max range and past a minion into a hero. Check that the first hero stops the claw, the bloom remains at the original impact point, and push then fear appear in order. Confirm the warning, beam and hit agree on the fixed S2 point.
- Listen to the four voice cues. Check roster labels, passive cards and all skill titles and descriptions in each locale with Champ Info enabled.
