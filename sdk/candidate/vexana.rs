use crate::{
    audio, distance, entity_key, entity_key_ro, fanny_flight, sun, units, EntityKey, Grid,
};
use mod_api_stable::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};

type Point = (f64, f64);
const GUARD: &str = "mlbb_vexana_guard";
const MARK_TICKS: usize = 300;
const CLAW_RANGE: f64 = 75_000.0;
const CLAW_SPEED: f64 = 5_000.0;
const CLAW_RADIUS: f64 = 4_000.0;
const GUARD_LIFE: usize = 600;
const GUARD_CAST_RANGE: f64 = 70_000.0;
const GUARD_LANDING_RADIUS: f64 = 25_000.0;
const GUARD_AGGRO: f64 = 35_000.0;
const GUARD_LEASH: f64 = GUARD_CAST_RANGE + GUARD_LANDING_RADIUS;
const GUARD_FOLLOW_DISTANCE: f64 = 10_000.0;
const GUARD_FOLLOW_STEP: f64 = 750.0;
const GUARD_CHASE_STEP: f64 = 1_100.0;
const GUARD_ROUTE_STEP: f64 = 8_000.0;
const GUARD_ROUTE_BUDGET: i8 = 7;
const GUARD_REACH: f64 = 14_000.0;
const GUARD_SPLASH: f64 = 13_000.0;
const GUARD_SWING: usize = 72;
const GUARD_CONTACT: usize = 8;

#[derive(Clone)]
struct Mark {
    expires: usize,
    power: usize,
    last_pos: Point,
}

struct Claw {
    origin: Point,
    heading: Point,
    traveled: f64,
    power: usize,
    hit: BTreeSet<usize>,
}

struct Bloom {
    center: Point,
    at: usize,
    power: usize,
    pushed: usize,
}

struct Guard {
    id: usize,
    spawned: usize,
    at: Point,
    power: usize,
    next: usize,
    impact: Option<(usize, usize)>,
    present: bool,
    detour: Option<GuardDetour>,
    retry_detour: usize,
}

#[derive(Default)]
struct State {
    marks: BTreeMap<usize, Mark>,
    claw: Option<Claw>,
    bloom: Option<Bloom>,
    guard: Option<Guard>,
    grid: Option<Arc<Grid>>,
    update: Option<usize>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
// Kill callbacks can reenter while a native hit is updating its local State.
// Keep credited receipts separate so the outer update can consume them safely.
static DEATH_RECEIPTS: LazyLock<Mutex<HashMap<EntityKey, BTreeSet<(usize, usize)>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn take(key: EntityKey) -> State {
    STATES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&key)
        .unwrap_or_default()
}

fn save(sim: &StableSim<'_>, key: EntityKey, state: State) {
    if !sim.is_end()
        && (state.guard.is_some()
            || state.claw.is_some()
            || state.bloom.is_some()
            || !state.marks.is_empty())
    {
        STATES
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, state);
    }
}

fn pos(sim: &StableSim<'_>, id: usize) -> Option<Point> {
    sim.get_entity(id).map(|entity| {
        let (x, y) = entity.pos();
        (x as f64, y as f64)
    })
}

fn point(p: Point) -> InputTargetV1 {
    InputTargetV1::pos(crate::world_u64(p.0), crate::world_u64(p.1))
}

fn input_point(sim: &StableSim<'_>, input: InputTargetV1) -> Option<Point> {
    match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Pos => Some((input.x as f64, input.y as f64)),
        InputTargetKindV1::Target => pos(sim, input.target_id),
        _ => None,
    }
}

fn kind(sim: &StableSim<'_>, owner: usize, id: usize) -> Option<EntityKindV1> {
    let src = sim.get_entity(owner)?;
    let dst = sim.get_entity(id)?;
    (src.team() != dst.team() && dst.is_alive() && dst.is_targetable())
        .then(|| dst.kind())
        .flatten()
}

fn curse_carrier(kind: EntityKindV1) -> bool {
    matches!(
        kind,
        EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle
    )
}

fn spell_target(kind: EntityKindV1) -> bool {
    !matches!(kind, EntityKindV1::Tower | EntityKindV1::Nexus)
}

