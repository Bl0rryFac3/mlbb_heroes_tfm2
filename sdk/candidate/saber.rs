//! Saber uses stock action selection. Native state ties each visible sword and
//! each Triple Sweep flash to the corresponding simulation event.
use crate::{
    audio, distance, entity_key, entity_key_ro, fanny_flight, sun, units, EntityKey, Grid,
};
use mod_api_stable::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex};

type Point = (f64, f64);
const BASIC_RANGE: f64 = 23_000.;
const JUNGLE_BASIC_RANGE: f64 = 25_000.;
const LUNGE: f64 = 13_000.;
const RING_RADIUS: f64 = 30_000.;
const CHARGE_RANGE: f64 = 45_000.;
const ULT_RANGE: f64 = 50_000.;
const ULT_STEP: f64 = 5_000.;
const ULT_WINDUP: usize = 8;
const ULT_APPROACH_LIMIT: usize = 14;
const ULT_STANDOFF: f64 = 13_000.;
const CUTS: [usize; 3] = [0, 15, 32];
const SWEEP_HOLD: u64 = 40;
const ORBIT_HIT_CAP: u8 = 2;
const EMPOWER: &str = "mlbb_saber_empowered";
const BANE: &str = "mlbb_saber_enemy_bane";

#[derive(Clone, Copy)]
struct Basic {
    start: usize,
    target: usize,
    empowered: bool,
}

struct Orbit {
    start: usize,
    live: [bool; 5],
    previous_center: Option<Point>,
    contacts: HashMap<EntityKey, OrbitContacts>,
}

#[derive(Default)]
struct OrbitContacts {
    pending: u8,
    landed: u8,
}

#[derive(Clone, Copy, Debug)]
enum HitKind {
    Basic { empowered: bool },
    Orbit { cast: usize },
    SwordImpact,
    SwordSplash,
    Charge,
    Sweep { first: bool },
}

#[derive(Clone, Copy)]
struct Strike {
    target: EntityKey,
    raw: usize,
    kind: HitKind,
}

struct PendingHit {
    strike: Strike,
    submitted: usize,
}

impl PendingHit {
    fn is_current(&self, tick: usize) -> bool {
        tick >= self.submitted && tick - self.submitted <= 1
    }
}

struct Sword {
    start: usize,
    target: usize,
    position: Point,
    damage: usize,
    splash: BTreeSet<usize>,
}

struct Charge {
    start: usize,
    aim: Point,
    length: f64,
    elapsed: usize,
    duration: usize,
    hit: BTreeSet<usize>,
}

struct Ultimate {
    start: usize,
    target: usize,
    traveled: f64,
    first_cut: Option<usize>,
    next_cut: usize,
}

impl Ultimate {
    fn new(start: usize, target: usize) -> Self {
        Self {
            start,
            target,
            traveled: 0.,
            first_cut: None,
            next_cut: 0,
        }
    }
}

#[derive(Default)]
struct State {
    grid: Option<Arc<Grid>>,
    updated: Option<usize>,
    pending_orbit: Option<usize>,
    basic: Option<Basic>,
    basic_b: bool,
    orbit: Option<Orbit>,
    shots: Vec<Sword>,
    charge: Option<Charge>,
    ultimate: Option<Ultimate>,
    strikes: Vec<Strike>,
    pending_hits: Vec<PendingHit>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);

fn take(key: EntityKey) -> State {
    STATES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&key)
        .unwrap_or_default()
}

fn save(key: EntityKey, state: State) {
    STATES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(key, state);
}

fn grid(sim: &StableSim<'_>, state: &mut State) -> Arc<Grid> {
    Arc::clone(
        state
            .grid
            .get_or_insert_with(|| Arc::new(fanny_flight::grid(sim, None, &units(sim)))),
    )
}

fn pos(sim: &StableSim<'_>, id: usize) -> Option<Point> {
    sim.get_entity(id).filter(|e| e.is_alive()).map(|e| {
        let (x, y) = e.pos();
        (x as f64, y as f64)
    })
}

fn aim(start: Point, end: Point) -> Option<Point> {
    let length = distance(start, end);
    (length > 0.5).then(|| ((end.0 - start.0) / length, (end.1 - start.1) / length))
}

