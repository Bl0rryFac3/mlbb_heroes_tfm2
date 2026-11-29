# Saber Windows playtest 1.1.209

Based on v3.4.0 / 1.1.208 at commit `ef0d14a46fd49b58f981b24194e94aa41977470c`. Install the `mlbb_heroes` folder from `mlbb_heroes_1.1.209_windows_saber_hotfix.zip` and confirm build 1.1.209 in the Mods menu.

## Triple Sweep

The first cut knocks the target airborne for 40 ticks (about 0.67s). If an enemy retreats during the approach, Saber can continue for up to 14 ticks in total, with a 50,000-unit travel budget, terrain clearance and the existing tower checks. The three damage and animation beats are tied to actual contact at +0, +15 and +32 ticks. Crowd control, target loss and leaving reach still cancel later hits. The cooldown remains 22s.

## Orbiting Swords

| Hit | 1.1.208 | 1.1.209 |
| --- | --- | --- |
| Orbit contact | 26 + 18% Attack | 18 + 14% Attack |
| Launched sword | 22 + 22% Attack | 18 + 18% Attack |

At 96 Attack, two orbit contacts plus five launched swords fall from 301 to 237 raw damage. At 173 Attack, they fall from 414 to 329. These ceilings exclude other abilities and mitigation. Blade count, contact caps, travel, cooldown and refunds carry over. The eight localizations reflect the new damage and airborne.

## Windows match checks

- Cast Triple Sweep at melee range, then at the edge of cast range against a retreating target. Check that the knock-up and all three slashes line up, including the finisher.
- Check a wall or tower detour, an interrupted Saber, and loss of the original target mid-combo. Watch for a missing strike or a flash with no valid target.
- Compare S1 on an isolated hero and in a minion wave. Check orbit hits, launched blade damage and cooldown refunds separately.
