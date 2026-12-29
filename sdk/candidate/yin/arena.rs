//! R14 fixed-site policy with monster and terrain clearance. Guard incoming neutral teleports only during a duel.
use super::*;
// A clear spawn point is insufficient. On 0.8.0 ordinary monsters ran
// ~61 units from their own spawn and the multi-unit camp spawns off-center.
// Leave 128 units of travel outside the entire sprite+flame rectangle.
// None of these positions is on a camp, even between spawns.
pub(super) const SITES: [Point; 5] = [
    (838000, 816000),
    (808000, 808000),
    (816000, 856000),
    (110000, 148000),
    (146000, 102000),
];
// Keep the 1.1.260 locations on maps without a jungle.
const LANE_SITES: [Point; 5] = [
    (572000, 488000),
    (808000, 808000),
    (484000, 392000),
    (472000, 568000),
    (452000, 452000),
];
const ROAM: i64 = 128000;
const STILL: i64 = 20000;
const LIVE: i64 = 64000;
type Mask = [bool; SITES.len()];
static ROOMS: Mutex<Option<Mask>> = Mutex::new(None);

// Ember art occupies x=-86..87, y=-69..43 in view units. Allow another
// 63 horizontally, 38 above and 112 below for the monster's sprite and
// its health bar. Use this even for camps that have yet to spawn.
fn camp_budget(p: Point, camps: &[Point]) -> i64 {
    // Only the stock paired neutral objective coordinates qualify for
    // the smaller reserve. Unknown and single spawns get the mobile budget.
    if matches!(p, (288000, 288000) | (672000, 672000))
        && camps.iter().filter(|&&x| x == p).count() == 2
    {
        STILL
    } else {
        ROAM
    }
}
fn live_budget(kind: Option<EntityKindV1>, speed: usize) -> i64 {
    if matches!(kind, Some(EntityKindV1::Epic | EntityKindV1::Serpen)) && speed == 0 {
        STILL
    } else {
        LIVE
    }
}
pub(super) fn clearance(p: Point, c: Point, radius: u64) -> i64 {
    let extra = radius.saturating_sub(24000).min(960000) as i64;
    let dx = p.0.abs_diff(c.0).min(i64::MAX as u64) as i64 - 150000;
    let dy =
        p.1.abs_diff(c.1).min(i64::MAX as u64) as i64 - if p.1 >= c.1 { 155000 } else { 107000 };
    dx.max(dy) - extra
}

fn floor_clear(c: Point, grid: &crate::Grid) -> bool {
    let (x, y) = c;
    ((x - 36000) / 32000..=(x + 36000) / 32000).all(|i| {
        ((y - 20000) / 32000..=(y + 20000) / 32000).all(|j| {
            grid.cells
                .get(j as usize)
                .and_then(|row| row.get(i as usize))
                == Some(&0)
        })
    })
}
fn eligible_sites(walls: &crate::Grid, bushes: &crate::Grid, camps: &[Point]) -> Mask {
    SITES.map(|c| {
        floor_clear(c, walls)
            && floor_clear(c, bushes)
            && camps
                .iter()
                .all(|&p| clearance(p, c, 0) > camp_budget(p, camps))
    })
}

pub(crate) fn read_sites(doc: &StableJsonDoc<'_>) {
    let read = || {
        let walls = crate::parse_int_grid(&doc.get_json("walls")?)?;
        let bushes = crate::parse_int_grid(&doc.get_json("bushes")?)?;
        let raw = doc.get_json("camps")?;
        let camps = if raw.trim() == "[]" {
            vec![]
        } else {
            crate::fanny_map::parse_layout(&raw)?
        };
        Some(eligible_sites(&walls, &bushes, &camps))
    };
    let active = read();
    *ROOMS.lock().unwrap_or_else(|p| p.into_inner()) = active;
    if std::env::var_os("MLBB_YIN_TRACE").is_some() {
        crate::wlog(format!("ROOMS moba={active:?}"));
    }
}