fn along(start: Point, direction: Point, length: f64) -> Point {
    (
        start.0 + direction.0 * length,
        start.1 + direction.1 * length,
    )
}

fn point(p: Point) -> InputTargetV1 {
    InputTargetV1::pos(crate::world_u64(p.0), crate::world_u64(p.1))
}

fn octant(direction: Point) -> i32 {
    ((direction.1.atan2(direction.0) / std::f64::consts::FRAC_PI_4).round() as i32).rem_euclid(8)
}

fn trace(sim: &StableSim<'_>, owner: usize, detail: std::fmt::Arguments<'_>) {
    static ENABLED: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os("MLBB_SABER_TRACE").is_some());
    if *ENABLED {
        let origin = sim.sim_origin().map(|origin| origin.kind);
        crate::wlog(format!(
            "[SABER] tick={} owner={owner} origin={origin:?} {detail}",
            sim.tick()
        ));
    }
}

fn visual(sim: &mut StableSim<'_>, owner: usize, tag: &str, at: Point) {
    let origin = sim
        .sim_origin()
        .and_then(|o| SimOriginKindV1::from_code(o.kind));
    // Local lane replays use Unknown on 0.7.4. Their visuals follow the
    // same view API as league matches, while audio keeps its own gate.
    if !matches!(
        origin,
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    ) {
        let played = sim.play_view_effect(&format!("mlbb_saber_{tag}"), owner, &point(at), 0, 0, 0);
        if tag.starts_with("orbit_") && sim.tick() % 60 == 0 {
            trace(
                sim,
                owner,
                format_args!("orbit_visual tag={tag} played={played}"),
            );
        }
    }
}

fn elevated(p: Point, height: f64) -> Point {
    (p.0, p.1 - height)
}

fn target_kind(sim: &StableSim<'_>, owner: usize, id: usize) -> Option<EntityKindV1> {
    let owner = sim.get_entity(owner)?;
    let foe = sim.get_entity(id)?;
    (foe.is_alive()
        && foe.is_targetable()
        && owner.team() != foe.team()
        && sim.is_visible(owner.team(), id))
    .then(|| foe.kind())
    .flatten()
}

fn can_shred(kind: EntityKindV1) -> bool {
    matches!(
        kind,
        EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle
    )
}

fn skill_target(kind: EntityKindV1) -> bool {
    !matches!(kind, EntityKindV1::Tower | EntityKindV1::Nexus)
}

fn attack(sim: &StableSim<'_>, owner: usize) -> usize {
    sim.get_entity(owner).map_or(0, |e| e.stat().attack)
}

fn orbit_damage(ad: usize) -> usize {
    18 + ad * 14 / 100
}

fn launched_damage(ad: usize) -> usize {
    18 + ad * 18 / 100
}

fn charge_damage(ad: usize) -> usize {
    42 + ad * 40 / 100
}

fn sweep_damage(ad: usize, finisher: bool) -> usize {
    if finisher {
        72 + ad * 56 / 100
    } else {
        38 + ad * 28 / 100
    }
}

impl Strike {
    fn new(sim: &mut StableSim<'_>, id: usize, raw: usize, kind: HitKind) -> Self {
        entity_key(sim, id);
        Self {
            target: entity_key_ro(sim, id),
            raw,
            kind,
        }
    }

    fn attack_type(self) -> AttackTypeV1 {
        match self.kind {
            HitKind::Basic { .. } => AttackTypeV1::BaseAttack,
            _ => AttackTypeV1::Skill,
        }
    }
}

fn finish_orbit_contact(orbit: &mut Option<Orbit>, strike: Strike, landed: bool) {
    if let HitKind::Orbit { cast } = strike.kind {
        if let Some(contacts) = orbit
            .as_mut()
            .filter(|ring| ring.start == cast)
            .and_then(|ring| ring.contacts.get_mut(&strike.target))
        {
            contacts.pending -= 1;
            contacts.landed += u8::from(landed);
        }
    }
}

