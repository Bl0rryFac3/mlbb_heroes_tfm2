# v3.4.0 build 1.1.208

Saber joins as Hero 34. The final build follows the 1.1.207 playtest. TFM2 0.7.4 is the Windows target.

## Saber tuning

| Field | 1.1.207 | 1.1.208 |
| --- | --- | --- |
| Orbit radius | 20,000 | 30,000 |
| S1 cast check | 28,000 | 38,000 |
| S1 / S2 / R base cooldown | 10s / 8s / 44s | 5s / 4s / 22s |
| Orbit contact | 22 + 15% AD | 26 + 18% AD |
| Launched blade | 18 + 20% AD | 22 + 22% AD |
| Charge | 35 + 35% AD | 42 + 40% AD |
| Empowered basic | 25 + 130% AD | 30 + 145% AD |
| Triple Sweep first two cuts | 32 + 24% AD each | 38 + 28% AD each |
| Triple Sweep finisher | 62 + 48% AD | 72 + 56% AD |
| Control on first landed cut | Airborne, 40t | Stun + Bind, 40t |

The blades use the same coordinates for rendering and collision. S1 still has five blades for four seconds and a two-contact cap per enemy. On a confirmed primary sword hit, the host takes 15 ticks off S1 and 30 ticks off S2. A new cast replaces the current ring.

Triple Sweep uses Franco’s Bloody Hunt helper for the control pair. The SDK exposes Stun and Bind as separate control effects and the host applies its ordinary control rules. The three strike times are +0, +15, and +32 ticks from first contact. Saber stays targetable and can be interrupted before any remaining cut.

At level 1 (96 Attack), the three-hit total rises from 218 to 253 raw physical damage. The upper bound with two orbit touches, all five swords, Charge, and the empowered basic rises from 692 to 803. At level 12 (173 Attack), those totals rise from 291 to 340 and from 989 to 1,145. The upper bound assumes every hit lands before mitigation. The regular basic and starter stats retain their playtest values.

## Tooltip review

Reviewed Saber, Vexana, Minotaur, X.Borg, Sun, and Eudora against older entries such as Franco, Lancelot, and Aldous. Saber uses short action-led descriptions with the roster’s AD markup in all eight locales. The English X.Borg, Minotaur, and Vexana tooltips use the same approach. Vexana’s 35,000-unit search starts from the Guard, which favors visible champions. The Guard correction covers all eight languages. The runtime tuning in this release is limited to Saber.

## Verification

624 Rust tests passed with one pre-existing manual test ignored. The tests cover the wider orbit collision, existing Vexana Guard behavior, confirmed-hit sword refunds, and the grounded first-cut control and interruption sequence. The Windows x64 package and stable entry export were checked. Updated tooltips were checked against their damage and cooldown values.

The new control and larger orbit still need a live Windows match for visual and AI cast-frequency checks. The original Saber showcase depicts the 1.1.207 playtest.
