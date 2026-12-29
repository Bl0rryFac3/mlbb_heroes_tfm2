//! Short-lived ground decisions for a Fanny with zero cable charges.
use super::*;
type Point = (f64, f64);

#[derive(Clone, Copy)]
struct Backstep {
    tick: usize,
    here: Point,
    step: Point,
}

#[derive(Clone, Copy)]
struct Travel {
    actor: EntityKey,
    last: usize,
    aim: Point,
    back: Option<Backstep>,
}

#[derive(Clone, Copy)]
struct Waypoint {
    actor: EntityKey,
    tick: usize,
    goal: Point,
}

#[derive(Clone, Copy)]
struct ExitStep {
    start: Waypoint,
    near: Point,
    direction: Point,
    last: usize,
}

// If the second step of a confirmed retreat would clip a corner, try
// skirting it on open ground. Recheck threats on every candidate. This
// helper is never used to create, slow down, or redirect an active hook.
fn escape_stride(
    grid: &Grid,
    here: Point,
    axis: Point,
    mut safe: impl FnMut(Point) -> bool,
) -> Option<(Point, Point)> {
    const C: f64 = std::f64::consts::FRAC_1_SQRT_2;
    for (cos, sin) in [
        (1., 0.),
        (C, C),
        (C, -C),
        (0.5, 0.8660254037844386),
        (0.5, -0.8660254037844386),
    ] {
        let dir = (axis.0 * cos - axis.1 * sin, axis.0 * sin + axis.1 * cos);
        let step = point_on_ray(here, dir, 12000.);
        if fanny_flight::clear_step(grid, here, step) && safe(step) {
            return Some((step, dir));
        }
    }
    None
}

#[derive(Clone, Default)]
pub(super) struct Footwork {
    rejected: Option<Waypoint>,
    exiting: Option<ExitStep>,
    history: [Option<Waypoint>; 3],
    critical: [Option<Waypoint>; 3],
    route: Option<Travel>,
    way: Option<Waypoint>,
    repeated: bool,
    approach: Option<Approach>,
    retreat: Option<(EntityKey, usize, usize)>,
}

#[derive(Clone, Copy)]
struct Approach {
    actor: EntityKey,
    first: usize,
    target: usize,
}
impl Footwork {
    // A completed waypoint must not become useful again just because
    // the actor has stepped outside the arrival radius. A new host move
    // may establish that destination again.
    pub(super) fn retire_arrived(&mut self, key: EntityKey, here: Point) {
        if self.way.is_some_and(|p| p.actor == key && distance(here, p.goal) <= 12_000.) {
            self.way = None;
            self.repeated = false;
        }
        if self.rejected.is_some_and(|p| p.actor == key && distance(here, p.goal) <= 12_000.) {
            self.rejected = None;
        }
    }

    // A far-off S2 position often encodes a direction. When the bank is
    // empty alternating boundary aims are not new destinations. Keep an
    // actual stock step, or the first travel intent, through one short
    // burst of rejected S2 orders. Never feed a correction back as input.
    pub(super) fn ground_goal(&mut self, key:EntityKey, now:usize, here:Point, goal:Point, safe:impl Fn(Point)->bool) -> Point {
        let usable = |p:Waypoint| {
            let d=distance(here,p.goal);
            p.actor==key && (1..=36).contains(&now.saturating_sub(p.tick)) && d>12_000.
                && safe(p.goal)
        };
        if let Some(old)=self.way.filter(|p| usable(*p)) {
            // Stay with the host's last move while the rejected aim is far
            // beyond wall reach. Any real order from the host takes priority.
            if distance(here,goal)>CABLE_RANGE && distance(here,old.goal)<=CABLE_RANGE {
                return old.goal;
            }
        }
        if let Some(old)=self.rejected.filter(|p|usable(*p)) {
            if distance(here,goal)>CABLE_RANGE || distance(here,old.goal)>CABLE_RANGE {
                return old.goal;
            }
        }
        self.rejected=Some(Waypoint{actor:key,tick:now,goal});
        goal
    }


    // No cast is possible. Don't ping-pong between two nearby healthy
    // opponents during the same basic recovery. Keep the first legal walk
    // for at most half a second. A retreat, ready basic, charged hook, CC,
    // loss of vision, an execute or a newly dangerous route takes priority.
    pub(super) fn approach(
        &mut self,
        sim: &StableSim<'_>,
        all: &[UnitSnap],
        caster: &UnitSnap,
        target: &UnitSnap,
        cooling: bool,
        grid: impl FnOnce() -> Option<Grid>,
    ) -> Option<InputV1> {
        if !cooling
            || !target.champion
            || caster.hp.saturating_mul(100) <= caster.max_hp.saturating_mul(40)
            || target.hp.saturating_mul(100) <= target.max_hp.saturating_mul(30)
            || distance(caster.pos, target.pos) > 48_000.
        {
            self.approach = None;
            return None;
        }
        let actor = entity_key_ro(sim, caster.id);
        if fanny_flight::blocked(sim, caster.id) || fanny_flight::read(actor).is_some() {
            self.approach = None;
            return None;
        }
        let now = sim.tick();
        if let Some(last) = self
            .approach
            .filter(|p| p.actor == actor && (1..=30).contains(&now.saturating_sub(p.first)))
        {
            if last.target == target.id {
                return None;
            }
            if let Some(prior) = all.iter().find(|v| {
                v.id == last.target
                    && v.champion
                    && v.targetable
                    && v.alive
                    && v.team != caster.team
                    && is_unit_visible(sim, caster.team, v)
            }) {
                let a = distance(caster.pos, prior.pos);
                let b = distance(caster.pos, target.pos);
                let dot = (prior.pos.0 - caster.pos.0) * (target.pos.0 - caster.pos.0)
                    + (prior.pos.1 - caster.pos.1) * (target.pos.1 - caster.pos.1);
                if (4_000.0..=48_000.0).contains(&a)
                    && dot < -0.82 * a * b
                    && !is_unsafe_tower_route(all, caster, prior.pos, 0.)
                    && fanny_flight::clear_step(&grid()?, caster.pos, prior.pos)
                {
                    return Some(InputV1::move_to(
                        world_u64(prior.pos.0),
                        world_u64(prior.pos.1),
                    ));
                }
            }
        }
        self.approach = Some(Approach {
            actor,
            first: now,
            target: target.id,
        });
        None
    }
}