pub(super) fn neutral(kind: Option<EntityKindV1>) -> bool {
    matches!(
        kind,
        Some(EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen)
    )
}

#[derive(Clone, Copy)]
pub(super) struct Duel {
    pub enemy: usize,
    pub center: Point,
    home: [Point; 2],
    pub start: usize,
    log: usize,
    lanes: Option<(u32, u32)>,
}
pub(super) fn limit(p: Point, c: Point) -> Point {
    (
        p.0.clamp(c.0 - 25000, c.0 + 25000),
        p.1.clamp(c.1 - 10000, c.1 + 10000),
    )
}
fn near(p: Point, c: Point, r: u64) -> bool {
    p.0.abs_diff(c.0) <= 72000 + r && p.1.abs_diff(c.1) <= 29000 + r
}
pub(super) fn site(s: &StableSim, pair: [usize; 2]) -> Option<Point> {
    // Non-MOBA modes share only a subset of the open cells. A populated
    // MOBA map mask also covers camps whose occupants are currently dead.
    let (sites, mask) = match crate::fanny_map::cable_mode(s) {
        Some(GameModeKindV1::SingleLane) => (LANE_SITES, [true, false, true, true, true]),
        Some(GameModeKindV1::DeathMatch) => (LANE_SITES, [true, false, false, false, true]),
        _ => (
            SITES,
            ROOMS
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .as_ref()
                .copied()?,
        ),
    };
    // Read each host entity once per selection. Test camp and projectile
    // exclusion before ranking the remaining sites by distance from traffic.
    let mut scores = mask.map(|enabled| enabled.then_some(260000u64));
    for i in 0..s.entity_count() {
        let Some(e) = s.entity_at(i) else { continue };
        if pair.contains(&e.id()) {
            continue;
        }
        let kind = e.kind();
        let monster = neutral(kind);
        let budget = if monster {
            live_budget(kind, e.stat().move_speed)
        } else {
            0
        };
        if !monster && !e.is_alive() {
            continue;
        }
        let p = e.pos();
        let r = e.radius() as u64;
        let building = e.is_tower() || e.kind() == Some(EntityKindV1::Nexus);
        for (slot, c) in scores.iter_mut().zip(sites) {
            if slot.is_none() {
                continue;
            }
            if monster {
                if clearance(p, c, r) <= budget {
                    *slot = None;
                }
            } else if near(p, c, r.min(16000)) {
                *slot = None;
            } else if !building {
                *slot = slot.map(|old| old.min(traffic_gap(p, c, r)));
            }
        }
    }
    for i in 0..s.projectile_count() {
        let Some(p) = s.projectile_at(i) else {
            continue;
        };
        if p.is_end {
            continue;
        }
        for (slot, c) in scores.iter_mut().zip(sites) {
            if near((p.x, p.y), c, 30000) {
                *slot = None;
            }
        }
    }
    choose(sites, scores)
}

