//! Build only valid inputs. Outside the duel the base AI retains pathing,
//! tower attacks, farming and low-health retreats.
use super::*;
// Do not walk past a legal duel to focus an unreachable target.
// Weight current effective HP, rather than the percentage on the bar.
fn exposure(gap: usize, hp: usize, armor: usize, can_duel: bool) -> usize {
    let reach = if can_duel && gap > 32_000 { 24_000 } else { 0 };
    gap + reach + hp.saturating_mul(100 + armor.min(150)).saturating_mul(42) / 100
}
fn open_with_kick(two: bool, safe: bool, gap: usize) -> bool {
    two && safe && gap <= 55000
}

#[derive(Clone, Copy)]
pub(super) struct Ai;
impl StablePlayerAi for Ai {
    fn id(&self) -> String {
        "mlbb_yin_combo".into()
    }
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn priority(&self) -> i32 {
        180
    }
    fn matches(&self, i: &StableAiInit) -> bool {
        i.champion_name == ID
    }
    fn think(&mut self, c: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player = c.player_id();
        let s = c.sim()?;
        let e = s.get_player(player)?.champion()?;
        if !e.is_alive() {
            return None;
        }
        let id = e.id();
        let key = crate::entity_key_ro(&s, id);
        let st = states().actors.get(&key).copied()?;
        let t = s.tick();
        let a = e.pos();
        let (hp, max) = e.hp();
        let hold = InputV1::move_to(a.0, a.1);
        if let Some((start, d)) = st.frenzy {
            if t >= start + 47 {
                let contact = (0..s.player_count())
                    .filter_map(|i| s.player_at(i)?.champion())
                    .any(|u| {
                        u.is_alive()
                            && u.is_targetable()
                            && u.team() != e.team()
                            && domain::allow(&s, id, u.id(), "aim")
                            && in_lane(a, d, u.pos(), 40000., 12000., u.radius() as f64)
                    });
                if !contact {
                    if let Some(active) = states().actors.get_mut(&key) {
                        active.cancel = true;
                    }
                }
            }
            return Some(hold);
        }
        if t < st.busy || st.warning.is_some() {
            return Some(hold);
        }
        let bad_base = base.is_some_and(|b| {
            matches!(
                InputKindV1::from_code(b.kind),
                Some(InputKindV1::Skill | InputKindV1::Skill2 | InputKindV1::Ult)
            )
        });
        let mut best = None;
        let can_duel = !st.lieh()
            && e.cooldown(SkillSlotV1::Ult)
                .is_some_and(|u| u.unlocked && u.remaining == 0 && u.charges > 0);
        for i in 0..s.player_count() {
            let Some(v) = s.player_at(i).and_then(|p| p.champion()) else {
                continue;
            };
            if !v.is_alive()
                || !v.is_targetable()
                || v.team() == e.team()
                || !s.is_visible(e.team(), v.id())
                || !domain::allow(&s, id, v.id(), "yin ai")
            {
                continue;
            }
            let gap = dist(a, v.pos()) as usize;
            if gap > 68000 {
                continue;
            }
            // In striking distance prefer a wounded backliner over a full-health tank.
            let value = exposure(gap, v.hp().0 + v.shield(), v.stat().defence, can_duel);
            if best.is_none_or(|(score, _, _, _)| value < score) {
                best = Some((value, v.id(), v.pos(), gap));
            }
        }
        let Some((_, v, p, gap)) = best else {
            if bad_base {
                if let Some(monster) =
                    (0..s.entity_count())
                        .filter_map(|i| s.entity_at(i))
                        .find(|u| {
                            u.team() != e.team()
                                && u.is_alive()
                                && u.is_targetable()
                                && matches!(
                                    u.kind(),
                                    Some(EntityKindV1::Minion | EntityKindV1::Jungle)
                                )
                                && dist(a, u.pos()) < 24000.
                                && domain::allow(&s, id, u.id(), "farm")
                        })
                {
                    return Some(InputV1::action(
                        InputKindV1::Attack,
                        InputTargetV1::target(monster.id()),
                    ));
                }
                return Some(hold);
            }
            return None;
        };
        if st.duel.is_none()
            && hp * 100 < max * 23
            && base.is_some_and(|i| i.kind == InputKindV1::Move.code())
        {
            return None;
        }
        let ready = |slot| {
            e.cooldown(slot)
                .is_some_and(|u| u.unlocked && u.remaining == 0 && u.charges > 0)
        };
        let clocks = st.clocks();
        let one = ready(SLOTS[0]) && t >= clocks[0];
        let two = ready(SLOTS[1]) && t >= clocks[1];
        let hit = InputV1::action(InputKindV1::Attack, InputTargetV1::target(v));
        let aim = InputTargetV1::pos(p.0, p.1);
        let punch = InputV1::action(InputKindV1::Skill, aim);
        let dash = InputV1::action(InputKindV1::Skill2, aim);
        let mut tries = Vec::new();
        let safe = st.duel.is_some()
            || (!(0..s.entity_count())
                .filter_map(|i| s.entity_at(i))
                .any(|u| {
                    u.is_tower()
                        && u.is_alive()
                        && e.team() != u.team()
                        && dist(p, u.pos()) < 62000.
                })
                && hp * 100 >= max * 30);
        if st.lieh() {
            // Commit the displacement before aiming the fixed-direction string.
            // Try Frenzy immediately if the host rejects the kick.
            if open_with_kick(two, safe, gap) {
                tries.push(dash);
            }
            if one && gap <= 39000 {
                tries.push(punch);
            }
        } else {
            let target_hp = s.get_entity(v)?.hp();
            let danger = hp * 100 < max * 32 && target_hp.0 * 100 > target_hp.1 * 40;
            let r = !danger
                && ready(SkillSlotV1::Ult)
                && eligible(&s, id, v, 32000.)
                && site(&s, [id, v]).is_some();
            if r && st.line.is_none()
                && (st.charge == 0 || !safe)
                && st.dash.is_none_or(|m| t >= m.start + 68)
            {
                tries.push(InputV1::action(InputKindV1::Ult, InputTargetV1::target(v)));
            }
            if one && st.charge == 0 && safe && gap <= 58000 {
                tries.push(punch);
            }
            if two && gap <= 57000 && safe && (gap > 22000 || st.charge == 0) && st.line.is_none() {
                tries.push(dash);
            }
        }
        if gap <= 22000 + e.radius() + s.get_entity(v)?.radius() {
            tries.push(hit);
        }
        if st.duel.is_some() || bad_base {
            tries.push(if safe {
                InputV1::move_to(p.0, p.1)
            } else {
                hold
            });
        }
        let result = tries.into_iter().find(|u| c.is_valid_input(u));
        result.or_else(|| bad_base.then_some(hold))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duel_chooses_reachable_squishy_but_honors_shields() {
        assert!(exposure(30_000, 880, 22, true) < exposure(13_000, 1450, 42, true));
        assert!(exposure(30_000, 880, 22, true) > exposure(13_000, 350, 42, true));
        assert!(exposure(32_000, 850, 20, true) < exposure(36_000, 600, 20, true));
        assert!(exposure(20_000, 1450, 25, true) > exposure(21_000, 950, 25, true));
    }
    #[test]
    fn kick_first_in_domain_and_only_when_safe() {
        for d in [10000, 22000, 40000] {
            assert!(open_with_kick(true, true, d));
        }
        assert!(!open_with_kick(false, true, 10000));
        assert!(!open_with_kick(true, false, 10000));
        assert!(!open_with_kick(true, true, 57000));
    }
}