impl Footwork {
    // A rejected cable can otherwise turn an actual walking retreat into
    // a new chase on the very next decision. Only carry a real, recent
    // ground waypoint. Never extend the window from the replacement itself.
    pub(super) fn remember(&mut self, key: EntityKey, tick: usize, goal: Point) {
        self.approach = None;
        self.repeated = self.way.is_some_and(|p| {
            p.actor == key && p.goal == goal && (1..=12).contains(&tick.saturating_sub(p.tick))
        });
        self.way = Some(Waypoint {
            actor: key,
            tick,
            goal,
        });
    }

    pub(super) fn recent_exit(
        &self,
        key: EntityKey,
        tick: usize,
        here: Point,
        target: Point,
    ) -> Option<Point> {
        let prev = self.way?;
        if key != prev.actor || !(1..=20).contains(&tick.saturating_sub(prev.tick)) {
            return None;
        }
        let step = prev.goal;
        let a = distance(here, step);
        let gap = distance(here, target);
        if !(4_000.0..=96_000.).contains(&a) || gap <= 24_000. || gap > CABLE_RANGE {
            return None;
        }
        let dot = (step.0 - here.0) * (target.0 - here.0) + (step.1 - here.1) * (target.1 - here.1);
        (dot < -0.65 * a * gap).then_some(step)
    }

    // Two consecutive walks to the same spot carry more information
    // than one impossible request to hook a distant enemy behind us.
    fn distant_reversal(&self, key: EntityKey, tick: usize, here: Point, target: Point) -> bool {
        let Some(p) = self.way else { return false };
        if !self.repeated || p.actor != key || !(1..=10).contains(&tick.saturating_sub(p.tick)) {
            return false;
        }
        let gap = distance(here, target);
        let step = distance(here, p.goal);
        let dot =
            (p.goal.0 - here.0) * (target.0 - here.0) + (p.goal.1 - here.1) * (target.1 - here.1);
        gap > 100_000. && gap <= CABLE_RANGE && step >= 8_000. && dot < -0.9 * gap * step
    }
    pub(super) fn safe_step(
        &self,
        sim: &StableSim<'_>,
        all: &[UnitSnap],
        caster: &UnitSnap,
        victim: &UnitSnap,
    ) -> Option<InputV1> {
        if !(victim.champion || victim.monster) || self.way.is_none() {
            return None;
        }
        let key = entity_key_ro(sim, caster.id);
        if caster.hp.saturating_mul(100) > caster.max_hp.saturating_mul(40)
            && (!victim.champion || !self.distant_reversal(key, sim.tick(), caster.pos, victim.pos))
        {
            return None;
        }
        let step = self.recent_exit(key, sim.tick(), caster.pos, victim.pos)?;
        if (!victim.champion && caster.hp.saturating_mul(100) > caster.max_hp.saturating_mul(20))
            || fanny_flight::blocked(sim, caster.id)
            || fanny_flight::read(key).is_some()
            || is_unsafe_tower_route(all, caster, step, 0.)
            || all.iter().any(|u| {
                u.alive
                    && u.champion
                    && u.team != caster.team
                    && distance(caster.pos, u.pos) < 100_000.
                    && distance(step, u.pos) < distance(caster.pos, u.pos)
                    && is_unit_visible(sim, caster.team, u)
            })
        {
            return None;
        }
        fanny_map::cable_mode(sim)?;
        let grid = fanny_flight::cable_grid(sim, None, all);
        fanny_flight::clear_step(&grid, caster.pos, step)
            .then(|| InputV1::move_to(world_u64(step.0), world_u64(step.1)))
    }

    pub(super) fn retreating(&mut self, actor: EntityKey, threat: usize, now: usize) {
        self.retreat = Some((actor, threat, now));
        self.route = None;
    }

