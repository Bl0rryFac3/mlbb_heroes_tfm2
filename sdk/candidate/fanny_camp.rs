//! Keep a short jungle step anchored to the monster between basic attacks.
//! An idle walk on a respawn can become a basic. Skill orders and flight pass through.
use super::*;

type Point = (u64, u64);
fn within(a: Point, b: Point, radius: u64) -> bool {
    let (dx, dy) = (a.0.abs_diff(b.0), a.1.abs_diff(b.1));
    dx <= radius && dy <= radius && dx * dx + dy * dy <= radius * radius
}

// At a camp the host alternates between the creep and an adjacent cell.
// A move spanning more than one diagonal cell is a rotation, not a shuffle.
fn local_step(here: Point, goal: Point, mob: Point) -> bool {
    within(here, mob, 17_000) && within(mob, goal, 68_000) && goal != mob
}

fn wake(here: Point, goal: Point, mob: Point) -> bool {
    here == goal && within(here, mob, 12_000)
}

// At low HP do not change the retreat. If the host then issues an
// immediate about-face onto the same wounded creep during attack recovery,
// finish the short step toward safety. Two eight-tick decisions already
// take her 18,079 units from the centre. Only checking within 12,000
// merely moved the turnaround one step farther from the creep.
fn keep_exit(here: Point, goal: Point, mob: Point, exit: Point) -> bool {
    if goal != mob
        || here == mob
        || !within(here, mob, 46_000)
        || exit == here
        || !within(exit, mob, 46_000)
    {
        return false;
    }
    let away = (here.0 as i64 - mob.0 as i64, here.1 as i64 - mob.1 as i64);
    let step = (exit.0 as i64 - here.0 as i64, exit.1 as i64 - here.1 as i64);
    let dot = away.0 * step.0 + away.1 * step.1;
    dot > 0
        && (dot as i128).pow(2) * 100
            > 81 * (away.0 * away.0 + away.1 * away.1) as i128
                * (step.0 * step.0 + step.1 * step.1) as i128
}
// Around large monsters the host alternates radial approach and spacing
// waypoints (roughly 18k and 28k every eight ticks). Settle just inside
// melee reach, on the same side. Keep lateral movement and rotations intact.
fn objective_step(here: Point, goal: Point, mob: Point) -> Option<Point> {
    if !within(here, mob, 32_000)
        || within(here, mob, 13_000)
        || !within(goal, mob, 32_000)
        || within(goal, mob, 13_000)
        || !within(here, goal, 12_000)
        || within(here, goal, 2_000)
    {
        return None;
    }
    let (dx, dy) = (here.0 as i64 - mob.0 as i64, here.1 as i64 - mob.1 as i64);
    let (gx, gy) = (goal.0 as i64 - mob.0 as i64, goal.1 as i64 - mob.1 as i64);
    // At most 1,000 units of tangential travel.
    let radius = ((dx * dx + dy * dy) as u64).isqrt() as i64;
    if (dx * gy - dy * gx).abs() > 1000 * radius {
        return None;
    }
    let x = (mob.0 as i64 + dx * 22_000 / radius).try_into().ok()?;
    let y = (mob.1 as i64 + dy * 22_000 / radius).try_into().ok()?;
    Some((x, y))
}
pub(super) fn settle(ctx: &mut StableAiContext<'_>, order: InputV1) -> Option<InputV1> {
    if order.kind != InputKindV1::Move.code() || ctx.lane() != Some(LaneV1::Jungle) {
        return None;
    }
    let pid = ctx.player_id();
    let goal = (order.x, order.y);
    let (here, point, id, ready, cautious, objective) = {
        let sim = ctx.sim()?;
        let actor = sim.get_player(pid)?.champion()?;
        let here = actor.pos();
        let (hp, max) = actor.hp();
        let cautious = hp.saturating_mul(100) <= max.saturating_mul(20);
        if !actor.is_alive()
            || hp.saturating_mul(100) <= max.saturating_mul(10)
            || !within(here, goal, 70_000)
            || has_named_buff(&sim, actor.id(), FLYING)
            || fanny_flight::blocked(&sim, actor.id())
        {
            return None;
        }
        let ready = actor.cooldown(SkillSlotV1::Attack)?.remaining == 0;
        // The host can keep issuing Move(camp centre) for several decisions
        // after the camp has respawned. Only replace that stationary order.
        if ready && here != goal {
            return None;
        }
        let mut target = None;
        let mut objective = None;
        for i in 0..sim.entity_count() {
            let Some(other) = sim.entity_at(i) else {
                continue;
            };
            match other.kind() {
                Some(EntityKindV1::Champion | EntityKindV1::Tower)
                    if other.team() != actor.team()
                        && other.is_alive()
                        && within(here, other.pos(), 110_000)
                        && sim.is_visible(actor.team(), other.id()) =>
                {
                    return None
                }
                Some(EntityKindV1::Jungle)
                    if other.is_alive()
                        && other.is_targetable()
                        && within(
                            here,
                            other.pos(),
                            if !ready && cautious && goal == other.pos() {
                                46_000
                            } else {
                                17_000
                            },
                        )
                        && sim.is_visible(actor.team(), other.id()) =>
                {
                    let (current, full) = other.hp();
                    if (ready && wake(here, goal, other.pos())) || (!ready && current < full) {
                        // Prefer a wounded monster consistently in multi-creep camps.
                        let key = (current, other.id(), other.pos());
                        target = Some(target.map_or(key, |old| key.min(old)));
                    }
                }
                Some(EntityKindV1::Epic | EntityKindV1::Serpen)
                    if !ready
                        && !cautious
                        && other.is_alive()
                        && other.is_targetable()
                        && within(here, other.pos(), 32_000)
                        && sim.is_visible(actor.team(), other.id()) =>
                {
                    let (current, full) = other.hp();
                    if current < full {
                        if let Some(place) = objective_step(here, goal, other.pos()) {
                            let key = (current, other.id(), place);
                            objective = Some(objective.map_or(key, |old| key.min(old)));
                        }
                    }
                }
                _ => {}
            }
        }
        let large = target.is_none();
        let (_, id, point) = target.or(objective)?;
        if fanny_flight::read(entity_key_ro(&sim, actor.id())).is_some() {
            return None;
        }
        (here, point, id, ready, cautious, large)
    };
    let action = if objective {
        if let Some(walk) = ctx
            .run_away_without_skill_input()
            .filter(|a| a.kind == InputKindV1::Move.code())
        {
            if goal == (walk.x, walk.y) {
                return None;
            }
        }
        InputV1::move_to(point.0, point.1)
    } else if cautious {
        if ready || goal != point {
            return None;
        }
        let walk = ctx.run_away_without_skill_input()?;
        if walk.kind != InputKindV1::Move.code() || !keep_exit(here, goal, point, (walk.x, walk.y))
        {
            return None;
        }
        walk
    } else if ready {
        InputV1::action(InputKindV1::Attack, InputTargetV1::target(id))
    } else {
        if !local_step(here, goal, point) {
            return None;
        }
        InputV1::move_to(point.0, point.1)
    };
    ctx.is_valid_input(&action).then_some(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fanny_low_health_camp_step_preserves_retreat_and_longer_orders() {
        let body = (494402, 750402);
        let mob = (496000, 752000);
        let goal = (464000, 720000);
        assert!(keep_exit(body, mob, mob, goal));
        assert!(!keep_exit(body, goal, mob, goal));
        assert!(!keep_exit(body, mob, mob, body));
        assert!(!keep_exit(body, mob, mob, (528000, 784000)));
        assert!(!keep_exit(body, mob, mob, (464000, 784000)));
        assert!(!keep_exit(body, mob, mob, (432000, 720000)));
        assert!(!keep_exit((480000, 752000), mob, mob, goal));
    }
    #[test]
    fn fanny_camp_wounded_return_at_both_recorded_distances() {
        let mob = (496_000, 752_000);
        let exit = (464_000, 720_000);
        for p in [
            (489608, 745608),
            (483216, 739216),
            (476824, 732824),
            (470432, 726432),
        ] {
            assert!(keep_exit(p, mob, mob, exit));
            assert!(!keep_exit(p, exit, mob, exit));
            assert!(!keep_exit(p, mob, mob, (528_000, 784_000)));
        }
        assert!(!keep_exit(exit, mob, mob, exit));
    }

    #[test]
    fn fanny_camp_replays_both_low_hp_order_sequences() {
        let mob = (496_000, 752_000);
        let exit = (464_000, 720_000);
        for orders in [[exit, mob, exit, mob, exit], [exit, mob, exit, exit, mob]] {
            let mut p = (489608u64, 745608u64);
            // 1,130 units per tick on the diagonal. Both original sequences
            // reversed repeatedly before the next attack was ready.
            for goal in orders {
                let next = if keep_exit(p, goal, mob, exit) {
                    exit
                } else {
                    goal
                };
                assert_eq!(next, exit);
                p = (
                    p.0.saturating_sub(6392).max(exit.0),
                    p.1.saturating_sub(6392).max(exit.1),
                );
            }
        }
    }
    #[test]
    fn fanny_epic_recorded_orders_converge_on_one_melee_position() {
        let m = (288000, 288000);
        let a = objective_step((311591, 301229), (303545, 296717), m).unwrap();
        let b = objective_step((303559, 296725), (312582, 301784), m).unwrap();
        assert!(within(a, b, 6) && within(a, m, 22_010) && !within(a, m, 21_990));
        assert!(within(
            a,
            objective_step(a, (303545, 296717), m).unwrap(),
            4
        ));
        let flip = |p: Point| (960000 - p.0, 960000 - p.1);
        assert_eq!(
            Some(flip(a)),
            objective_step(flip((311591, 301229)), flip((303545, 296717)), flip(m))
        );
    }
    #[test]
    fn fanny_epic_both_objectives_in_the_previous_five_on_five() {
        // Measured endpoints from two full eight-tick legs.
        for (m, a, b) in [
            ((288000, 288000), (310503, 303453), (302951, 298267)),
            ((672000, 672000), (691428, 652471), (684936, 658997)),
        ] {
            let p = objective_step(a, b, m).unwrap();
            let q = objective_step(b, a, m).unwrap();
            assert!(within(p, q, 10));
            assert!(within(p, m, 24000));
        }
    }
    #[test]
    fn fanny_epic_ignores_corner_turns_rotations_and_stationary_orders() {
        let m = (288000, 288000);
        let a = (306000, 288000);
        for q in [
            m,
            a,
            (306000, 296000),
            (336000, 336000),
            (319000, 288000),
            (306123, 288000),
        ] {
            assert_eq!(None, objective_step(a, q, m));
        }
        assert_eq!(None, objective_step(m, a, m));
    }
    #[test]
    fn fanny_spawn_requires_an_idle_order_and_melee_contact() {
        let spot = (351000, 800000);
        assert!(wake(spot, spot, (351000, 810000)));
        assert!(!wake(spot, (350000, 801000), (351000, 810000)));
        assert!(!wake(spot, spot, (351000, 815000)));
    }
    #[test]
    fn fanny_short_diagonal_recovery_allows_a_camp_but_not_a_rotation() {
        let mob = (448_000, 256_000);
        assert!(local_step((449611,257626),(496000,304000),mob));
        assert!(!local_step((449611,257626),(512000,304000),mob));
        assert!(!local_step((471000,257626),(496000,304000),mob));
    }

    #[test]
    fn fanny_local_camp_steps_are_distinct_from_rotations() {
        let m = (176000, 592000);
        assert!(local_step(m, (144000, 560000), m));
        assert!(local_step(
            (502272, 758272),
            (496000, 752000),
            (495435, 751435)
        ));
        assert!(!local_step((200000, 592000), m, m));
        assert!(!local_step(m, (256000, 448000), m));
        assert!(!local_step(m, m, m));
    }
}
