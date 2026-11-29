# Miya basic attacks and Moonlight Shadow

This build follows 1.1.211, including Saber's 1.1.209 combat source. The earlier combined Windows build remains the direct rollback.

## Findings and changes

In 1.1.210 and 1.1.211, confirmed primary hits against champions, minions, ordinary camps, and epic monsters could build stacks. Towers were excluded. The old full-stack path used a separate echo VFX and a custom shadow arrow. A range check in the release callback could suppress both the arrow and its damage when the target moved slightly beyond 74,000 units after the host selected it. The old path also emitted each arrow as a series of single-tick view effects.

Build 1.1.212 uses Team Samoyed's target-bound projectile API. The game selects the target and validates range before the six-tick release. The resulting projectile owns flight, rendering, and contact. The callback applies the attack snapshot once. Moon Arrow's extras and the shadow are skill packets, so only the primary uses the basic-attack route. Base HP is 900 and HP growth is 92.

The first five confirmed qualifying hits build up to 20% attack speed. Further eligible hits show the supplied Moonlight Shadow pose for 18 ticks. The shadow arrow follows the original target if it survives. Enemy champions, minions, jungle monsters, and towers all qualify. Split arrows and shadow hits cannot build stacks. The owner's tower rule is specific to this mod. The MLBB skill reference describes the echo as a full-stack follow-up. [Miya skill reference](https://mobile-legends.fandom.com/wiki/Miya) · [MLBB 2.2.16 patch notes](https://www.reddit.com/r/MobileLegendsGame/comments/1wjukvt/patch_notes_2216_org_server/) · [TFM2 stable projectile API](https://github.com/teamsamoyed/TeamfightManager2Mod/blob/main/docs/stable-api-reference.md)

## Windows playtest

1. Confirm build 1.1.212 in Mods and 900 base HP at level one before items or temporary buffs.
2. Watch a basic at close range, at maximum range, and against a moving target that retreats after the attack starts. Check one visible primary arrow and one damage number. Repeat with left and right facing.
3. From zero stacks, hit a champion, minion, jungle monster, and exposed tower in separate examples. Count five eligible hits to fill the meter. Check for one visible cyan echo and one separate follow-up on the next eligible hit. Check that an immune tower adds no stack when no damage lands. On a lethal full-stack primary, look for the echo even if the victim is already gone.
4. Use Moon Arrow on grouped targets and verify that neither split arrows nor the shadow add stacks or start another follow-up. Check playback in match view and replay.
5. Keep the existing Saber draft and Triple Sweep checks in `MIYA_SABER_1211_PLAYTEST.md` as regression checks for the combined build.