    // No extra aggro radius. Briefly keep an actual retreat when the same
    // pursuer steps just outside the 100k radius. Never refresh from this branch.
    pub(super) fn keep_exit(
        &self,
        actor: EntityKey,
        now: usize,
        caster: &UnitSnap,
        victim: &UnitSnap,
        step: Point,
    ) -> bool {
        let Some((key, threat, started)) = self.retreat else {
            return false;
        };
        let gap = distance(caster.pos, victim.pos);
        key == actor
            && now > started
            && now - started <= 30
            && victim.champion
            && (threat == victim.id
                || caster.hp.saturating_mul(100) <= caster.max_hp.saturating_mul(20))
            && caster.hp.saturating_mul(100) <= caster.max_hp.saturating_mul(42)
            && gap > 100_000.
            && gap <= CABLE_RANGE
            && distance(step, caster.pos) > 1.
            && distance(step, victim.pos) > gap
    }

    // A distant positional cast can recur between the host's walk commands.
    // It is evidence of the route, never an instruction to cast a cable.
    pub(super) fn travel(&mut self, actor: EntityKey, tick: usize, aim: Point) {
        if let Some(p) = self.route.as_mut() {
            if p.actor == actor && tick > p.last && tick - p.last <= 14 && aim == p.aim {
                p.last = tick;
                return;
            }
        }
        self.route = Some(Travel {
            actor,
            last: tick,
            aim,
            back: None,
        });
    }

    fn repeated_step(
        &mut self,
        actor: EntityKey,
        tick: usize,
        here: Point,
        step: Point,
    ) -> Option<Point> {
        let route = self.route.as_mut()?;
        if actor != route.actor || tick <= route.last || tick - route.last > 7 {
            self.route = None;
            return None;
        }
        let length = distance(here, step);
        if !(CELL - 1.0..=CELL * std::f64::consts::SQRT_2 + 1.0).contains(&length) {
            return None;
        }
        let (dx, dy) = (here.0 - step.0, here.1 - step.1);
        let aim = route.aim;
        let forward = dx * (aim.0 - here.0) + dy * (aim.1 - here.1);
        if forward < 0.98 * length * distance(here, aim) {
            return None;
        }
        // Accept a real change of direction. Only intervene after the same
        // backstep returns to its exact starting cell on the same route.
        let old = route.back.replace(Backstep { tick, here, step })?;
        if !(12..=28).contains(&tick.saturating_sub(old.tick))
            || old.here != here
            || old.step != step
        {
            return None;
        }
        self.route = None;
        Some((here.0 + dx, here.1 + dy))
    }

    // Coalesce successive waypoints on the same heading. A single turn, a
    // turn back, or a third destination is not sufficient evidence of a loop.
    fn alternate(
        &mut self,
        actor: EntityKey,
        tick: usize,
        here: Point,
        goal: Point,
    ) -> Option<Point> {
        let center = |x: f64| x % CELL == CELL * 0.5;
        if !center(goal.0) || !center(goal.1) || distance(here, goal) > 96_000. {
            self.history = [None; 3];
            return None;
        }
        let current = Waypoint { actor, tick, goal };
        let [first, second, last] = self.history;
        if let Some(p) = last {
            let d = distance(here, goal) * distance(here, p.goal);
            let dot =
                (goal.0 - here.0) * (p.goal.0 - here.0) + (goal.1 - here.1) * (p.goal.1 - here.1);
            if p.actor != actor || tick <= p.tick || tick - p.tick > 18 || d < 1. {
                self.history = [None, None, Some(current)];
                return None;
            }
            if p.goal == goal || dot >= 0.45 * d {
                self.history[2] = Some(current);
                return None;
            }
            if dot > -0.90 * d {
                self.history = [None, None, Some(current)];
                return None;
            }
        }
        self.history = [second, last, Some(current)];
        let (a, b, c) = (first?, second?, last?);
        if tick - a.tick > 30
            || a.goal != c.goal
            || b.goal != goal
            || !(8_000.0..=80_000.0).contains(&distance(here, c.goal))
        {
            return None;
        }
        // Carry the last safe heading for one decision only.
        self.history = [None; 3];
        Some(c.goal)
    }
    // With no charge, the host can alternate a moving retreat point and a
    // fixed attack waypoint. Wait for four matching orders, then take one
    // short step away from the pressure rather than re-entering melee.
    fn critical_step(
        &mut self,
        actor: EntityKey,
        tick: usize,
        here: Point,
        goal: Point,
    ) -> Option<Point> {
        // The next AI request can still be the other half of the same pair.
        // Continue only this escape, for at most half a second from detection.
        // Do not refresh the deadline when repeating a safe step.
        if let Some(mut e) = self.exiting.take() {
            if e.start.actor == actor
                && tick > e.last
                && tick - e.last <= 9
                && tick.saturating_sub(e.start.tick) <= 30
                && (goal == e.start.goal || distance(goal, e.near) <= 3_000.)
                && distance(here, e.near) <= 42_000.
            {
                e.last = tick;
                self.exiting = Some(e);
                return Some(point_on_ray(here, e.direction, 12_000.));
            }
        }
        let [a, b, c] = self.critical;
        self.critical = [b, c, Some(Waypoint { actor, tick, goal })];
        let (a, b, c) = (a?, b?, c?);
        let center = |n: f64| n % CELL == CELL * 0.5;
        if a.actor != actor
            || b.actor != actor
            || c.actor != actor
            || !(a.tick < b.tick && b.tick < c.tick && c.tick < tick)
            || tick - a.tick > 24
            || !center(goal.0)
            || !center(goal.1)
            || b.goal != goal
            || (center(c.goal.0) && center(c.goal.1))
            || distance(a.goal, c.goal) > 2_000.
            || distance(c.goal, here) > 10_000.
        {
            return None;
        }
        let r = distance(here, goal);
        if !(20_000. ..=55_000.).contains(&r) {
            return None;
        }
        let direction = ((here.0 - goal.0) / r, (here.1 - goal.1) / r);
        self.exiting = Some(ExitStep {
            start: Waypoint { actor, tick, goal },
            near: c.goal,
            direction,
            last: tick,
        });
        self.critical = [None; 3];
        Some(point_on_ray(here, direction, 12_000.))
    }