fn guard_target(kind: EntityKindV1) -> bool {
    curse_carrier(kind)
        || matches!(
            kind,
            EntityKindV1::Epic | EntityKindV1::Serpen | EntityKindV1::Summon
        )
}

fn aoe(sim: &StableSim<'_>, owner: usize, p: Point, reach: f64) -> Vec<usize> {
    let mut ids: Vec<_> = (0..sim.entity_count())
        .filter_map(|i| {
            let e = sim.entity_at(i)?;
            let at = e.pos();
            (kind(sim, owner, e.id()).is_some_and(spell_target)
                && crate::domain::allow(sim,owner,e.id(),"vexana_area")
                && distance((at.0 as f64, at.1 as f64), p) <= reach + e.radius() as f64)
                .then_some(e.id())
        })
        .collect();
    ids.sort_unstable();
    ids
}

fn fx(sim: &mut StableSim<'_>, owner: usize, name: &str, input: InputTargetV1) {
    sim.play_view_effect(name, owner, &input, 0, 0, 0);
}

fn mark_name(key: EntityKey) -> String {
    format!("mlbb_vexana_curse_{}", key.copy)
}

fn magic(
    sim: &mut StableSim<'_>,
    key: EntityKey,
    state: &mut State,
    target: usize,
    damage: usize,
    power: usize,
    physical: bool,
) {
    let Some(target_kind) = kind(sim, key.entity_id, target) else {
        return;
    };
    if curse_carrier(target_kind) {
        let name = mark_name(key);
        state.marks.insert(
            target,
            Mark {
                expires: sim.tick() + MARK_TICKS,
                power,
                last_pos: pos(sim, target).unwrap_or_default(),
            },
        );
        sim.entity_remove_buff(target, &name);
        sim.add_buff(target, &BuffV1::timed(&name, MARK_TICKS));
        sim.entity_remove_buff(target, "mlbb_vexana_curse_visual");
        sim.add_buff(
            target,
            &BuffV1::timed("mlbb_vexana_curse_visual", MARK_TICKS),
        );
    }
    let (damage_type, attack_type) = if physical {
        (DamageTypeV1::Ad, AttackTypeV1::BaseAttack)
    } else {
        (DamageTypeV1::Ap, AttackTypeV1::Skill)
    };
    sim.checked_deal_damage_typed(key.entity_id, target, damage, damage_type, attack_type);
}

fn curse_tick(sim: &mut StableSim<'_>, key: EntityKey, state: &mut State) {
    let name = mark_name(key);
    // Consume marks before dealing any burst damage. Follow-on deaths are
    // processed on subsequent ticks. Disappearance alone proves no kill.
    let now = sim.tick();
    let receipts = DEATH_RECEIPTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&key)
        .unwrap_or_default();
    let mut bursts = Vec::new();
    state.marks.retain(|&id, mark| {
        if now >= mark.expires {
            return false;
        }
        match sim.get_entity(id) {
            Some(entity) if crate::has_named_buff(sim, id, &name) => {
                if !entity.is_alive() {
                    bursts.push((pos(sim, id).unwrap_or(mark.last_pos), mark.power));
                    return false;
                }
                mark.last_pos = pos(sim, id).unwrap_or(mark.last_pos);
                true
            }
            // The host may already have removed the victim. Accept that only
            // with an actual recent kill receipt credited to this owner.
            None if receipts.contains(&(id, now))
                || receipts.contains(&(id, now.saturating_sub(1))) =>
            {
                bursts.push((mark.last_pos, mark.power));
                false
            }
            _ => false,
        }
    });
    for (p, power) in bursts {
        fx(sim, key.entity_id, "vexana_curse_burst", point(p));
        for victim in aoe(sim, key.entity_id, p, 17_000.0) {
            sim.checked_deal_damage_typed(
                key.entity_id,
                victim,
                35 + power * 30 / 100,
                DamageTypeV1::Ap,
                AttackTypeV1::Skill,
            );
        }
    }
}

fn heading(from: Point, to: Point) -> Option<Point> {
    let len = distance(from, to);
    (len > 1.0).then_some(((to.0 - from.0) / len, (to.1 - from.1) / len))
}

fn along(origin: Point, heading: Point, length: f64) -> Point {
    (origin.0 + heading.0 * length, origin.1 + heading.1 * length)
}

