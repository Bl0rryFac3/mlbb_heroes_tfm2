# Vexana Eternal Guard · Windows candidate 1.1.206

This candidate builds on the 33-hero 1.1.205 source and targets Teamfight Manager 2 0.7.4.

## Cause

The ultimate could land 70,000 units from Vexana, while all Guard targets had to be within 35,000 units of Vexana. A Guard beside the champion caught by the landing could find an empty target list and walk back. Inside that range the selector picked the closest visible unit, and the swing required enough terrain clearance for the Guard to walk all the way to the target's center.

## Changes

- The Guard looks for visible enemies within 35,000 units of its own position, allowing for target radius. The owner tether covers the 70,000 cast reach and 25,000 landing radius. The Guard returns toward Vexana if it has no reachable target or falls outside the tether.
- It prefers champions and can still swing at eligible minions, monsters and summons. During pursuit it steps up to 1,100 units per tick. Return movement retains its 750-unit step.
- The Guard checks the line of its swing separately from walking clearance. A short terrain detour can bring it to a legal attack position on the far side of an obstacle. Hits still recheck target visibility, reach, tether and Guard crowd control at contact.
- Summon health, damage, splash, curse, spawn timing, 72-tick swing cadence, 600-tick lifetime and owner-death cleanup retain their existing rules. The scripted swing remains the sole damage source for the Guard's basics.

## Verification

616 Rust tests passed and one inherited test was ignored. Mock-host regressions cover a full-range summon, champion priority over a closer minion, exact contact and repeat-swing ticks, terrain detouring, limited clearance near walls, lost visibility, stun, fallback targeting, owner death and expiry. Champion schema reported 136 passes, effect-field validation reported zero missing fields, and all 520 override routes passed.

Live TFM2 playtest is pending. In a match, summon beside a champion from maximum range with a minion close to the landing. Check the Guard's first sword hit and watch it chase the champion around a nearby wall. Compare the sword animation with the damage number and check the return when the opponent escapes.