    // Ticks between actual movement decisions can carry no new command.
    // Leave the time limits in critical_step in force across those gaps.
    pub(super) fn observe_order(&mut self, order: Option<InputV1>) {
        if order.is_some_and(|i| i.kind != InputKindV1::Skill2.code()) {
            self.rejected = None;
        }
        if order.is_some_and(|input| stock_move_goal(input).is_none()) {
            self.exiting = None;
            self.critical = [None; 3];
        }
    }
    pub(super) fn settle(
        &mut self,
        ctx: &mut StableAiContext<'_>,
        step: Point,
        exit: Option<Point>,
    ) -> Option<InputV1> {
        let pid = ctx.player_id();
        let next = {
            let sim = ctx.sim()?;
            let e = sim.get_player(pid)?.champion()?;
            let (hp, max) = e.hp();
            if e.stat().stack != 0 || !e.is_alive() || !e.cooldown(SkillSlotV1::Skill2)?.unlocked {
                *self = Self::default();
                return None;
            }
            if fanny_flight::blocked(&sim, e.id()) {
                *self = Self::default();
                return None;
            }
            let key = entity_key_ro(&sim, e.id());
            if fanny_flight::read(key).is_some() {
                *self = Self::default();
                return None;
            }
            let (x, y) = e.pos();
            let here = (x as f64, y as f64);
            self.remember(key, sim.tick(), step);
            let cautious = hp.saturating_mul(100) <= max.saturating_mul(40);
            let back = self
                .repeated_step(key, sim.tick(), here, step)
                .filter(|_| hp == max);
            let alternate = self.alternate(key, sim.tick(), here, step);
            let critical = if hp.saturating_mul(100) <= max.saturating_mul(20) {
                self.critical_step(key, sim.tick(), here, step)
            } else {
                self.critical = [None; 3];
                self.exiting = None;
                None
            };
            let next = critical.or(back).or(alternate)?;
            // Keep the evidence private to this decision until the safety tests pass.
            let mut pending = self.exiting.take();
            if back.is_none() && exit.is_some_and(|p| retreat_destination(here, step, p).is_some())
            {
                return None;
            }
            let all = units(&sim);
            let caster = all.iter().find(|u| u.id == e.id())?;
            let next = if let Some(escape) = pending.as_mut() {
                fanny_map::cable_mode(&sim)?;
                let grid = fanny_flight::cable_grid(&sim, None, &all);
                let (dest, dir) = escape_stride(&grid, here, escape.direction, |dest| {
                    if is_unsafe_tower_route(&all, caster, dest, 0.) {
                        return false;
                    }
                    let mut pressure = false;
                    for u in all.iter().filter(|u| {
                        u.alive
                            && u.team != caster.team
                            && (u.champion || u.tower)
                            && distance(here, u.pos) <= CABLE_RANGE
                            && is_unit_visible(&sim, caster.team, u)
                    }) {
                        let before = distance(here, u.pos);
                        let after = distance(dest, u.pos);
                        if after < before {
                            return false;
                        }
                        if distance(escape.start.goal, u.pos) + 8000. < before
                            && after > before + 4000.
                        {
                            pressure = true;
                        }
                    }
                    pressure
                })?;
                escape.direction = dir;
                dest
            } else {
                next
            };
            if critical.is_none()
                && cautious
                && !all.iter().any(|u| {
                    u.alive
                        && u.team != caster.team
                        && u.champion
                        && distance(here, u.pos) <= CABLE_RANGE
                        && is_unit_visible(&sim, caster.team, u)
                        && distance(next, u.pos) > distance(here, u.pos)
                        && distance(step, u.pos) < distance(here, u.pos)
                })
            {
                return None;
            }
            if critical.is_none() {
                let avoid = if back.is_some() { CABLE_RANGE } else { 60000. };
                if all.iter().any(|u| {
                    u.alive
                        && u.team != caster.team
                        && (distance(here, u.pos) <= avoid || distance(next, u.pos) <= avoid)
                        && is_unit_visible(&sim, caster.team, u)
                }) || is_unsafe_tower_route(&all, caster, next, 0.)
                {
                    return None;
                }
                fanny_map::cable_mode(&sim)?;
                let grid = fanny_flight::cable_grid(&sim, None, &all);
                if !fanny_flight::clear_step(&grid, here, next) {
                    return None;
                }
            }
            self.exiting = pending;
            InputV1::move_to(world_u64(next.0), world_u64(next.1))
        };
        if !ctx.is_valid_input(&next) {
            self.exiting = None;
            return None;
        }
        Some(next)
    }
}

