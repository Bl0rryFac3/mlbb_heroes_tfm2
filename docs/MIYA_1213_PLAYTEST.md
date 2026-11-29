# Miya Moonlight Shadow playtest 1.1.213

## Findings

TFM2 0.7.4 applies projectile damage after the impact callback returns. In the instrumented 1.1.212 Lane Test, 118 primary impacts submitted damage and zero showed an immediate HP or shield drop. The next-tick damage hook received the resolved amount. The old immediate comparison skipped the stack update even when damage landed.

Lane Test also records match visuals with an unknown simulation origin. The shared voice gate excludes that origin. The shadow now goes through the visual effect API independently of the voice gate.

## Changes

- A confirmed primary impact adds one Moon Blessing stack for four seconds. Each stack adds 4% attack speed, up to 20%. Enemy champions, minions, jungle monsters, and damageable towers qualify. Split arrows, the shadow arrow, and Arrow of Eclipse do not add stacks.
- Five boxes above Miya show the current count. The sixth qualifying hit and subsequent hits at full stacks show a separate cyan archer. Its own homing arrow fires three ticks into the 18-tick animation and follows the original target while it lives.
- Miya has 900 base HP. The build carries the Saber 1.1.209 combat update and the standard Saber draft card. Build 1.1.211 is the rollback for Miya’s older projectile implementation.

## Verification

- The TFM2 0.7.4 Windows client under Wine displayed accumulating boxes and the separate archer in a Miya versus Ogre Lane Test replay. The temporary damage trace confirmed stack accumulation on minions, champions, and towers and read back a 20% attack-speed buff at five stacks.
- Rust checks cover deferred damage, shield-only hits, immune targets, same-target Eclipse and primary impacts, retreating targets at range, lethal hits, the shadow release frame, and the shared audio gate.

## Windows spot checks

1. Verify that Mods displays 1.1.213 and that Miya starts with 900 HP at level one. Use one installation of MLBB Heroes.
2. Watch six primary hits with less than four seconds between hits. Look for five filled boxes and one separate archer on hit six. Repeat against a champion, minions, a jungle camp, and an exposed tower.
3. Watch a close basic and a max-range basic against a retreating target. Check that the primary arrow arrives once and that S1 extras neither add stacks nor create additional shadows.
4. Check Hidden Moonlight on early reveal and natural expiry. Verify that the five boxes clear after four seconds without an eligible hit. Reopen a replay and confirm the shadow is visible on both facings.
5. Verify that passive arrows do not replay Miya’s voice. Check Saber’s draft card and Triple Sweep using `MIYA_SABER_1211_PLAYTEST.md`.

[TFM2 stable SDK](https://github.com/teamsamoyed/TeamfightManager2Mod/blob/main/docs/stable-api-reference.md) · [Miya skill reference](https://mobile-legends.fandom.com/wiki/Miya)