fn contact(from: Point, direction: Point, length: f64, at: Point, radius: f64) -> Option<f64> {
    let dx = at.0 - from.0;
    let dy = at.1 - from.1;
    let forward = dx * direction.0 + dy * direction.1;
    let across = dx * direction.1 - dy * direction.0;
    let inside = radius * radius - across * across;
    if inside < 0.0 {
        return None;
    }
    let near = forward - inside.sqrt();
    let far = forward + inside.sqrt();
    (far >= 0.0 && near <= length).then_some(near.max(0.0))
}

fn claw_tick(sim: &mut StableSim<'_>, key: EntityKey, state: &mut State, mut claw: Claw) {
    let start = along(claw.origin, claw.heading, claw.traveled);
    let end = (claw.traveled + CLAW_SPEED).min(CLAW_RANGE);
    let mut hits: Vec<_> = (0..sim.entity_count())
        .filter_map(|i| {
            let e = sim.entity_at(i)?;
            if claw.hit.contains(&e.id())
                || !kind(sim, key.entity_id, e.id()).is_some_and(spell_target)
            {
                return None;
            }
            let gap = contact(
                start,
                claw.heading,
                end - claw.traveled,
                pos(sim, e.id())?,
                CLAW_RADIUS + e.radius() as f64,
            )?;
            Some((gap, e.id(), e.is_champion()))
        })
        .collect();
    hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.2.cmp(&a.2)).then(a.1.cmp(&b.1)));
    for (gap, id, champion) in hits {
        claw.hit.insert(id);
        magic(
            sim,
            key,
            state,
            id,
            55 + claw.power * 35 / 100,
            claw.power,
            false,
        );
        if champion {
            let at = along(start, claw.heading, gap);
            let mut push = CcV1::of_kind(CcKindV1::ForceMove, 8);
            push.dx = (claw.heading.0 * 7_200.0).round() as i64;
            push.dy = (claw.heading.1 * 7_200.0).round() as i64;
            push.speed = 900;
            sim.checked_apply_cc(key.entity_id, id, &push);
            state.bloom = Some(Bloom {
                center: at,
                at: sim.tick() + 12,
                power: claw.power,
                pushed: id,
            });
            return;
        }
    }
    claw.traveled = end;
    if end < CLAW_RANGE {
        let angle = claw.heading.1.atan2(claw.heading.0);
        let direction = ((angle / std::f64::consts::FRAC_PI_4).round() as i32).rem_euclid(8);
        let name = format!("vexana_claw_{direction}");
        fx(
            sim,
            key.entity_id,
            &name,
            point(along(claw.origin, claw.heading, end)),
        );
        state.claw = Some(claw);
    }
}

fn bloom(sim: &mut StableSim<'_>, key: EntityKey, state: &mut State, event: Bloom) {
    fx(sim, key.entity_id, "vexana_claw_burst", point(event.center));
    let targets = aoe(sim, key.entity_id, event.center, 19_000.0);
    for id in &targets {
        magic(
            sim,
            key,
            state,
            *id,
            40 + event.power * 25 / 100,
            event.power,
            false,
        );
    }
    // The first hero retains the fear after the short push even if moved
    // outside the bloom. Other heroes are affected only at the bloom point.
    let mut fears = targets;
    if !fears.contains(&event.pushed) {
        fears.push(event.pushed);
    }
    for id in fears {
        if kind(sim, key.entity_id, id) == Some(EntityKindV1::Champion) {
            let mut fear = CcV1::of_kind(CcKindV1::Fear, 39);
            if let Some((x, y)) = pos(sim, id) {
                fear.dx = (x - event.center.0).round() as i64;
                fear.dy = (y - event.center.1).round() as i64;
            }
            sim.checked_apply_cc(key.entity_id, id, &fear);
        }
    }
}

fn grid(sim: &StableSim<'_>, state: &mut State) -> Arc<Grid> {
    Arc::clone(
        state
            .grid
            .get_or_insert_with(|| Arc::new(fanny_flight::grid(sim, None, &units(sim)))),
    )
}

fn is_guard(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id)
        .is_some_and(|e| e.name().as_deref() == Some(GUARD))
}