// Only finish a short spacing step when the next native order would
// walk straight back into the same wave during basic attack recovery.
#[derive(Clone, Default)]
pub(super) struct LaneStep(Option<Waypoint>);

fn pit_turn(here: Point, goal: Point, prior: Point, pit: Point) -> bool {
    let r = distance(here, pit);
    let path = distance(prior, pit);
    let d = distance(here, goal);
    let remaining = distance(here, prior);
    if !(24_000.0..=42_000.0).contains(&r)
        || !(8_000.0..=18_000.0).contains(&distance(goal, pit))
        || !(8_000.0..=30_000.0).contains(&d)
        || !(8_000.0..=60_000.0).contains(&remaining)
        || path <= r
    {
        return false;
    }
    let dot = (goal.0 - here.0) * (prior.0 - here.0) + (goal.1 - here.1) * (prior.1 - here.1);
    dot < -0.94 * d * remaining
}
#[test]
fn fanny_critical_hp_step_back_into_the_pit_during_recovery() {
    let monster = (672000., 672000.);
    for (here, goal) in [
        ((647707., 690607.), (661025., 680406.)),
        ((649971., 692944.), (661814., 681684.)),
        ((650411., 693392.), (662014., 681895.)),
    ] {
        assert!(pit_turn(here, goal, (624000., 720000.), monster));
        assert!(!pit_turn(here, goal, (688000., 656000.), monster));
        assert!(!pit_turn(here, (624000., 720000.), goal, monster));
    }
}

fn spacing(here: Point, minion: Point, past: Point) -> Option<Point> {
    let r = distance(here, minion);
    if !(3_000.0..=13_000.0).contains(&r) || distance(minion, past) > 52_000.0 {
        return None;
    }
    let u = ((here.0 - minion.0) / r, (here.1 - minion.1) / r);
    let leg = distance(here, past);
    if leg < 17_000.0 - r || u.0 * (past.0 - here.0) + u.1 * (past.1 - here.1) < 0.94 * leg {
        return None;
    }
    Some(point_on_ray(minion, u, 17_000.0))
}

impl LaneStep {
    pub(super) fn after_plan(
        &mut self,
        ctx: &mut StableAiContext<'_>,
        goal: Point,
    ) -> Option<InputV1> {
        let pid = ctx.player_id();
        let previous = self.0.take();
        let place = {
            let sim = ctx.sim()?;
            let me = sim.get_player(pid)?.champion()?;
            let (x, y) = me.pos();
            let here = (x as f64, y as f64);
            let (hp, max) = me.hp();
            if !me.is_alive()
                || me.cooldown(SkillSlotV1::Attack)?.remaining == 0
                || !me.cooldown(SkillSlotV1::Skill2)?.unlocked
                || distance(here, goal) > 56_000.
                || fanny_flight::blocked(&sim, me.id())
            {
                return None;
            }
            let key = entity_key_ro(&sim, me.id());
            if fanny_flight::read(key).is_some() {
                return None;
            }
            let now = sim.tick();
            if goal.0 % CELL == CELL * 0.5 && goal.1 % CELL == CELL * 0.5 {
                self.0 = Some(Waypoint {
                    actor: key,
                    tick: now,
                    goal,
                });
                return None;
            }
            let p = previous?;
            if p.actor != key || !(1..=12).contains(&now.saturating_sub(p.tick)) {
                return None;
            }
            let critical = hp.saturating_mul(100) <= max.saturating_mul(20);
            let place = if critical {
                if !(0..sim.entity_count())
                    .filter_map(|i| sim.entity_at(i))
                    .any(|u| {
                        let (x, y) = u.pos();
                        matches!(u.kind(), Some(EntityKindV1::Epic | EntityKindV1::Serpen))
                            && u.is_alive()
                            && u.is_targetable()
                            && u.hp().0 < u.hp().1
                            && pit_turn(here, goal, p.goal, (x as f64, y as f64))
                            && sim.is_visible(me.team(), u.id())
                    })
                {
                    return None;
                }
                p.goal
            } else {
                if hp.saturating_mul(100) <= max.saturating_mul(40) {
                    return None;
                }
                let place = spacing(here, goal, p.goal)?;
                let hit = (0..sim.entity_count())
                    .filter_map(|i| sim.entity_at(i))
                    .any(|u| {
                        u.pos() == (goal.0 as u64, goal.1 as u64)
                            && u.team() != me.team()
                            && u.kind() == Some(EntityKindV1::Minion)
                            && u.is_alive()
                            && u.is_targetable()
                            && u.hp().0 < u.hp().1
                            && sim.is_visible(me.team(), u.id())
                    });
                if !hit {
                    return None;
                }
                place
            };
            let all = units(&sim);
            let caster = all.iter().find(|x| x.id == me.id())?;
            if all.iter().any(|a| {
                a.champion
                    && a.alive
                    && a.team != caster.team
                    && distance(a.pos, here) <= CABLE_RANGE
                    && (!critical || distance(a.pos, place) < distance(a.pos, here))
                    && is_unit_visible(&sim, caster.team, a)
            }) || is_unsafe_tower_route(&all, caster, place, 0.)
            {
                return None;
            }
            fanny_map::cable_mode(&sim)?;
            if !fanny_flight::clear_step(&fanny_flight::cable_grid(&sim, None, &all), here, place) {
                return None;
            }
            place
        };
        if ctx.run_away_without_skill_input().and_then(stock_move_goal) == Some(goal) {
            return None;
        }
        let next = InputV1::move_to(world_u64(place.0), world_u64(place.1));
        ctx.is_valid_input(&next).then_some(next)
    }
}

