# Miya Windows playtest 1.1.211

Build 1.1.211 combines Miya with the Dropbox 1.1.209 Saber combat source. Both heroes use the standard draft card. Public v3.4.0 / 1.1.208 remains the rollback build.

## Timing at 60 ticks per second

| Action | Timeline |
|---|---|
| Basic | The host commits release at tick 6. The primary resolves once on arrival. |
| Moon Blessing | The fifth eligible primary hit fills the stacks. Starting with the next eligible primary contact, the echo releases its own arrow one tick later. |
| Moon Arrow | Activation at tick 1, four-second window. The primary and up to two distinct extras use the same release. |
| Arrow of Eclipse | Cast snapshots Attack and ground position. Warning at tick 8, descent at tick 24, impact and bind at tick 32, then six advancing shards starting at tick 33. |
| Hidden Moonlight | Self-effect at tick 0. Up to 90 ticks of renewed conceal. Committing another action ends conceal and refills stacks. The view effect waits for any last two-tick invisibility lease to expire. |

The four English clips use one event per eligible committed action. S1 and S2 use distinct effort grunts from Miya's default voice bank. The shared voice gate may suppress a cue if another line occupies the channel.

## Live checks

1. Confirm build 1.1.211 in Mods. Open the draft, switch between Miya, Saber, Popol & Kupa, and Yu Zhong, then reopen the draft and repeat in a second match. Confirm that selecting and localizing each card works.
2. Check the bow-nock origin and release frames from both directions. Count arrow and contact effects on isolated, grouped, and moving targets. Check that structure hits never build stacks and that the sixth eligible hit produces the first shadow.
3. Compare Miya, Hanabi, and Karrie in no-item and later-item fights. Check wave clear, attack-effect and crit behavior, AI cast frequency, and the defensive ultimate's availability.
4. Walk a target out of S2 after cast. Check that the warning and impact stay at the selected point, that a bound enemy can attack, that the root cue ends on cleanse, and that the shards slow different victims without repeated damage to one victim.
5. Test Hidden Moonlight during ordinary removable control, suppression, and forced movement. Verify ally and enemy views, targeting and area damage, tower detection, natural expiry, early release, death, a projectile already in flight, and replay/spectator playback.
6. Check cue counts around canceled casts, split arrows, the shadow, S2 shards, and early reveal. Replay pause, seek, and resume should use the shared voice policy.

7. For Saber, cast Triple Sweep at the edge of range against a retreating target. Verify the finisher plays through relative to the cast timer. Test an immune but targetable opponent on the opening cut and record whether later hits land without airborne. Confirm the reduced orbit and launched blade damage and unchanged cooldown refunds.