fn remove_guard(sim: &mut StableSim<'_>, state: &mut State) {
    if let Some(guard) = state.guard.take().filter(|guard| is_guard(sim, guard.id)) {
        sim.entity_set_hp(guard.id, 0);
    }
}

fn spawn_guard(
    sim: &mut StableSim<'_>,
    key: EntityKey,
    state: &mut State,
    to: Point,
    power: usize,
) {
    if !crate::domain::can_summon(sim,key.entity_id){return;}
    let owner = key.entity_id;
    let Some(origin) = pos(sim, owner) else {
        return;
    };
    let grid = grid(sim, state);
    if !sun::clear(&grid, to) || distance(origin, to) > GUARD_CAST_RANGE {
        return;
    }
    let Some(caster) = sim.get_entity(owner) else {
        return;
    };
    let team = caster.team();
    let mut stat = caster.stat();
    stat.hp = (stat.hp / 2).max(1);
    stat.hp_regen = 0;
    stat.attack = 0;
    stat.crit_chance = 0;
    stat.move_speed = 0;
    let attack = UnitAttackV1 {
        attack_ratio: 0,
        attack: 0,
        range: 0,
        cooltime: 360_000,
        duration: 360_000,
        start_timing: 359_999,
        ..UnitAttackV1::default()
    };
    let at = point(to);
    let Some(id) = sim.spawn_unit(
        GUARD,
        owner,
        team,
        at.x,
        at.y,
        GUARD_LIFE as u64,
        &stat,
        &attack,
    ) else {
        return;
    };
    remove_guard(sim, state);
    state.guard = Some(Guard {
        id,
        spawned: sim.tick(),
        at: to,
        power,
        next: sim.tick() + 18,
        impact: None,
        present: false,
        detour: None,
        retry_detour: 0,
    });
    for victim in aoe(sim, owner, to, GUARD_LANDING_RADIUS) {
        let champion = kind(sim, owner, victim) == Some(EntityKindV1::Champion);
        magic(
            sim,
            key,
            state,
            victim,
            100 + power * 55 / 100,
            power,
            false,
        );
        if champion
            && sim
                .get_entity(victim)
                .is_some_and(|entity| entity.is_alive())
        {
            sim.checked_apply_cc(key.entity_id, victim, &CcV1::of_kind(CcKindV1::Airborne, 36));
        }
    }
}

#[derive(Clone, Copy)]
struct GuardTarget {
    id: usize,
    at: Point,
    kind: EntityKindV1,
    radius: f64,
}

impl GuardTarget {
    fn visible(sim: &StableSim<'_>, team: usize, entity: StableEntity<'_, '_>) -> Option<Self> {
        let kind = entity.kind()?;
        let id = entity.id();
        if entity.team() == team
            || !guard_target(kind)
            || !entity.is_alive()
            || !entity.is_targetable()
            || !sim.is_visible(team, id)
        {
            return None;
        }
        let (x, y) = entity.pos();
        Some(Self {
            id,
            at: (x as f64, y as f64),
            kind,
            radius: entity.radius() as f64,
        })
    }

    fn within_leash(self, owner: Point) -> bool {
        distance(owner, self.at) <= GUARD_LEASH + self.radius
    }

    fn can_hit(self, grid: &Grid, from: Point) -> bool {
        let reach = distance(from, self.at);
        if reach > GUARD_REACH + self.radius {
            return false;
        }
        // A sword needs a clear line, not space to walk through the victim.
        let samples = (reach / 1_000.0).ceil().max(1.0) as usize;
        (1..=samples).all(|i| {
            let k = i as f64 / samples as f64;
            !grid.solid(
                from.0 + (self.at.0 - from.0) * k,
                from.1 + (self.at.1 - from.1) * k,
            )
        })
    }
}