// The artists' flame envelope extends beyond the actors' movement box.
// Reserve more space below the center for upright units. With equal clearance
// prefer the established corner at (808,808). Selection stops on successful entry.
fn traffic_gap(p: Point, c: Point, r: u64) -> u64 {
    let x = p.0.abs_diff(c.0).saturating_sub(87000);
    let y =
        p.1.abs_diff(c.1)
            .saturating_sub(if p.1 > c.1 { 90000 } else { 70000 });
    x.max(y).saturating_sub(r.min(16000))
}
fn choose(sites: [Point; 5], scores: [Option<u64>; SITES.len()]) -> Option<Point> {
    scores
        .into_iter()
        .enumerate()
        .filter_map(|(i, s)| s.map(|gap| (gap, i == 1, std::cmp::Reverse(i))))
        .max()
        .map(|(_, _, i)| sites[i.0])
}
pub(super) fn eligible(s: &StableSim, id: usize, v: usize, reach: f64) -> bool {
    let (Some(a), Some(b)) = (s.get_entity(id), s.get_entity(v)) else {
        return false;
    };
    a.is_alive()
        && b.is_alive()
        && b.is_targetable()
        && a.team() != b.team()
        && real(s, v)
        && s.is_visible(a.team(), v)
        && !domain::inside(s, id)
        && !domain::inside(s, v)
        && !immune(s, v)
        && dist(a.pos(), b.pos()) <= reach
}
fn lane(s: &StableSim, id: usize) -> Option<u32> {
    (0..s.player_count())
        .filter_map(|i| s.player_at(i))
        .find(|p| p.champion().is_some_and(|e| e.id() == id))?
        .lane()
        .map(|l| l.code())
}
fn enter(s: &mut StableSim, id: usize, v: usize, st: &mut State) -> bool {
    if st.interrupted || !eligible(s, id, v, 44000.) {
        return false;
    }
    let Some(c) = site(s, [id, v]) else {
        return false;
    };
    let home = [at(s, id).unwrap(), at(s, v).unwrap()];
    let start = s.tick();
    let lanes = lane(s, id).zip(lane(s, v));
    if !domain::begin(s, id, v, 481) {
        return false;
    }
    for (i, x) in [id, v].into_iter().enumerate() {
        let goal = (c.0 - 16000 + 32000 * i as u64, c.1 - 6000);
        if !s.entity_set_pos(x, goal.0, goal.1) || at(s, x) != Some(goal) {
            for (j, u) in [id, v].into_iter().enumerate() {
                domain::leave(s, u);
                s.entity_set_pos(u, home[j].0, home[j].1);
            }
            return false;
        }
    }
    st.clear_actions(s, id);
    st.duel = Some(Duel {
        enemy: v,
        center: c,
        home,
        start,
        log: s.kill_log_count(),
        lanes,
    });
    st.enhanced = [0; 2];
    st.visual.left = false;
    st.visual.last = at(s, id).unwrap();
    let mut b = BuffV1::timed(ARMOR, 481);
    b.defence = 12;
    b.magic_resistance = 12;
    replace(s, id, b);
    states().kills.remove(&crate::entity_key_ro(s, id));
    sync(s, id, st);
    fx(s, id, 11, at(s, id).unwrap(), false);
    trace(
        s,
        id,
        format!("enter enemy={v} center={c:?} deadline={}", start + 480),
    );
    true
}
// The host can despawn dead champions before the next match hook.
// Missing entities alone never pay. Require the victim-specific on_kill
// receipt or a matching team and both lanes from a new host kill-log entry.
fn won(elapsed: usize, owner_alive: bool, target_alive: bool, personal_kill: bool) -> bool {
    elapsed < 480 && owner_alive && !target_alive && personal_kill
}
fn personal(s: &StableSim, id: usize, d: Duel) -> bool {
    let key = crate::entity_key_ro(s, id);
    if states()
        .kills
        .get(&key)
        .is_some_and(|&(v, t)| v == d.enemy && t >= d.start && t < d.start + 480)
    {
        return true;
    }
    let Some((a, b)) = d.lanes else { return false };
    let team = s.get_entity(id).map(|e| e.team());
    (d.log..s.kill_log_count())
        .filter_map(|i| s.kill_log_at(i))
        .any(|k| {
            k.tick >= d.start
                && k.tick < d.start + 480
                && Some(k.killer_team) == team
                && k.killer_position == a
                && k.killed_position == b
        })
}
// A direct post-tick teleport changes simulation coordinates but may leave
// the native bar at the previous location until the host records movement.
// Finish the last raw unit (0.001 view units) in a single host movement tick.
// The two endpoints are in the same cell. No other actor receives this step.
fn finish_from(home: Point, allowed: bool) -> Option<Point> {
    if !allowed || !(56000..=904000).contains(&home.0) || !(56000..=904000).contains(&home.1) {
        return None;
    }
    let x = if home.0 % 32000 == 0 || home.0 == 56000 {
        home.0 + 1
    } else {
        home.0 - 1
    };
    Some((x, home.1))
}
// Fear, Charm and Taunt keep their own attributes and target on ABI 13.
// The one-unit finish must not compete with another ForceMove, or execute
// while an untargetable actor is hidden. Unknown controllers fail closed.
fn permits_step(kind: Option<CcKindV1>) -> bool {
    matches!(
        kind,
        Some(
            CcKindV1::Fear
                | CcKindV1::Charm
                | CcKindV1::Taunt
                | CcKindV1::Stun
                | CcKindV1::Bind
                | CcKindV1::Airborne
                | CcKindV1::BlockAttack
                | CcKindV1::BlockSkill
                | CcKindV1::BlockMoveSkill
                | CcKindV1::Animation
        )
    )
}
fn can_finish(s: &StableSim, id: usize) -> bool {
    s.get_entity(id).is_some_and(|e| {
        e.is_alive()
            && e.is_targetable()
            && (0..e.cc_count())
                .all(|i| permits_step(e.cc_at(i).and_then(|c| CcKindV1::from_code(c.kind))))
    })
}
fn still_waiting(now: usize, start: usize, home: Point, current: Option<Point>) -> bool {
    now >= start && now - start <= 180 && current == Some(home)
}
// Hidden time never consumes the stationary retry window. Refresh at the
// live reveal point, including after a long banish or movement while hidden.
// Do not reveal the actor, remove CC, or move back to a stale home position.
fn reveal_point(pending: bool, targetable: bool, current: Option<Point>) -> Option<Point> {
    if pending && targetable {
        current
    } else {
        None
    }
}
fn resume_return(s: &mut StableSim, id: usize, st: &mut State) {
    if st.held_return.is_some()
        && s.get_entity(id)
            .is_some_and(|e| e.is_alive() && !e.is_targetable())
    {
        st.held_return = None;
        st.reveal_refresh = true;
    }
    if st.reveal_refresh {
        if st.duel.is_some() || !alive(s, id) {
            st.reveal_refresh = false;
            st.held_return = None;
            return;
        }
        let e = s.get_entity(id).unwrap();
        let Some(p) = reveal_point(st.reveal_refresh, e.is_targetable(), Some(e.pos())) else {
            return;
        };
        st.reveal_refresh = false;
        st.visual.last = p;
        st.visual.next = s.tick();
        st.held_return = Some((s.tick().saturating_sub(1), p));
        trace(s, id, format!("return_reveal at={p:?}"));
    }
    let Some((start, home)) = st.held_return.take() else {
        return;
    };
    if !still_waiting(s.tick(), start, home, at(s, id))
        || st.duel.is_some()
        || st.warning.is_some()
        || st.dash.is_some()
        || st.frenzy.is_some()
        || st.busy > s.tick()
        || st.landing.is_some()
    {
        return;
    }
    if s.tick() == start || !can_finish(s, id) {
        st.held_return = Some((start, home));
        return;
    }
    if let Some(from) = finish_from(home, true) {
        if s.entity_set_pos(id, from.0, from.1) {
            complete_step(s, id, st, from, home);
        }
    }
}
fn complete_step(s: &mut StableSim, id: usize, st: &mut State, from: Point, home: Point) {
    if at(s, id) != Some(from) || !can_finish(s, id) {
        if at(s, id) == Some(from) {
            s.entity_set_pos(id, home.0, home.1);
        }
        return;
    }
    let mut step = CcV1::of_kind(CcKindV1::ForceMove, 1);
    step.dx = home.0 as i64 - from.0 as i64;
    step.speed = 1;
    s.checked_apply_cc(id, id, &step);
    st.landing = Some((s.tick(), from, home));
    if std::env::var_os("MLBB_YIN_TRACE").is_some() {
        trace(
            s,
            id,
            format!(
                "return_step from={from:?} home={home:?} immune={} cc_after={:?}",
                immune(s, id),
                s.get_entity(id).map(|e| e.cc_count())
            ),
        );
    }
}
fn check_landing(s: &mut StableSim, id: usize, st: &mut State) {
    let Some((start, from, home)) = st.landing.take() else {
        return;
    };
    if s.tick() <= start {
        st.landing = Some((start, from, home));
        return;
    }
    // A banish submitted on the same tick as exit can first become
    // untargetable in the next host update, after the step was queued.
    if s.get_entity(id)
        .is_some_and(|e| e.is_alive() && !e.is_targetable())
    {
        st.reveal_refresh = true;
        st.held_return = None;
        trace(s, id, "return_hidden_after_step");
    }
    let current = at(s, id);
    // Only finish a missed step if still on that exact subpixel. Never undo
    // a walk, a dash, a knockback or any later movement.
    if s.tick() == start + 1 && current == Some(from) {
        s.entity_set_pos(id, home.0, home.1);
    }
    trace(
        s,
        id,
        format!(
            "return_check home={home:?} observed={current:?} final={:?}",
            at(s, id)
        ),
    );
}