fn submit_strikes(sim: &mut StableSim<'_>, key: EntityKey, mut state: State) {
    let strikes = std::mem::take(&mut state.strikes);
    save(key, state);
    // Publish each packet before calling the host. The damage callback can
    // run immediately or at the next simulation tick.
    for strike in strikes {
        let id = strike.target.entity_id;
        let submitted = sim.tick();
        let valid = entity_key_ro(sim, id) == strike.target && pos(sim, id).is_some();
        {
            let mut states = STATES.lock().unwrap_or_else(|p| p.into_inner());
            let Some(state) = states.get_mut(&key) else {
                return;
            };
            if !valid {
                finish_orbit_contact(&mut state.orbit, strike, false);
                continue;
            }
            state.pending_hits.push(PendingHit { strike, submitted });
        }
        sim.checked_deal_damage(key.entity_id, id, strike.raw, 0, strike.attack_type());
    }
}

fn targets_on_segment(
    sim: &StableSim<'_>,
    owner: usize,
    a: Point,
    b: Point,
    reach: f64,
) -> Vec<usize> {
    let Some(team) = sim.get_entity(owner).map(|e| e.team()) else {
        return Vec::new();
    };
    let mut targets: Vec<_> = (0..sim.entity_count())
        .filter_map(|i| {
            let e = sim.entity_at(i)?;
            if e.team() == team
                || !e.is_alive()
                || !e.is_targetable()
                || !e.kind().is_some_and(skill_target)
            {
                return None;
            }
            let (x, y) = e.pos();
            (crate::segment_distance((x as f64, y as f64), a, b) <= reach + e.radius() as f64
                && sim.is_visible(team, e.id()))
            .then_some(e.id())
        })
        .collect();
    targets.sort_unstable();
    targets
}

fn step(
    sim: &mut StableSim<'_>,
    owner: usize,
    grid: &Grid,
    from: Point,
    end: Point,
    limit: f64,
) -> Point {
    let next = sun::approach(grid, from, end, limit);
    let at = point(next);
    if distance(from, next) > 1. && sim.entity_set_pos(owner, at.x, at.y) {
        next
    } else {
        from
    }
}

fn in_range(sim: &StableSim<'_>, owner: usize, id: usize, range: f64) -> bool {
    pos(sim, owner)
        .zip(pos(sim, id))
        .is_some_and(|(a, b)| distance(a, b) <= range)
}

fn basic_in_range(
    sim: &StableSim<'_>,
    owner: usize,
    target: usize,
    kind: EntityKindV1,
    extra_range: f64,
) -> bool {
    let range = if kind == EntityKindV1::Jungle {
        // The host can commit melee attacks at the edge of the camp hitbox.
        // Imperial can also issue them from 25,000 units outside that edge.
        let Some(camp) = sim.get_entity(target) else {
            return false;
        };
        JUNGLE_BASIC_RANGE + camp.radius() as f64
    } else {
        BASIC_RANGE
    };
    in_range(sim, owner, target, range + extra_range)
}

fn orbit_point(center: Point, age: usize, slot: usize) -> Point {
    let theta = std::f64::consts::TAU * (age as f64 / 54. + slot as f64 / 5.);
    (
        center.0 + RING_RADIUS * theta.cos(),
        center.1 + RING_RADIUS * theta.sin(),
    )
}

impl Orbit {
    fn new(start: usize) -> Self {
        Self {
            start,
            live: [true; 5],
            previous_center: None,
            contacts: HashMap::new(),
        }
    }

    fn spend(&mut self, now: usize, at: Point, target: Point) -> Option<Point> {
        if now >= self.start + 240 {
            return None;
        }
        let age = now - self.start;
        let (slot, spawn) = self
            .live
            .iter()
            .enumerate()
            .filter(|(_, active)| **active)
            .map(|(i, _)| (i, orbit_point(at, age, i)))
            .min_by(|(_, a), (_, b)| distance(*a, target).total_cmp(&distance(*b, target)))?;
        self.live[slot] = false;
        Some(spawn)
    }
}