fn guard_targets(
    sim: &StableSim<'_>,
    team: usize,
    owner: Point,
    guard: &Guard,
) -> Vec<GuardTarget> {
    let from = guard.at;
    let mut targets: Vec<_> = (0..sim.entity_count())
        .filter_map(|i| GuardTarget::visible(sim, team, sim.entity_at(i)?))
        .filter(|target| {
            if !crate::domain::allow(sim,guard.id,target.id,"guard_aim"){return false;}
            let en_route = guard.detour.as_ref().is_some_and(|detour| {
                detour.target == Some(target.id)
                    && distance(detour.destination, target.at) <= GUARD_ROUTE_STEP
            });
            target.within_leash(owner)
                && (distance(from, target.at) <= GUARD_AGGRO + target.radius || en_route)
        })
        .collect();
    targets.sort_unstable_by(|a, b| {
        (a.kind != EntityKindV1::Champion)
            .cmp(&(b.kind != EntityKindV1::Champion))
            .then_with(|| distance(from, a.at).total_cmp(&distance(from, b.at)))
            .then(a.id.cmp(&b.id))
    });
    targets
}

fn guard_step(grid: &Grid, owner: Point, from: Point, to: Point, speed: f64) -> Option<Point> {
    let step = sun::approach(grid, from, to, speed);
    let tether = distance(owner, step);
    (distance(from, step) > 1.0 && (tether <= GUARD_LEASH || tether < distance(owner, from)))
        .then_some(step)
}

// Search only if a direct step fails. Use a small local lattice, no diagonal
// wall cuts, and a safe tile from which the Guard can actually swing.
fn guard_detour(
    grid: &Grid,
    owner: Point,
    from: Point,
    to: Point,
    target: Option<GuardTarget>,
) -> Option<VecDeque<Point>> {
    let origin = (0_i8, 0_i8);
    let locate = |(x, y)| {
        (
            from.0 + f64::from(x) * GUARD_ROUTE_STEP,
            from.1 + f64::from(y) * GUARD_ROUTE_STEP,
        )
    };
    let mut came_from = BTreeMap::from([(origin, origin)]);
    let mut queue = VecDeque::from([origin]);
    while let Some((x, y)) = queue.pop_front() {
        let here = locate((x, y));
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let tile = (x + dx, y + dy);
            if tile.0.abs() + tile.1.abs() > GUARD_ROUTE_BUDGET || came_from.contains_key(&tile) {
                continue;
            }
            let next = locate(tile);
            if guard_step(grid, owner, here, next, GUARD_ROUTE_STEP)
                .is_none_or(|step| distance(step, next) >= 1.0)
            {
                continue;
            }
            came_from.insert(tile, (x, y));
            let arrived = target.map_or_else(
                || {
                    distance(next, to) <= GUARD_FOLLOW_DISTANCE
                        || (distance(next, to) + GUARD_ROUTE_STEP <= distance(from, to)
                            && guard_step(grid, owner, next, to, GUARD_ROUTE_STEP)
                                .is_some_and(|step| distance(next, step) >= GUARD_ROUTE_STEP - 1.0))
                },
                |target| target.can_hit(grid, next),
            );
            if arrived {
                let mut route = VecDeque::new();
                let mut cursor = tile;
                while cursor != origin {
                    route.push_front(locate(cursor));
                    cursor = came_from[&cursor];
                }
                return Some(route);
            }
            queue.push_back(tile);
        }
    }
    None
}

struct GuardDetour {
    target: Option<usize>,
    destination: Point,
    route: VecDeque<Point>,
}

fn guard_walk(
    guard: &mut Guard,
    grid: &Grid,
    owner: Point,
    to: Point,
    target: Option<GuardTarget>,
    now: usize,
) -> Option<Point> {
    let goal = target.map(|t| t.id);
    let speed = if goal.is_some() {
        GUARD_CHASE_STEP
    } else {
        GUARD_FOLLOW_STEP
    };
    if let Some(detour) = guard
        .detour
        .as_mut()
        .filter(|route| route.target == goal && distance(route.destination, to) <= GUARD_ROUTE_STEP)
    {
        while detour
            .route
            .front()
            .is_some_and(|&next| distance(guard.at, next) <= 1.0)
        {
            detour.route.pop_front();
        }
        if let Some(step) = detour
            .route
            .front()
            .and_then(|&waypoint| guard_step(grid, owner, guard.at, waypoint, speed))
        {
            return Some(step);
        }
    }
    if let Some(step) = guard_step(grid, owner, guard.at, to, speed) {
        guard.detour = None;
        return Some(step);
    }
    if now < guard.retry_detour {
        return None;
    }
    guard.retry_detour = now + 12;
    let route = guard_detour(grid, owner, guard.at, to, target)?;
    let waypoint = route[0];
    guard.detour = Some(GuardDetour {
        target: goal,
        destination: to,
        route,
    });
    guard_step(grid, owner, guard.at, waypoint, speed)
}