pub(super) fn exit(s: &mut StableSim, id: usize, st: &mut State, win: bool) {
    let Some(d) = st.duel.take() else { return };
    // Last chance for a foreign teleport written after our previous tick.
    // Only a sample of this same duel, exactly one tick old, can be restored.
    transit::monitor(s, id, d);
    transit::forget(s, id);
    let t = s.tick();
    // End Frenzy before checking whether movement is allowed. Its own
    // immunity expires on exit. Other effects and external CC stay intact.
    st.clear_actions(s, id);
    st.reveal_refresh = false;
    st.held_return = None;
    st.landing = None;
    let mut finish = None;
    for (actor, p) in [id, d.enemy].into_iter().zip(d.home) {
        domain::leave(s, actor);
        if alive(s, actor) {
            let step = finish_from(p, actor == id && can_finish(s, id));
            if actor == id && step.is_none() && std::env::var_os("MLBB_YIN_TRACE").is_some() {
                trace(
                    s,
                    id,
                    format!(
                        "direct_return home={p:?} cc={:?} immune={} targetable={:?}",
                        s.get_entity(id).map(|e| e.cc_count()),
                        immune(s, id),
                        s.get_entity(id).map(|e| e.is_targetable())
                    ),
                );
            }
            let goal = step.unwrap_or(p);
            let mut ok = s.entity_set_pos(actor, goal.0, goal.1) && at(s, actor) == Some(goal);
            if ok {
                if let Some(from) = step {
                    finish = Some((from, p));
                }
            } else if step.is_some() {
                ok = s.entity_set_pos(actor, p.0, p.1) && at(s, actor) == Some(p);
            }
            if ok && actor == id && s.get_entity(id).is_some_and(|e| !e.is_targetable()) {
                st.reveal_refresh = true;
            } else if ok && actor == id && step.is_none() && finish_from(p, true).is_some() {
                st.held_return = Some((t, p));
            }
            trace(s, id, format!("restore actor={actor} ok={ok}"));
        }
    }
    s.entity_remove_buff(id, ARMOR);
    if win && alive(s, id) {
        st.carry = t + 480;
        st.enhanced = [0; 2];
        let amount = s.get_entity(id).unwrap().hp().1 * 12 / 100;
        s.checked_heal(id, id, amount);
        trace(s, id, format!("personal win heal_requested={amount}"));
        if !st.reveal_refresh {
            fx(s, id, 16, d.home[0], false);
        }
    } else {
        st.carry = 0;
    }
    if alive(s, id) {
        st.visual.last = at(s, id).unwrap_or(d.home[0]);
        st.visual.next = t;
        if let Some((from, home)) = finish {
            complete_step(s, id, st, from, home);
        }
        sync(s, id, st);
        if !win && !st.reveal_refresh {
            fx(s, id, 11, d.home[0], false);
        }
    }
    trace(
        s,
        id,
        format!(
            "exit duration={} win={win} carry_until={}",
            t - d.start,
            st.carry
        ),
    );
}
pub(super) fn update_arena(s: &mut StableSim, id: usize, st: &mut State) {
    let t = s.tick();
    check_landing(s, id, st);
    resume_return(s, id, st);
    if st.carry != 0 && t >= st.carry {
        st.carry = 0;
        st.clear_actions(s, id);
        sync(s, id, st);
        fx(s, id, 11, at(s, id).unwrap(), false);
        trace(s, id, "carry end");
    }
    if let Some((start, v)) = st.warning {
        if t >= start + 30 || st.interrupted || !eligible(s, id, v, 44000.) {
            st.warning = None;
            if t < start + 30 || !enter(s, id, v, st) {
                st.busy = 0;
                st.visual.action = None;
                shorten(s, id, SkillSlotV1::Ult, 180);
                trace(
                    s,
                    id,
                    format!("failed pull cd={}", slot(s, id, SkillSlotV1::Ult)),
                );
            }
        } else if t > start && (t - start) % 4 == 0 {
            if let (Some(a), Some(b)) = (at(s, id), at(s, v)) {
                sample(s, id, 9, b, false, ((t - start) * 9 / 30).min(8));
                sample(s, id, 10, mid(a, b), b.0 < a.0, (t - start) * 9 / 30);
            }
        }
    }
    let Some(d) = st.duel else { return };
    let elapsed = t - d.start;
    if elapsed >= 480 || !alive(s, id) || !alive(s, d.enemy) {
        let win = won(elapsed, alive(s, id), alive(s, d.enemy), personal(s, id, d));
        exit(s, id, st, win);
        return;
    }
    for actor in [id, d.enemy] {
        let p = at(s, actor).unwrap();
        let goal = limit(p, d.center);
        if goal != p {
            s.entity_set_pos(actor, goal.0, goal.1);
        }
    }
    let gap = transit::monitor(s, id, d);
    if std::env::var_os("MLBB_YIN_TRACE").is_some() {
        crate::wlog(format!(
            "YROOM t={t} owner={id} elapsed={elapsed} center={:?} free={gap}",
            d.center
        ));
    }
    // Both group markers are reserved for the full interval. Never retarget
    // the room, refresh its deadline or displace ordinary visitors.
    if elapsed % 4 == 0 && visible(s) {
        let foot = InputTargetV1::pos(d.center.0, d.center.1);
        for (name, n) in [("embers", 18), ("rim", 9)] {
            s.play_view_effect(
                &format!("mlbb_yin_{name}_{}", elapsed / 4 % n),
                id,
                &foot,
                0,
                0,
                0,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn quietest(scores: [Option<u64>; 5]) -> Option<Point> {
        choose(SITES, scores)
    }
    fn monster_near(p: Point, c: Point, r: u64) -> bool {
        clearance(p, c, r) <= 0
    }

    #[test]
    fn victory_requires_credit_and_survival_before_timeout() {
        assert!(won(479, true, false, true));
        assert!(!won(480, true, false, true));
        assert!(!won(200, false, false, true));
        assert!(!won(200, true, false, false));
        assert!(!won(200, true, true, true));
    }
    #[test]
    fn bounds_hold_through_480_ticks() {
        for c in SITES {
            for t in 0..480 {
                let p = limit((t * 1900, 950000 - t * 1700), c);
                assert!(p.0.abs_diff(c.0) <= 25000 && p.1.abs_diff(c.1) <= 10000);
                assert_eq!(limit(p, c), p);
            }
        }
    }
    #[test]
    fn origin_and_entry_have_clearance() {
        for c in SITES {
            for p in [(c.0 - 16000, c.1 - 6000), (c.0 + 16000, c.1 - 6000)] {
                assert_eq!(p, limit(p, c));
                assert!(near(p, c, 0));
            }
        }
    }
    #[test]
    fn final_step_keeps_the_cell_and_respects_control() {
        for x in [56000, 56001, 63999, 64000, 64001, 236034, 903999, 904000] {
            let p = (x, 123038);
            let q = finish_from(p, true).unwrap();
            assert_eq!(q.0.abs_diff(x), 1);
            assert_eq!(q.1, p.1);
            assert_eq!(q.0 / 32000, x / 32000);
            assert_eq!(finish_from(p, false), None);
        }
        assert_eq!(finish_from((0, 0), true), None);
    }
    #[test]
    fn tall_objectives_require_room_above_their_feet() {
        let morgard = (288000, 288000);
        assert!(!near(morgard, (248000, 240000), 16000));
        assert!(monster_near(morgard, (248000, 240000), 16000));
        for k in [
            EntityKindV1::Epic,
            EntityKindV1::Jungle,
            EntityKindV1::Serpen,
        ] {
            assert!(neutral(Some(k)));
        }
        assert!(!neutral(Some(EntityKindV1::Champion)));
        let c = SITES[0];
        assert!(monster_near((c.0 + 150000, c.1 + 155000), c, 0));
        assert!(monster_near((c.0, c.1 - 107000), c, 0));
        assert!(!monster_near((c.0, c.1 + 155001), c, 0));
        assert!(monster_near((c.0, c.1 + 160000), c, 30000));
    }
    #[test]
    fn respawn_wall_and_brush_block_before_entry() {
        let grid = crate::Grid::builtin(GameModeKindV1::Moba);
        let free = crate::Grid {
            cells: vec![vec![0; 30]; 30],
            bounds: None,
        };
        let mut obstruction = free.clone();
        let c = SITES[0];
        obstruction.cells[(c.1 / 32000) as usize][(c.0 / 32000) as usize] = 1;
        assert!(!eligible_sites(&grid, &obstruction, &[])[0]);
        assert!(!eligible_sites(&obstruction, &free, &[])[0]);
        assert_eq!(eligible_sites(&grid, &free, &SITES), [false; 5]);
        let mask = eligible_sites(&grid, &free, &[c]);
        assert!(!mask[0] && mask[4]);
        let camps=crate::fanny_map::parse_layout(r#"[{"pos":[[288000,288000],[288000,288000]],"ty":"Morgard"},{"ty":"Serpen","pos":[[672000,672000],[672000,672000]]}]"#).unwrap();
        assert_eq!(eligible_sites(&grid, &free, &camps), [true; 5]);
    }

    #[test]
    fn ranking_rejects_unavailable_sites_and_prefers_clear_space() {
        let visitor = (SITES[0].0 + 100000, SITES[0].1 + 48000);
        let near = traffic_gap(visitor, SITES[0], 8000);
        let far = traffic_gap(visitor, SITES[1], 8000);
        assert!(far > near);
        assert_eq!(
            quietest([Some(near), Some(far), None, None, None]),
            Some(SITES[1])
        );
        assert_eq!(
            quietest([Some(near), None, None, None, None]),
            Some(SITES[0])
        );
        assert_eq!(quietest([None; 5]), None);
        assert_eq!(quietest([Some(90000); 5]), Some(SITES[1]));
    }

    const CAMPS: [Point; 12] = [
        (496000, 752000),
        (752000, 496000),
        (176000, 592000),
        (592000, 176000),
        (256000, 448000),
        (448000, 256000),
        (351000, 800000),
        (800000, 351000),
        (288000, 288000),
        (288000, 288000),
        (672000, 672000),
        (672000, 672000),
    ];
    #[test]
    fn whole_roaming_area_is_outside_every_ring() {
        for c in SITES {
            for p in CAMPS {
                let budget = camp_budget(p, &CAMPS);
                assert!(clearance(p, c, 0) > budget);
                // Closest point in the square of reachable foot positions.
                // Diagonal motion and a respawn anywhere inside count too.
                let closest = (
                    c.0.clamp(p.0 - budget as u64, p.0 + budget as u64),
                    c.1.clamp(p.1 - budget as u64, p.1 + budget as u64),
                );
                assert!(!monster_near(closest, c, 24000));
                for tick in 0..480 {
                    let approach = |a: u64, b: u64| a as i64 + (b as i64 - a as i64) * tick / 479;
                    let pos = (
                        approach(p.0, closest.0) as u64,
                        approach(p.1, closest.1) as u64,
                    );
                    assert!(clearance(pos, c, 15000) > 0)
                }
            }
        }
    }
    #[test]
    fn late_visitor_rejected_even_when_camp_is_empty() {
        let old = LANE_SITES[0];
        let spawn = (752000, 496000);
        assert!(!monster_near(spawn, old, 15000));
        assert!(monster_near((692000, 496000), old, 15000));
        let blank = crate::Grid {
            cells: vec![vec![0; 30]; 30],
            bounds: None,
        };
        assert_eq!(eligible_sites(&blank, &blank, &CAMPS), [true; 5]);
        let moved = (SITES[0].0 - 270000, SITES[0].1);
        assert!(!monster_near(moved, SITES[0], 0));
        assert!(!eligible_sites(&blank, &blank, &[moved])[0]);
        assert_eq!(camp_budget((288000, 288000), &[(288000, 288000)]), ROAM);
        assert_eq!(live_budget(Some(EntityKindV1::Epic), 1), LIVE);
        assert_eq!(live_budget(Some(EntityKindV1::Jungle), 0), LIVE);
        assert_eq!(live_budget(Some(EntityKindV1::Serpen), 0), STILL);
    }

    #[test]
    fn external_motion_has_priority_over_bar_refresh() {
        use CcKindV1::*;
        assert!(!permits_step(Some(ForceMove)));
        for k in [
            Bind,
            Stun,
            Airborne,
            BlockAttack,
            BlockSkill,
            BlockMoveSkill,
            Animation,
        ] {
            assert!(permits_step(Some(k)));
        }
        assert!(!permits_step(None));
        assert!(![Some(Stun), Some(ForceMove)].into_iter().all(permits_step));
    }
    #[test]
    fn deferred_return_has_no_recall_or_stale_retry() {
        let p = (450000, 125000);
        assert!(still_waiting(303, 123, p, Some(p)));
        assert!(!still_waiting(304, 123, p, Some(p)));
        assert!(!still_waiting(124, 123, p, Some((450001, 125000))));
        assert!(!still_waiting(124, 123, p, None));
        assert!(!still_waiting(121, 123, p, Some(p)));
    }

    #[test]
    fn directional_cc_alone_and_stacked_preserves_step() {
        use CcKindV1::*;
        for k in [Fear, Charm, Taunt] {
            assert!(permits_step(Some(k)));
            assert!([Stun, Bind, k].into_iter().all(|v| permits_step(Some(v))));
            assert!(![k, ForceMove].into_iter().all(|v| permits_step(Some(v))));
        }
    }
    #[test]
    fn hidden_time_does_not_consume_retry_or_rewind_position() {
        let pos = (420000, 125000);
        for i in 0..600 {
            assert_eq!(reveal_point(true, false, Some((pos.0 + i, pos.1))), None);
        }
        let moved = (pos.0 + 600, pos.1);
        assert_eq!(reveal_point(true, true, Some(moved)), Some(moved));
        assert_eq!(reveal_point(false, true, Some(moved)), None);
        assert_eq!(reveal_point(true, true, None), None);
    }
}