#[test]
fn fanny_two_observed_minion_reversals_hold_melee_reach() {
    for (here, mob, prior) in [
        ((829436., 859512.), (834857., 850859.), (816000., 880000.)),
        ((867668., 815884.), (864388., 807332.), (880000., 848000.)),
    ] {
        let next = spacing(here, mob, prior).unwrap();
        assert!((distance(next, mob) - 17000.).abs() < 1.);
        assert!(distance(next, prior) < distance(here, prior));
        assert!(fanny_flight::clear_step(
            &Grid::builtin(GameModeKindV1::Moba),
            here,
            next
        ));
        assert!(spacing(mob, mob, prior).is_none());
        assert!(spacing(here, mob, mob).is_none());
        assert!(spacing(next, mob, prior).is_none());
    }
}

// ABI 13 exposes the host's return order, but no recall-progress field.
// Infer a committed channel only from repeated stationary return decisions.
// Any displacement, damage, changed intent or long gap invalidates the sample.
#[derive(Clone, Copy)]
struct Recall {
    actor: EntityKey,
    origin: (u64, u64),
    hp: usize,
    start: usize,
    last: usize,
    count: usize,
}

#[derive(Clone, Default)]
pub(super) struct RecallWatch(Option<Recall>);
impl RecallWatch {
    pub(super) fn preserve(
        &mut self,
        ctx: &mut StableAiContext<'_>,
        input: Option<InputV1>,
    ) -> Option<InputV1> {
        if input.is_none() {
            return None;
        }
        let old = self.0.take();
        let order = input?;
        let home = InputV1::return_home();
        let returning = home.kind == order.kind;
        let cable = order.kind == InputKindV1::Skill2.code()
            && order.target.kind == InputTargetKindV1::Pos.code();
        if !(returning || (cable && old.is_some())) {
            return None;
        }
        let pid = ctx.player_id();
        {
            let sim = ctx.sim()?;
            let e = sim.get_player(pid)?.champion()?;
            let tick = sim.tick();
            let actor = entity_key_ro(&sim, e.id());
            let origin = e.pos();
            let hp = e.hp().0;
            if !e.is_alive()
                || fanny_flight::blocked(&sim, e.id())
                || fanny_flight::read(actor).is_some()
            {
                return None;
            }
            let prev = old.filter(|p| {
                actor == p.actor
                    && p.origin == origin
                    && hp >= p.hp
                    && tick > p.last
                    && tick - p.last <= 24
                    && tick - p.start < 150
            });
            if returning {
                self.0 = Some(Recall {
                    actor,
                    origin,
                    hp,
                    start: prev.map_or(tick, |p| p.start),
                    last: tick,
                    count: prev.map_or(1, |p| p.count + 1),
                });
                return None;
            }
            let previous = prev?;
            let here = (origin.0 as f64, origin.1 as f64);
            let goal = (order.target.x as f64, order.target.y as f64);
            if distance(here, goal) <= CABLE_RANGE {
                return None;
            }
            if e.stat().stack == 0 || previous.count < 3 || tick - previous.start < 60 {
                self.0 = Some(previous);
                return None;
            }
            // Never suppress an escape, engage, or airborne redirect.
            if (0..sim.entity_count())
                .filter_map(|i| sim.entity_at(i))
                .any(|u| {
                    let (x, y) = u.pos();
                    u.team() != e.team()
                        && u.is_alive()
                        && u.is_champion()
                        && distance(here, (x as f64, y as f64)) <= CABLE_RANGE
                        && sim.is_visible(e.team(), u.id())
                })
            {
                return None;
            }
            self.0 = Some(previous);
        }
        if ctx.run_away_input() == Some(order) {
            self.0 = None;
            return None;
        }
        ctx.is_valid_input(&home).then_some(home)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fanny_recorded_66_turns_do_not_require_a_blanket_direction_lock() {
        assert!(fanny_flight::clear_step(
            &Grid::builtin(GameModeKindV1::Moba),
            (414721., 336733.),
            (432000., 336000.)
        ));
        let mut w = Footwork::default();
        let left = (368000., 336000.);
        let right = (432000., 336000.);
        for (t, x, y, goal) in [
            (15043, 407931., 338181., right),
            (15048, 413586., 337671., left),
            (15058, 402236., 337261., right),
        ] {
            assert!(w.alternate(actor(), t, (x, y), goal).is_none());
        }
        assert_eq!(
            w.alternate(actor(), 15069, (414721., 336733.), left),
            Some(right)
        );
        assert!(w
            .alternate(actor(), 15074, (420000., 336000.), left)
            .is_none());
    }

    #[test]
    fn fanny_100_short_attack_recovery_and_new_route_are_not_an_abab() {
        let mut w = Footwork::default();
        for (t, x, y, g) in [
            (34602, 622308., 76441., 592000.),
            (34614, 607032., 78229., 624000.),
            (34622, 617274., 78670., 592000.),
            (34626, 612154., 78938., 656000.),
        ] {
            assert!(w.alternate(actor(), t, (x, y), (g, 80000.)).is_none());
        }
    }

    fn actor() -> EntityKey {
        EntityKey {
            scope: SimScope::default(),
            entity_id: 19,
            copy: 1,
        }
    }
    #[test]
    fn fanny_completed_waypoint_is_not_revived_during_an_empty_cable_approach() {
        let mut bank = Footwork::default();
        let goal = (368000., 624000.);
        let aim = (176000., 592000.);
        bank.remember(actor(), 22041, goal);
        bank.retire_arrived(actor(), (371000., 624000.));
        let here = (353000., 624000.);
        assert_eq!(bank.ground_goal(actor(), 22069, here, aim, |_|true), aim);
        bank.remember(actor(), 22070, goal);
        assert_eq!(bank.ground_goal(actor(), 22073, here, aim, |_|true), goal);
    }

    #[test]
    fn fanny_alternating_projected_aims_preserve_recent_stock_movement() {
        let mut bank=Footwork::default();
        let origin=(433449.,600084.);
        let route=(464000.,720000.);
        bank.remember(actor(), 13557, route);
        let a=(444893.,959999.);
        let b=(211855.,959999.);
        assert_eq!(bank.ground_goal(actor(),13565,origin,a,|_|true),route);
        assert_eq!(bank.ground_goal(actor(),13601,origin,a,|_|true),a);
        assert_eq!(bank.ground_goal(actor(),13605,origin,b,|_|true),a);
        assert_eq!(bank.ground_goal(actor(),13609,origin,b,|_|false),b);
        bank.observe_order(Some(InputV1::move_to(320000,640000)));
        assert_eq!(bank.ground_goal(actor(),13613,origin,a,|_|true),a);
        assert_eq!(bank.ground_goal(actor(),13651,origin,b,|_|true),b);
    }

    #[test]
    fn fanny_low_health_turn_can_follow_the_open_side_of_a_wall() {
        let map = Grid::builtin(GameModeKindV1::Moba);
        let here = (710467., 93536.);
        let blocked = (699057.7871485967, 97254.85225726632);
        let axis = ((blocked.0 - here.0) / 12000., (blocked.1 - here.1) / 12000.);
        let enemy = (800679., 94350.);
        assert!(!fanny_flight::clear_step(&map, here, blocked));
        let away = |p| distance(p, enemy) > distance(here, enemy) + 4000.;
        let (dest, dir) = escape_stride(&map, here, axis, away).unwrap();
        assert!(away(dest) && fanny_flight::clear_step(&map, here, dest));
        assert!(dest.0 < here.0 && dest.1 < here.1);
        let next = point_on_ray(here, dir, 6. * 1299.);
        assert!(escape_stride(&map, next, dir, away).is_some());
        assert!(escape_stride(&map, here, axis, |_| false).is_none());
        assert!(escape_stride(
            &Grid::from_rows(&["###", "###", "###"]),
            (48000., 48000.),
            axis,
            |_| true
        )
        .is_none());
    }

    #[test]
    fn fanny_empty_think_ticks_do_not_cancel_critical_walk_history() {
        let mut w = Footwork::default();
        let step = (752000., 80000.);
        let here = (716642., 91525.);
        for tick in 35093..35108 {
            let pos = match tick {
                35093 => Some((716547, 91272)),
                35099 => Some((752000, 80000)),
                35103 => Some((716642, 91525)),
                _ => None,
            };
            let input = pos.map(|(x, y)| InputV1::move_to(x, y));
            w.observe_order(input);
            if let Some(goal) = input.and_then(stock_move_goal) {
                assert!(w.critical_step(actor(), tick, here, goal).is_none());
            }
        }
        let mut interrupted = w.clone();
        interrupted.observe_order(Some(InputV1::return_home()));
        assert!(interrupted
            .critical_step(actor(), 35108, here, step)
            .is_none());
        let mut expired = w.clone();
        expired.observe_order(None);
        assert!(expired.critical_step(actor(), 35118, here, step).is_none());
        let next = w.critical_step(actor(), 35108, here, step).unwrap();
        assert!(distance(next, step) > distance(here, step));
        w.observe_order(None);
        assert!(w.critical_step(actor(), 35113, next, here).is_some());
        w.observe_order(Some(InputV1::return_home()));
        assert!(w.critical_step(actor(), 35119, next, step).is_none());
    }

    #[test]
    fn fanny_critical_escape_cannot_be_reopened_by_the_other_waypoint() {
        let mut w = Footwork::default();
        let mut here = (717000., 92000.);
        let step = (752000., 80000.);
        for (tick, goal) in [
            (35093, (716547., 91272.)),
            (35099, step),
            (35103, (716642., 91525.)),
        ] {
            assert!(w.critical_step(actor(), tick, here, goal).is_none());
        }
        for (tick, goal) in [
            (35108, step),
            (35113, step),
            (35119, step),
            (35125, (716792., 91922.)),
            (35130, (716792., 91921.)),
            (35135, step),
        ] {
            let next = w.critical_step(actor(), tick, here, goal).unwrap();
            assert!(distance(next, step) > distance(here, step));
            let mut other = w.clone();
            assert!(other
                .critical_step(actor(), tick + 1, here, (688000., 144000.))
                .is_none());
            here.0 -= 5000.;
        }
        assert!(w.critical_step(actor(), 35141, here, step).is_none());
    }

    #[test]
    fn fanny_repeated_critical_walk_at_the_enemy_base_keeps_one_safe_step() {
        let mut w = Footwork::default();
        let here = (717000., 92000.);
        let step = (752000., 80000.);
        for (tick, goal) in [
            (35093, (716547., 91272.)),
            (35099, step),
            (35103, (716642., 91525.)),
        ] {
            assert!(w.critical_step(actor(), tick, here, goal).is_none());
        }
        let mut other = w.clone();
        assert!(other
            .critical_step(actor(), 35108, here, (752000., 112000.))
            .is_none());
        assert!(other.critical_step(actor(), 35155, here, step).is_none());
        let next = w.critical_step(actor(), 35108, here, step).unwrap();
        assert!((distance(here, next) - 12_000.).abs() < 2.);
        assert!(distance(next, step) > distance(here, step));
    }

    #[test]
    fn fanny_empty_bank_preserves_observed_escape_but_never_an_old_or_sideways_order() {
        let mut w = Footwork::default();
        let step = (688000., 816000.);
        let here = (666157., 816059.);
        let hostile = (584632., 755281.);
        w.remember(actor(), 9093, step);
        assert_eq!(w.recent_exit(actor(), 9097, here, hostile), Some(step));
        assert_eq!(w.recent_exit(actor(), 9101, here, hostile), Some(step));
        assert_eq!(w.recent_exit(actor(), 9114, here, hostile), None);
        assert_eq!(
            w.recent_exit(EntityKey { copy: 2, ..actor() }, 9097, here, hostile),
            None
        );
        assert_eq!(w.recent_exit(actor(), 9097, here, (669000., 730000.)), None);
        assert_eq!(w.recent_exit(actor(), 9097, step, hostile), None);
        assert_eq!(w.recent_exit(actor(), 9097, here, (650000., 816059.)), None);
        assert!(fanny_flight::clear_step(
            &Grid::builtin(GameModeKindV1::Moba),
            here,
            step
        ));
        w.remember(actor(), 38673, (176000., 368000.));
        assert_eq!(
            w.recent_exit(actor(), 38677, (206194., 344141.), (288000., 288000.)),
            Some((176000., 368000.))
        );
    }

    #[test]
    fn fanny_distant_empty_bank_chase_does_not_cancel_a_repeated_walk() {
        let mut w = Footwork::default();
        let goal = (111000., 784000.);
        let here = (138273., 766211.);
        let target = (262946., 677473.);
        w.remember(actor(), 52820, goal);
        assert!(!w.distant_reversal(actor(), 52824, here, target));
        w.remember(actor(), 52828, goal);
        assert!(w.distant_reversal(actor(), 52832, here, target));
        assert!(w.distant_reversal(actor(), 52836, (143069., 764407.), (262020., 681219.)));
        assert!(!w.distant_reversal(actor(), 52840, here, target));
        assert!(!w.distant_reversal(actor(), 52832, here, (203000., 734000.)));
        assert!(!w.distant_reversal(actor(), 52832, here, (138000., 636000.)));
        assert!(!w.distant_reversal(EntityKey { copy: 4, ..actor() }, 52832, here, target));
        w.remember(actor(), 52836, (144000., 752000.));
        assert!(!w.distant_reversal(actor(), 52839, here, target));
    }
    const A: Point = (80000., 880000.);
    const B: Point = (48000., 912000.);
    const C: Point = (255936., 713852.);
    fn lead() -> Footwork {
        let mut w = Footwork::default();
        w.travel(actor(), 22694, C);
        assert!(w.repeated_step(actor(), 22698, A, B).is_none());
        w.travel(actor(), 22702, C);
        assert!(w
            .repeated_step(actor(), 22706, (73456., 886544.), A)
            .is_none());
        w.travel(actor(), 22710, C);
        w
    }
    #[test]
    fn fanny_repeated_outbound_step_leaves_the_same_cell_only_after_a_complete_cycle() {
        assert!(fanny_flight::clear_step(
            &Grid::builtin(GameModeKindV1::Moba),
            A,
            (112000., 848000.)
        ));
        let mut w = lead();
        assert_eq!(
            w.repeated_step(actor(), 22714, A, B),
            Some((112000., 848000.))
        );
        assert!(w.repeated_step(actor(), 22715, A, B).is_none());
    }
    #[test]
    fn fanny_new_actor_direction_and_expired_route_do_not_carry_over() {
        assert!(lead()
            .repeated_step(EntityKey { copy: 2, ..actor() }, 22714, A, B)
            .is_none());
        assert!(lead()
            .repeated_step(actor(), 22714, A, (80000., 848000.))
            .is_none());
        assert!(lead().repeated_step(actor(), 22719, A, B).is_none());
        let mut w = lead();
        w.travel(actor(), 22711, (10000., 30000.));
        assert!(w.repeated_step(actor(), 22714, A, B).is_none());
    }
}