fn guard_splash(
    sim: &mut StableSim<'_>,
    key: EntityKey,
    state: &mut State,
    team: usize,
    guard: &Guard,
    target: GuardTarget,
) {
    for victim in aoe(sim, key.entity_id, target.at, GUARD_SPLASH) {
        let Some(e) = sim.get_entity(victim) else {
            continue;
        };
        let hp = e.hp().1;
        let Some(victim_info) = GuardTarget::visible(sim, team, e) else {
            continue;
        };
        let max_hp_part = hp * 15 / 1000;
        let capped = matches!(
            victim_info.kind,
            EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen
        );
        magic(
            sim,
            key,
            state,
            victim,
            32 + guard.power * 22 / 100
                + if capped {
                    max_hp_part.min(25)
                } else {
                    max_hp_part
                },
            guard.power,
            false,
        );
    }
}

fn update_guard(sim: &mut StableSim<'_>, key: EntityKey, state: &mut State, mut guard: Guard) {
    let now = sim.tick();
    let owner = key.entity_id;
    if !is_guard(sim, guard.id) {
        if !guard.present && now < guard.spawned + 3 {
            state.guard = Some(guard);
        }
        return;
    }
    if now >= guard.spawned + GUARD_LIFE || !sim.get_entity(owner).is_some_and(|e| e.is_alive()) {
        sim.entity_set_hp(guard.id, 0);
        return;
    }
    let Some(body) = sim.get_entity(guard.id).filter(|e| e.is_alive()) else {
        return;
    };
    if !crate::domain::allow(sim,owner,guard.id,"guard_owner") {
        guard.detour=None;
        guard.impact=None;
        state.guard=Some(guard);
        return;
    }
    let team = body.team();
    let owner_pos = pos(sim, owner).unwrap_or(guard.at);
    guard.at = pos(sim, guard.id).unwrap_or(guard.at);
    if !guard.present {
        guard.present = true;
        sun::animate(sim, guard.id, "spawn", 18);
    }

    let terrain = grid(sim, state);
    if let Some((at, id)) = guard.impact {
        if now >= at {
            guard.impact = None;
            if let Some(target) = sim
                .get_entity(id)
                .and_then(|e| GuardTarget::visible(sim, team, e))
                .filter(|t| crate::domain::summon(sim,owner,guard.id,t.id) && t.within_leash(owner_pos) && t.can_hit(&terrain, guard.at))
            {
                if distance(owner_pos, guard.at) <= GUARD_LEASH
                    && !sun::blocked(sim, guard.id, false)
                {
                    guard_splash(sim, key, state, team, &guard, target);
                }
            }
        }
    } else if now >= guard.spawned + 18 {
        let can_move = !sun::blocked(sim, guard.id, true);
        let mut step = None;
        let mut engaged = false;
        if distance(owner_pos, guard.at) <= GUARD_LEASH {
            for target in guard_targets(sim, team, owner_pos, &guard) {
                if target.can_hit(&terrain, guard.at) {
                    if now >= guard.next && !sun::blocked(sim, guard.id, false) {
                        let tag = if target.at.0 < guard.at.0 {
                            "attack_left"
                        } else {
                            "attack"
                        };
                        sun::animate(sim, guard.id, tag, 20);
                        guard.impact = Some((now + GUARD_CONTACT, target.id));
                        guard.next = now + GUARD_SWING;
                        guard.detour = None;
                    }
                    engaged = true;
                    break;
                }
                if can_move {
                    step = guard_walk(
                        &mut guard,
                        &terrain,
                        owner_pos,
                        target.at,
                        Some(target),
                        now,
                    );
                    if step.is_some() {
                        break;
                    }
                }
            }
        }
        if !engaged && can_move {
            if step.is_none() && distance(guard.at, owner_pos) > GUARD_FOLLOW_DISTANCE {
                step = guard_walk(&mut guard, &terrain, owner_pos, owner_pos, None, now);
            }
            if let Some(step) = step {
                let p = point(step);
                if sim.entity_set_pos(guard.id, p.x, p.y) && now % 12 == 0 {
                    let tag = if step.0 < guard.at.0 {
                        "run_left"
                    } else {
                        "run"
                    };
                    sun::animate(sim, guard.id, tag, 12);
                }
            }
        }
    }
    state.guard = Some(guard);
}