fn launch(sim: &mut StableSim<'_>, state: &mut State, owner: usize, target: usize, at: Point) {
    let (Some(ring), Some(owner_pos)) = (&mut state.orbit, pos(sim, owner)) else {
        return;
    };
    let now = sim.tick();
    let Some(position) = ring.spend(now, owner_pos, at) else {
        return;
    };
    trace(
        sim,
        owner,
        format_args!(
            "blade_launch target={target} cast={} remaining={}",
            ring.start,
            ring.live.iter().filter(|&&live| live).count()
        ),
    );
    let direction = aim(position, at).unwrap_or((1., 0.));
    visual(
        sim,
        owner,
        &format!("shot_{}", octant(direction)),
        elevated(position, 16_000.),
    );
    state.shots.push(Sword {
        start: now,
        target,
        position,
        damage: launched_damage(attack(sim, owner)),
        splash: BTreeSet::new(),
    });
}

fn sword_damage(sim: &StableSim<'_>, id: usize, raw: usize) -> usize {
    if sim.get_entity(id).and_then(|e| e.kind()) == Some(EntityKindV1::Minion) {
        raw / 2
    } else {
        raw
    }
}

fn tick_sword(
    sim: &mut StableSim<'_>,
    owner: usize,
    sword: &mut Sword,
    strikes: &mut Vec<Strike>,
) -> bool {
    let target = sword.target;
    if sim.tick() >= sword.start + 24 || !target_kind(sim, owner, target).is_some_and(skill_target)
    {
        return false;
    }
    let Some(to) = pos(sim, target) else {
        return false;
    };
    if sim.tick() == sword.start {
        return true;
    }
    let from = sword.position;
    let direction = aim(from, to).unwrap_or((1., 0.));
    let hits_primary = distance(from, to) <= 8_000.;
    let end = if hits_primary {
        to
    } else {
        along(from, direction, 8_000.)
    };
    for id in targets_on_segment(sim, owner, from, end, 2_000.) {
        if id != target && sword.splash.insert(id) {
            strikes.push(Strike::new(sim, id, sword.damage / 2, HitKind::SwordSplash));
        }
    }
    if hits_primary {
        let raw = sword_damage(sim, target, sword.damage);
        strikes.push(Strike::new(sim, target, raw, HitKind::SwordImpact));
        return false;
    }
    sword.position = end;
    visual(
        sim,
        owner,
        &format!("shot_{}", octant(direction)),
        elevated(end, 16_000.),
    );
    true
}

fn tick_orbit(
    sim: &mut StableSim<'_>,
    owner: usize,
    ring: &mut Orbit,
    center: Point,
    strikes: &mut Vec<Strike>,
) -> bool {
    let age = sim.tick().saturating_sub(ring.start);
    if age >= 240 || !ring.live.iter().any(|&active| active) {
        return false;
    }
    let raw = orbit_damage(attack(sim, owner));
    let previous_center = ring.previous_center.replace(center).unwrap_or(center);
    // Sweep between samples and use the same blade coordinates for contact and display.
    for (i, active) in ring.live.iter().copied().enumerate() {
        if !active {
            continue;
        }
        let at = orbit_point(center, age, i);
        let prev = orbit_point(previous_center, age.saturating_sub(1), i);
        let side = if at.1 >= center.1 { "front" } else { "back" };
        visual(
            sim,
            owner,
            &format!("orbit_{side}_{}", (age / 3 + i) % 8),
            elevated(at, 15_000.),
        );
        for target in targets_on_segment(sim, owner, prev, at, 2_500.) {
            let strike = Strike::new(sim, target, raw, HitKind::Orbit { cast: ring.start });
            let contacts = ring.contacts.entry(strike.target).or_default();
            if contacts.pending + contacts.landed < ORBIT_HIT_CAP {
                contacts.pending += 1;
                strikes.push(strike);
            }
        }
    }
    true
}

fn has_empower(sim: &StableSim<'_>, owner: usize) -> bool {
    sim.get_entity(owner).is_some_and(|e| {
        (0..e.buff_count())
            .filter_map(|i| e.buff_at(i))
            .any(|b| b.name() == EMPOWER)
    })
}

