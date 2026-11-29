# Saber · Hero 34 · Windows playtest 1.1.207

Based on v3.3.0 / 1.1.206 at tag commit `eaba3dfff3996f42316ed74b8359e16d37aa21f0`. Vexana’s champion data, guard code, and existing localized text are identical to that tag. The audio change checks the simulation origin before either shared priority path can queue a retry.

## Balance

The Phase 0 budget is intact. Saber uses the Assassin category, stock action selection, and physical damage through the host’s regular attack pipeline. The basic lands at tick 8 of a 20-tick action and has a 60-tick interval.

| Stat | Level 1 | Growth per level | Level 12 |
| --- | ---: | ---: | ---: |
| HP | 810 | 100 | 1,910 |
| Attack | 96 | 7 | 173 |
| Magic Power | 0 | 0 | 0 |
| Defense | 25 | 4 | 69 |
| Magic Resist | 22 | 3 | 55 |
| Move Speed | 1,100 | 5 | 1,155 |
| HP regeneration | 6 | 0 | 6 |

| Raw physical damage | Formula | At 96 Attack | At 173 Attack |
| --- | --- | ---: | ---: |
| Orbit | 22 + 15% Attack | 36 | 47 |
| Directed sword | 18 + 20% Attack | 37 | 52 |
| Charge | 35 + 35% Attack | 68 | 95 |
| Empowered basic | 25 + 130% Attack | 149 | 249 |
| Triple Sweep | 2 × (32 + 24% Attack) + (62 + 48% Attack) | 218 | 291 |
| Ultimate with two orbit hits and three directed swords | Three strikes and five sword hits | 401 | 541 |
| Full setup | Three strikes, two orbit hits, five directed swords, Charge and empowered basic | 692 | 989 |

Damage uses integer truncation per multiplier and the totals are before mitigation. A directed sword deals 50% when the main target is a lane minion or when an enemy is hit along its path. Basic attacks on towers use ordinary damage and preserve the empowered charge and orbit swords. Epic and Serpen can take direct damage. Enemy’s Bane applies to champions, minions, and ordinary jungle monsters.

## Art and timing

The source has 22 PNGs. The build script records the SHA-256, cell size, and occupied bounds for each in `source/saber/frame_map.json`. Body bounds use right-facing source cells of 72 × 72, padded to 96 × 80 at (12, 4) with game pivot (48, 63). Blade trails reaching the received cell edge are preserved at their current lengths. Draft idle uses nine 8-tick frames. Basic A and B use the baked arcs on source frame 5 and 3 at tick 8. Hit uses five nonblank frames. Run and death use nine.

| Beat | Art and trigger |
| --- | --- |
| S1 cast | Body frames 1–9. Three baked cast-accent frames start at tick 8. Ring spawns on the same tick. |
| S1 blades | Five evenly spaced slots at 20,000 world radius. Render each active slot 15,000 above its ground point with front and back layers. Spend the slot nearest the struck enemy. Nine-frame projectile source recut into three-frame directional clips. Spark uses six nonblank frames, at the struck enemy. |
| S2 | Two anticipation poses during the 6-tick windup. Recut travel poses 3–8 to the 6–10 legal travel ticks. Wake uses the real traversed position and the same octant as the movement. Pose 9 plays on recovery. |
| Empowered basic | Separate lunge at basic tick 4 and contact on body pose 5 at tick 8. Use the supplied nine-frame crescent at the attacking side, with both left and right bindings. The supplied static crescent is an intake reference. |
| Ultimate | Approach poses 1–4 over eight ticks. The first flash is Approach 5 at cast tick 8. Second Cut 2 starts at tick 23 and Finisher 5 starts at tick 40. Relative to the first hit the cuts are +0, +15 and +32. The three finite strike clips start only when the hit stage is reached, so subsequent stages never start after cancellation. Landing uses the supplied landing continuation. |

Saber stays targetable during the ultimate. Hard control, invalidating the original target, an obstructed approach, and losing melee reach cancel pending cuts. The approach stops short of moving farther into enemy tower danger. S1 lasts 240 ticks and orbit contacts cap at two confirmed hits per victim. Confirmed basics and individual Triple Sweep hits spend a sword. Only the primary flying sword’s confirmed damage refunds 15 and 30 ticks across the two cooldowns. Charge damage, orbit hits, and sword splash apply no refund and spend no blade.

## Voice and combat sounds

| Action | Source | Trigger |
| --- | --- | --- |
| Basic A/B and empowered | `Audio031-basic01.ogg` | Once at accepted basic. Same shared actor and global voice gates. |
| Orbiting Swords | Shipped synthetic `mlbb_gusion_sfx_s2_throw` | Once at cast. Dedicated default English Saber line absent from the archive. |
| Charge | Shipped synthetic `mlbb_gusion_sfx_ult` | Once at cast. Dedicated default English Saber line absent from the archive. |
| Triple Sweep | `Audio031-ult.ogg` | Once at accepted cast through the shared priority gate. |

Saber requests audio from match view, spectate, or replay. Orbit contacts, sword hits, brush transitions, and follow-up strikes do not request cast audio. Vexana requests one cue when the basic projectile spawns and at each accepted S1, S2 warning, and summon. The follow-up projectile hit, bloom, blast, and Guard swings have no cast audio call. The entire installed bank contains 146 distinct retained voice cues and 146 corresponding WAVs.

Official skill icon and voice sources are credited in `source/saber/MEDIA.md`. The Champ Info companion reads the eight-locale `description.mlbb_saber` and `skill_name.mlbb_saber` keys automatically, and indexes the mod’s `mlbb_saber_passive.png` and `mlbb_saber_attack.png`. Its default basic card title uses the locale resource from the installed companion.

## Windows match checklist

- [ ] Verify 1.1.207 in the Mods menu. Saber shows a moving idle and the four official ability icons. Open the five-card Champion Info view with the companion installed.
- [ ] Watch a jungle route and a lane wave. Check ordinary hits, both basic poses, and five-slot Defense stacking and refresh. Test structures and an epic objective.
- [ ] Start with five distinct blades. Confirm the same sword leaves its orbit on launch, the two-contact orbit cap, and cooldown changes only on primary launched damage. Repeat with an invulnerable target and during a brush exit.
- [ ] Cast Charge along an open lane and against a corner. Check actual wake direction and length, no wall crossing, and a single separate empowered lunge and crescent.
- [ ] Cast Triple Sweep from melee and at the edge of cast range. Count three flashes with hits at +0, +15 and +32 relative to the first strike. Interrupt after hit one and hit two in separate fights.
- [ ] Compare a no-item fight and a later item build against an isolated and a protected carry. Check AI cast frequency, chase, and retreat choices.
- [ ] Listen for one basic and ultimate cue, one combat SFX per S1/S2 cast, and no voice replay from contacts, brush, or the three cuts. Check normal replay, pause/seek, and a match with Vexana. Verify her Guard prioritizes visible enemy champions and swings without repeating the summoning cue.