#[derive(Clone, Default)]
struct Passive;

impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        let key = entity_key(sim, owner);
        let mut previous = take(key);
        remove_guard(sim, &mut previous);
    }

    fn on_kill(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize, victim: usize) {
        let key = entity_key_ro(sim, owner);
        DEATH_RECEIPTS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(key)
            .or_default()
            .insert((victim, sim.tick()));
    }

    fn on_unit_kill(
        &mut self,
        sim: &mut StableSim<'_>,
        player: usize,
        owner: usize,
        victim: usize,
    ) {
        self.on_kill(sim, player, owner, victim);
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, player: usize) {
        if let Some(owner) = sim
            .get_player(player)
            .and_then(|p| p.champion())
            .map(|e| e.id())
        {
            let key = entity_key_ro(sim, owner);
            let mut state = take(key);
            remove_guard(sim, &mut state);
            save(sim, key, state);
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let mut state = take(key);
        if state.update != Some(sim.tick()) {
            state.update = Some(sim.tick());
            if let Some(claw) = state.claw.take() {
                claw_tick(sim, key, &mut state, claw);
            }
            if state
                .bloom
                .as_ref()
                .is_some_and(|event| sim.tick() >= event.at)
            {
                let event = state.bloom.take().unwrap();
                bloom(sim, key, &mut state, event);
            }
            if let Some(guard) = state.guard.take() {
                update_guard(sim, key, &mut state, guard);
            }
            curse_tick(sim, key, &mut state);
        }
        save(sim, key, state);
    }
}

#[derive(Clone, Copy)]
enum Move {
    Basic,
    BasicHit,
    Claw,
    Warning,
    Blast,
    Summon,
}

impl StableEffectType for Move {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        let Some(caster) = sim.get_entity(owner) else {
            return;
        };
        let (stat, team, alive) = (caster.stat(), caster.team(), caster.is_alive());
        if !alive
            && matches!(
                self,
                Self::Basic | Self::Claw | Self::Warning | Self::Summon
            )
        {
            return;
        }
        let Some(origin) = pos(sim, owner) else {
            return;
        };
        let power = stat.magic_power;
        let key = entity_key(sim, owner);
        let mut state = take(key);
        match self {
            Self::Basic => {
                let target = input.target_id;
                if input.kind == InputTargetKindV1::Target.code()
                    && kind(sim, owner, target).is_some()
                {
                    let start = point(origin);
                    let finish = point(pos(sim, target).unwrap());
                    let spec = ProjectileSpawnV1 {
                        caster_id: owner,
                        team,
                        x: start.x,
                        y: start.y,
                        target_id: target,
                        target_x: finish.x,
                        target_y: finish.y,
                        speed: 5_500,
                        radius: 1_500,
                        attack_type: AttackTypeV1::BaseAttack.code(),
                        ..ProjectileSpawnV1::default()
                    };
                    if sim.spawn_projectile(
                        "mlbb_vexana_basic_shot",
                        "mlbb_heroes:vexana_basic_hit",
                        &spec,
                    ) {
                        audio::play_voice(sim, owner, "mlbb_vexana_voice_basic");
                    }
                }
            }
            Self::BasicHit => {
                if input.kind == InputTargetKindV1::Target.code() {
                    magic(
                        sim,
                        key,
                        &mut state,
                        input.target_id,
                        stat.attack,
                        power,
                        true,
                    );
                }
            }
            Self::Claw => {
                let dir = if input.kind == InputTargetKindV1::Dir.code() {
                    heading((0.0, 0.0), (input.dir_x as f64, input.dir_y as f64))
                } else {
                    input_point(sim, input).and_then(|p| heading(origin, p))
                };
                if let Some(dir) = dir {
                    state.claw = Some(Claw {
                        origin,
                        heading: dir,
                        traveled: 0.0,
                        power,
                        hit: BTreeSet::new(),
                    });
                    audio::play_priority_voice(sim, owner, "mlbb_vexana_voice_s1");
                }
            }
            Self::Warning => {
                if let Some(p) =
                    input_point(sim, input).filter(|p| distance(origin, *p) <= 76_000.0)
                {
                    let at = point(p);
                    fx(sim, owner, "vexana_blast_warning", at);
                    sim.queue_effect(
                        "mlbb_heroes:vexana_blast",
                        AttackTypeV1::Skill,
                        owner,
                        &at,
                        48,
                    );
                    audio::play_priority_voice(sim, owner, "mlbb_vexana_voice_s2");
                }
            }
            Self::Blast => {
                if let Some(p) = input_point(sim, input) {
                    fx(sim, owner, "vexana_blast_impact", point(p));
                    for id in aoe(sim, owner, p, 22_000.0) {
                        magic(
                            sim,
                            key,
                            &mut state,
                            id,
                            125 + power * 85 / 100,
                            power,
                            false,
                        );
                    }
                }
            }
            Self::Summon => {
                if let Some(p) = input_point(sim, input) {
                    audio::play_priority_voice(sim, owner, "mlbb_vexana_voice_ult");
                    spawn_guard(sim, key, &mut state, p, power);
                }
            }
        }
        save(sim, key, state);
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        let ap = stat.magic_power;
        match self {
            Self::Basic | Self::BasicHit => (stat.attack, 0),
            Self::Claw => (0, 55 + ap * 35 / 100),
            Self::Warning | Self::Blast => (0, 125 + ap * 85 / 100),
            Self::Summon => (0, 100 + ap * 55 / 100),
        }
    }
}