fn basic_tick(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    basic: Basic,
    here: Point,
) -> bool {
    let age = sim.tick().saturating_sub(basic.start);
    let kind = target_kind(sim, owner, basic.target);
    if sun::blocked(sim, owner, false) || kind.is_none() {
        sun::animate(sim, owner, "saber_recover", 2);
        return false;
    }
    let Some(at) = pos(sim, basic.target) else {
        return false;
    };
    let empowered = basic.empowered && has_empower(sim, owner);
    if empowered && age == 4 {
        let ground = grid(sim, state);
        if !sun::blocked(sim, owner, true) {
            step(
                sim,
                owner,
                &ground,
                here,
                at,
                (distance(here, at) - 12_000.).clamp(0., LUNGE),
            );
        }
    }
    if age < 8 {
        return true;
    }
    if !kind.is_some_and(|kind| basic_in_range(sim, owner, basic.target, kind, 0.)) {
        sun::animate(sim, owner, "saber_recover", 2);
        return false;
    }
    let ad = attack(sim, owner);
    let raw = if empowered { 30 + ad * 145 / 100 } else { ad };
    if empowered {
        sim.entity_remove_buff(owner, EMPOWER);
        let current = pos(sim, owner).unwrap_or(here);
        let left = i32::from(at.0 < current.0);
        let hand = (
            current.0 + if left == 1 { -7_000. } else { 7_000. },
            current.1,
        );
        visual(
            sim,
            owner,
            &format!("crescent_{left}"),
            elevated(hand, 25_000.),
        );
    }
    state.strikes.push(Strike::new(
        sim,
        basic.target,
        raw,
        HitKind::Basic { empowered },
    ));
    false
}

fn charge_tick(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    dash: &mut Charge,
    here: Point,
) -> bool {
    if sun::blocked(sim, owner, true) {
        sun::animate(sim, owner, "saber_recover", 2);
        return false;
    }
    if sim.tick() < dash.start + 6 {
        return true;
    }
    let ground = grid(sim, state);
    if dash.elapsed == 0 {
        let limit = sun::approach(
            &ground,
            here,
            along(here, dash.aim, CHARGE_RANGE),
            CHARGE_RANGE,
        );
        dash.length = distance(here, limit);
        if dash.length <= 1. {
            sun::animate(sim, owner, "dash_land", 5);
            return false;
        }
        dash.duration = ((dash.length / 4_500.).ceil() as usize).clamp(6, 10);
        sun::animate(
            sim,
            owner,
            &format!("dash_{}", dash.duration),
            dash.duration as u64,
        );
        sim.entity_remove_buff(owner, EMPOWER);
        let mut buff = BuffV1::timed(EMPOWER, 180);
        buff.range = LUNGE as usize;
        sim.add_buff(owner, &buff);
    }
    let length = dash.length / dash.duration as f64;
    let to = step(
        sim,
        owner,
        &ground,
        here,
        along(here, dash.aim, length),
        length,
    );
    if distance(here, to) <= 1. {
        sun::animate(sim, owner, "dash_land", 5);
        return false;
    }
    if dash.elapsed % 3 == 0 {
        visual(
            sim,
            owner,
            &format!("wake_{}", octant(dash.aim)),
            elevated(to, 12_000.),
        );
    }
    let damage = charge_damage(attack(sim, owner));
    for id in targets_on_segment(sim, owner, here, to, 7_000.) {
        if dash.hit.insert(id) {
            state
                .strikes
                .push(Strike::new(sim, id, damage, HitKind::Charge));
        }
    }
    dash.elapsed += 1;
    if dash.elapsed == dash.duration {
        // Leave the final traveling pose intact for its last tick.
        sim.queue_effect(
            "mlbb_heroes:saber_dash_land",
            AttackTypeV1::Skill,
            owner,
            &InputTargetV1::NONE,
            1,
        );
        return false;
    }
    true
}

fn near_enemy_tower(sim: &StableSim<'_>, owner: usize, from: Point, to: Point) -> bool {
    let Some(team) = sim.get_entity(owner).map(|e| e.team()) else {
        return true;
    };
    (0..sim.tower_count())
        .filter_map(|i| sim.get_entity(sim.tower_id_at(i)))
        .any(|tower| {
            let (x, y) = tower.pos();
            let p = (x as f64, y as f64);
            tower.is_alive()
                && tower.team() != team
                && distance(to, p) < 38_000.
                && distance(to, p) < distance(from, p)
        })
}

fn ultimate_tick(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    ult: &mut Ultimate,
) -> bool {
    let target = ult.target;
    let now = sim.tick();
    let age = now.saturating_sub(ult.start);
    if sun::blocked(sim, owner, false)
        || sun::blocked(sim, owner, true)
        || target_kind(sim, owner, target) != Some(EntityKindV1::Champion)
    {
        sun::animate(sim, owner, "saber_recover", 2);
        return false;
    }
    let Some(at) = pos(sim, target) else {
        return false;
    };
    let Some(current) = pos(sim, owner) else {
        return false;
    };
    let ground = grid(sim, state);
    let mut current = current;
    if ult.first_cut.is_none() {
        if age > ULT_APPROACH_LIMIT {
            sun::animate(sim, owner, "saber_recover", 2);
            return false;
        }
        let budget = (ULT_RANGE - ult.traveled).max(0.);
        let travel = (distance(current, at) - ULT_STANDOFF)
            .clamp(0., ULT_STEP)
            .min(budget);
        if travel > 1. {
            let next = sun::approach(&ground, current, at, travel);
            if !near_enemy_tower(sim, owner, current, next) {
                let arrived = step(sim, owner, &ground, current, next, travel);
                ult.traveled += distance(current, arrived);
                current = arrived;
            }
        }
        if age < ULT_WINDUP {
            return true;
        }
    }

    // Once the first cut connects, base later strikes on that tick rather than
    // on the original cast. Never write hit animations before true contact.
    if ult
        .first_cut
        .is_some_and(|first| now < first + CUTS[ult.next_cut])
    {
        return true;
    }
    let contact = distance(current, at) <= BASIC_RANGE
        && distance(sun::approach(&ground, current, at, BASIC_RANGE), at) <= 5_000.;
    if !contact {
        if ult.first_cut.is_none() && age < ULT_APPROACH_LIMIT && ult.traveled < ULT_RANGE {
            if age == ULT_WINDUP {
                sun::animate(sim, owner, "ult", (ULT_APPROACH_LIMIT - ULT_WINDUP) as u64);
            }
            return true;
        }
        sun::animate(sim, owner, "saber_recover", 2);
        return false;
    }
    ult.first_cut.get_or_insert(now);
    let (tag, ticks) = [("ult_hit1", 15), ("ult_hit2", 17), ("ult_hit3", 18)][ult.next_cut];
    sun::animate(sim, owner, tag, ticks);
    let raw = sweep_damage(attack(sim, owner), ult.next_cut == 2);
    state.strikes.push(Strike::new(
        sim,
        target,
        raw,
        HitKind::Sweep {
            first: ult.next_cut == 0,
        },
    ));
    ult.next_cut += 1;
    ult.next_cut < CUTS.len()
}

fn confirm_strike(sim: &mut StableSim<'_>, state: &mut State, owner: usize, strike: Strike) {
    let target = strike.target.entity_id;
    let Some(entity) = sim.get_entity(target).filter(|e| e.is_alive()) else {
        return;
    };
    let Some(kind) = entity.kind() else { return };
    let (x, y) = entity.pos();
    let at = (x as f64, y as f64);
    if can_shred(kind) {
        let mut buff = BuffV1::timed(BANE, 300);
        buff.defence = -2;
        let stacks = sim.entity_stack_buff(target, &buff, 5, true);
        trace(
            sim,
            owner,
            format_args!("bane target={target} stacks={stacks}"),
        );
    }
    match strike.kind {
        HitKind::Basic { empowered } if skill_target(kind) => {
            if empowered {
                let mut slow = BuffV1::timed("mlbb_saber_charge_slow", 42);
                slow.move_speed_mult = -30;
                sim.add_buff(target, &slow);
                trace(sim, owner, format_args!("charge_slow target={target}"));
            }
            launch(sim, state, owner, target, at);
        }
        HitKind::Sweep { first } => {
            if first {
                sim.checked_apply_cc(owner, target, &CcV1::of_kind(CcKindV1::Airborne, SWEEP_HOLD));
                trace(sim, owner, format_args!("sweep_airborne target={target}"));
            }
            launch(sim, state, owner, target, at);
        }
        HitKind::SwordImpact => {
            sim.entity_reduce_cooldown(owner, SkillSlotV1::Skill, 15);
            sim.entity_reduce_cooldown(owner, SkillSlotV1::Skill2, 30);
            trace(
                sim,
                owner,
                format_args!("blade_refund target={target} orbit_ticks=15 charge_ticks=30"),
            );
            visual(sim, owner, "impact", elevated(at, 19_000.));
        }
        HitKind::Orbit { .. } => visual(sim, owner, "impact", elevated(at, 19_000.)),
        _ => (),
    }
}