pub(super) fn register(module: &mut StableMod) {
    module.add_native_passive("mlbb_heroes:vexana_nether_touch", Passive);
    for (name, effect) in [
        ("vexana_basic", Move::Basic),
        ("vexana_basic_hit", Move::BasicHit),
        ("vexana_claw", Move::Claw),
        ("vexana_warning", Move::Warning),
        ("vexana_blast", Move::Blast),
        ("vexana_summon", Move::Summon),
    ] {
        module.scoped().add_native_effect(&format!("mlbb_heroes:{name}"), effect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swept_claw_orders_collisions_and_checks_both_segment_ends() {
        let here = (10_000.0, 10_000.0);
        let heading = (1.0, 0.0);
        assert_eq!(
            contact(here, heading, 5_000.0, (14_000.0, 10_000.0), 1_000.0),
            Some(3_000.0)
        );
        assert_eq!(
            contact(here, heading, 5_000.0, (16_000.0, 10_000.0), 1_000.0),
            Some(5_000.0)
        );
        assert_eq!(
            contact(here, heading, 5_000.0, (8_000.0, 10_000.0), 1_000.0),
            None
        );
        assert_eq!(
            contact(here, heading, 5_000.0, (13_000.0, 11_001.0), 1_000.0),
            None
        );
    }

    #[test]
    fn only_champions_minions_and_ordinary_camps_carry_curse() {
        for target in [
            EntityKindV1::Champion,
            EntityKindV1::Minion,
            EntityKindV1::Jungle,
        ] {
            assert!(curse_carrier(target));
        }
        for target in [
            EntityKindV1::Tower,
            EntityKindV1::Nexus,
            EntityKindV1::Epic,
            EntityKindV1::Serpen,
            EntityKindV1::Summon,
        ] {
            assert!(!curse_carrier(target));
        }
    }

    #[test]
    fn phase_zero_damage_uses_mod_coefficients() {
        let stats = StatV1 {
            magic_power: 40,
            attack: 82,
            ..StatV1::default()
        };
        assert_eq!(Move::Basic.expected_damage(&stats), (82, 0));
        assert_eq!(Move::Claw.expected_damage(&stats), (0, 69));
        assert_eq!(Move::Blast.expected_damage(&stats), (0, 159));
        assert_eq!(Move::Summon.expected_damage(&stats), (0, 122));
    }
}

#[cfg(test)]
#[path = "vexana/guard_tests.rs"]
mod guard_tests;

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