struct Passive;
impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self)
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        take(entity_key(sim, owner));
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, player: usize) {
        if let Some(owner) = sim
            .player_at(player)
            .and_then(|p| p.champion())
            .map(|e| e.id())
        {
            take(entity_key_ro(sim, owner));
        }
    }

    fn on_attack(
        &mut self,
        sim: &mut StableSim<'_>,
        _: usize,
        owner: usize,
        target: usize,
        damage: &mut usize,
    ) {
        let key = entity_key_ro(sim, owner);
        let target = entity_key_ro(sim, target);
        let now = sim.tick();
        let mut state = take(key);
        // All Saber packets are recorded, including dash and splash damage.
        // Only the oldest matching live packet can consume this receipt.
        if let Some(index) = state
            .pending_hits
            .iter()
            .position(|hit| hit.strike.target == target && hit.is_current(now))
        {
            let hit = state.pending_hits.remove(index);
            let landed = *damage > 0;
            finish_orbit_contact(&mut state.orbit, hit.strike, landed);
            trace(
                sim,
                owner,
                format_args!(
                    "receipt source={:?} target={} submitted={} damage={damage}",
                    hit.strike.kind, target.entity_id, hit.submitted
                ),
            );
            if landed {
                confirm_strike(sim, &mut state, owner, hit.strike);
            }
        }
        save(key, state);
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let mut state = take(key);
        let Some(here) = pos(sim, owner).filter(|_| !sim.is_end()) else {
            return;
        };
        let now = sim.tick();
        if state.updated == Some(now) {
            save(key, state);
            return;
        }
        state.updated = Some(now);
        state.pending_hits.retain(|hit| {
            if hit.is_current(now) {
                true
            } else {
                finish_orbit_contact(&mut state.orbit, hit.strike, false);
                false
            }
        });
        if let Some(basic) = state.basic.take() {
            if basic_tick(sim, &mut state, owner, basic, here) {
                state.basic = Some(basic);
            }
        }
        if let Some(mut charge) = state.charge.take() {
            if charge_tick(sim, &mut state, owner, &mut charge, here) {
                state.charge = Some(charge);
            }
        }
        if let Some(mut ult) = state.ultimate.take() {
            if ultimate_tick(sim, &mut state, owner, &mut ult) {
                state.ultimate = Some(ult);
            }
        }
        if state.pending_orbit.is_some_and(|due| now >= due) {
            state.pending_orbit = None;
            if !sun::blocked(sim, owner, false) {
                state.orbit = Some(Orbit::new(now));
                trace(sim, owner, format_args!("orbit_start cast={now}"));
            }
        }
        let center = pos(sim, owner).unwrap_or(here);
        if let Some(mut ring) = state.orbit.take() {
            if tick_orbit(sim, owner, &mut ring, center, &mut state.strikes) {
                state.orbit = Some(ring);
            }
        }
        state
            .shots
            .retain_mut(|sword| tick_sword(sim, owner, sword, &mut state.strikes));
        if pos(sim, owner).is_some() {
            submit_strikes(sim, key, state);
        }
    }
}

#[derive(Clone, Copy)]
enum Move {
    Basic,
    Orbit,
    Charge,
    DashLand,
    Ultimate,
}

impl StableEffectType for Move {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        let Some(here) = pos(sim, owner) else {
            return;
        };
        let key = entity_key(sim, owner);
        let mut state = take(key);
        let now = sim.tick();
        let viewing = audio::voice_in_match_view(sim);
        let target = input.target_id;
        match self {
            Self::Basic
                if input.kind == InputTargetKindV1::Target.code()
                    && state.basic.is_none()
                    && !sun::blocked(sim, owner, false) =>
            {
                if let Some(kind) = target_kind(sim, owner, target) {
                    let empowered = has_empower(sim, owner) && skill_target(kind);
                    let extra_range = if empowered { LUNGE } else { 0. };
                    if basic_in_range(sim, owner, target, kind, extra_range) {
                        if empowered {
                            sun::animate(sim, owner, "empowered", 20);
                        } else if state.basic_b {
                            sun::animate(sim, owner, "attack_b", 20);
                        }
                        state.basic_b = !state.basic_b;
                        state.basic = Some(Basic {
                            start: now,
                            target,
                            empowered,
                        });
                        if viewing {
                            audio::play_voice(sim, owner, "mlbb_saber_voice_basic");
                        }
                    }
                }
            }
            Self::Orbit if state.pending_orbit.is_none() && !sun::blocked(sim, owner, false) => {
                state.pending_orbit = Some(now + 8);
                if viewing {
                    audio::play_throttled_sfx(
                        sim,
                        owner,
                        "mlbb_gusion_sfx_s2_throw",
                        341,
                        &InputTargetV1::target(owner),
                    );
                }
            }
            Self::Charge if state.charge.is_none() && !sun::blocked(sim, owner, true) => {
                let to = match InputTargetKindV1::from_code(input.kind) {
                    Some(InputTargetKindV1::Dir) => {
                        Some((here.0 + input.dir_x as f64, here.1 + input.dir_y as f64))
                    }
                    Some(InputTargetKindV1::Pos) => Some((input.x as f64, input.y as f64)),
                    Some(InputTargetKindV1::Target) => pos(sim, target),
                    _ => None,
                };
                if let Some(direction) = to.and_then(|at| aim(here, at)) {
                    state.charge = Some(Charge {
                        start: now,
                        aim: direction,
                        length: 0.,
                        elapsed: 0,
                        duration: 0,
                        hit: BTreeSet::new(),
                    });
                    if viewing {
                        audio::play_throttled_sfx(
                            sim,
                            owner,
                            "mlbb_gusion_sfx_ult",
                            342,
                            &InputTargetV1::target(owner),
                        );
                    }
                }
            }
            Self::DashLand
                if state.charge.is_none()
                    && state.ultimate.is_none()
                    && !sun::blocked(sim, owner, true) =>
            {
                sun::animate(sim, owner, "dash_land", 5);
            }
            Self::Ultimate
                if input.kind == InputTargetKindV1::Target.code()
                    && state.ultimate.is_none()
                    && !sun::blocked(sim, owner, true)
                    && !sun::blocked(sim, owner, false)
                    && target_kind(sim, owner, target) == Some(EntityKindV1::Champion)
                    && in_range(sim, owner, target, ULT_RANGE) =>
            {
                state.basic = None;
                state.charge = None;
                state.ultimate = Some(Ultimate::new(now, target));
                if viewing {
                    audio::play_priority_voice(sim, owner, "mlbb_saber_voice_ult");
                }
            }
            _ => (),
        }
        save(key, state);
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        let ad = stat.attack;
        (
            match self {
                Self::Basic => ad,
                Self::Orbit => orbit_damage(ad),
                Self::Charge => charge_damage(ad),
                Self::DashLand => 0,
                Self::Ultimate => 2 * sweep_damage(ad, false) + sweep_damage(ad, true),
            },
            0,
        )
    }
}

pub(super) fn register(module: &mut StableMod) {
    module.add_native_passive("mlbb_heroes:saber_passive", Passive);
    for (suffix, effect) in [
        ("basic", Move::Basic),
        ("orbit", Move::Orbit),
        ("charge", Move::Charge),
        ("dash_land", Move::DashLand),
        ("ultimate", Move::Ultimate),
    ] {
        module.scoped().add_native_effect(&format!("mlbb_heroes:saber_{suffix}"), effect);
    }
}

#[cfg(test)]
#[path = "saber_tests.rs"]
mod tests;

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
