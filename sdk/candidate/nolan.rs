//! Nolan's deterministic rifts, energy, and physical attack sequence.
mod rifts;

use crate::{audio, distance, entity_key, entity_key_ro, granger, units, world_u64, EntityKey};
use mod_api_stable::*;
use rifts::{axis, dot, step, sub, Burst, Point, Rift, Rifts, RADIUS};
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex, MutexGuard};

const ID: &str = "mlbb_nolan";
const CAPACITY: usize = 6_000; // 60 subunits per point of Energy.
const COST: usize = 30 * 60;
const REGEN: usize = 8;
const LEAP_DELAY: usize = 300;
const EXPANSION_REACH: f64 = 32_000.;
const GAUGE_REACH: f64 = 30_000.;
const RETREAT_REACH: f64 = 22_000.;
const FRACTURE_REACH: f64 = 29_000.;
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_NOLAN_TRACE").is_some());

fn trace(sim: &StableSim<'_>, owner: usize, message: std::fmt::Arguments<'_>) {
    if *TRACE {
        crate::wlog(format!("NOLAN tick={} owner={owner} {message}", sim.tick()));
    }
}

struct Motion {
    end: Point,
    windup_end: usize,
    remaining: usize,
    aim: Point,
    ad: Option<usize>,
    struck: BTreeSet<usize>,
}

struct Fracture {
    from: Point,
    aim: Point,
    cut: usize,
    next: usize,
    ad: usize,
}

struct Receipt {
    target: EntityKey,
    hp: usize,
}

impl Receipt {
    fn new(sim: &StableSim<'_>, target: usize) -> Option<Self> {
        let hp = sim.get_entity(target)?.hp().0;
        (hp > 0).then(|| Self {
            target: entity_key_ro(sim, target),
            hp,
        })
    }

    fn landed(&self, sim: &StableSim<'_>) -> bool {
        let id = self.target.entity_id;
        sim.get_entity(id).map_or(true, |e| {
            entity_key_ro(sim, id) == self.target && e.hp().0 < self.hp
        })
    }
}

struct PendingLeap {
    hit: Receipt,
    at: Point,
    aim: Point,
    ad: usize,
    tick: usize,
}
struct PendingRefund {
    hits: Vec<(Receipt, usize)>,
    paid: usize,
    tick: usize,
}

struct State {
    rifts: Rifts,
    energy: usize,
    leap_at: usize,
    tick: Option<usize>,
    motion: Option<Motion>,
    fracture: Option<Fracture>,
    leap: Option<PendingLeap>,
    refunds: Vec<PendingRefund>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            rifts: Rifts::default(),
            energy: CAPACITY,
            leap_at: LEAP_DELAY,
            tick: None,
            motion: None,
            fracture: None,
            leap: None,
            refunds: Vec::new(),
        }
    }
}

impl State {
    fn spend(&mut self) -> bool {
        if self.energy < COST {
            return false;
        }
        self.energy -= COST;
        true
    }

    fn replenish(&mut self, amount: usize) {
        self.energy = self.energy.saturating_add(amount).min(CAPACITY);
    }
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);

fn states() -> MutexGuard<'static, HashMap<EntityKey, State>> {
    STATES.lock().unwrap_or_else(|e| e.into_inner())
}

fn take(key: EntityKey) -> State {
    states().remove(&key).unwrap_or_default()
}

fn save(key: EntityKey, mut state: State) {
    let mut all = states();
    // Native damage can report champion combat synchronously during an update.
    if let Some(callback) = all.remove(&key) {
        state.leap_at = state.leap_at.max(callback.leap_at);
    }
    all.insert(key, state);
}

fn point(e: &StableEntity<'_, '_>) -> Point {
    let (x, y) = e.pos();
    (x as f64, y as f64)
}

fn pos(at: Point) -> InputTargetV1 {
    InputTargetV1::pos(world_u64(at.0), world_u64(at.1))
}

fn direction(sim: &StableSim<'_>, at: Point, input: InputTargetV1) -> Option<Point> {
    match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Target => axis(at, point(&sim.get_entity(input.target_id)?)),
        InputTargetKindV1::Pos => axis(at, (input.x as f64, input.y as f64)),
        InputTargetKindV1::Dir => axis((0., 0.), (input.dir_x as f64, input.dir_y as f64)),
        _ => None,
    }
}

fn visible_art(sim: &StableSim<'_>) -> bool {
    !matches!(
        sim.sim_origin()
            .and_then(|o| SimOriginKindV1::from_code(o.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    )
}

fn view(sim: &mut StableSim<'_>, owner: usize, name: &str, at: Point) {
    if visible_art(sim) {
        sim.play_view_effect(name, owner, &pos(at), 0, 0, 0);
    }
}

fn voice(sim: &mut StableSim<'_>, owner: usize, slot: &str, fallback: &str, cue: usize) {
    if audio::voice_in_visible_match(sim) {
        let event = format!("{ID}_voice_{slot}");
        let played = if slot == "ult" {
            audio::play_priority_voice(sim, owner, &event)
        } else {
            audio::play_voice(sim, owner, &event)
        };
        if !played {
            audio::play_throttled_sfx(sim, owner, fallback, cue, &InputTargetV1::target(owner));
        }
    }
}

fn kind(e: &StableEntity<'_, '_>, team: usize) -> Option<EntityKindV1> {
    let kind = e.kind()?;
    (e.is_alive()
        && e.is_targetable()
        && e.team() != team
        && matches!(
            kind,
            EntityKindV1::Champion
                | EntityKindV1::Minion
                | EntityKindV1::Jungle
                | EntityKindV1::Epic
                | EntityKindV1::Serpen
                | EntityKindV1::Summon
        ))
    .then_some(kind)
}

fn enemies(sim: &StableSim<'_>, team: usize) -> Vec<(usize, Point, EntityKindV1)> {
    (0..sim.entity_count())
        .filter_map(|i| {
            let e = sim.entity_at(i)?;
            Some((e.id(), point(&e), kind(&e, team)?))
        })
        .collect()
}

fn strip(from: Point, dir: Point, at: Point, reach: f64, width: f64) -> Option<f64> {
    let rel = sub(at, from);
    let along = dot(rel, dir);
    let side = dot(rel, (-dir.1, dir.0)).abs();
    (along >= 0. && along <= reach && side <= width).then_some(along)
}

fn legal(grid: &crate::Grid, from: Point, dir: Point, length: f64) -> Point {
    let slices = (length / 1_000.).ceil().max(1.) as usize;
    let step_size = length / slices as f64;
    let mut to = from;
    for i in 1..=slices {
        let next = step(from, dir, i as f64 * step_size);
        if !crate::path_is_clear(grid, to, next) {
            break;
        }
        to = next;
    }
    to
}

fn pull(sim: &mut StableSim<'_>, team: usize, at: Point) {
    let grid = granger::ground(sim);
    for (id, from, kind) in enemies(sim, team) {
        if !matches!(
            kind,
            EntityKindV1::Champion
                | EntityKindV1::Minion
                | EntityKindV1::Jungle
                | EntityKindV1::Summon
        ) || distance(at, from) > RADIUS
            || !crate::path_is_clear(&grid, from, at)
        {
            continue;
        }
        let Some(e) = sim.get_entity(id) else {
            continue;
        };
        let immune = (0..e.buff_count())
            .filter_map(|i| e.buff_at(i))
            .any(|b| b.cc_immune);
        let displaced = (0..e.cc_count()).filter_map(|i| e.cc_at(i)).any(|c| {
            matches!(
                CcKindV1::from_code(c.kind),
                Some(CcKindV1::ForceMove | CcKindV1::Airborne)
            )
        });
        if immune || displaced {
            continue;
        }
        let Some(dir) = axis(from, at) else { continue };
        let to = legal(&grid, from, dir, distance(at, from).min(5_000.));
        let (dx, dy) = sub(to, from);
        let speed = dx.hypot(dy).round() as u64;
        if speed >= 500 {
            let mut cc = CcV1::of_kind(CcKindV1::ForceMove, 1);
            cc.dx = dx.round() as i64;
            cc.dy = dy.round() as i64;
            cc.speed = speed;
            sim.apply_cc(id, &cc);
        }
    }
}

fn plant(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    team: usize,
    ad: usize,
    rifts: Vec<Rift>,
    forced: bool,
) {
    let now = sim.tick();
    if let Some(at) = state.rifts.plant(now, ad, rifts, forced) {
        trace(sim, owner, format_args!("arm forced={forced} at={at:?}"));
        pull(sim, team, at);
        view(sim, owner, "mlbb_nolan_rift_arm", at);
    } else if let Some(rift) = state.rifts.dormant.last() {
        view(
            sim,
            owner,
            &format!("mlbb_nolan_rift_open_{}", rift.angle),
            rift.at,
        );
    }
}

fn damage(sim: &mut StableSim<'_>, owner: usize, victim: usize, amount: usize) -> bool {
    let hp = sim
        .get_entity(victim)
        .filter(|e| e.is_alive())
        .map_or(0, |e| e.hp().0);
    if hp == 0 {
        return false;
    }
    sim.deal_damage(owner, victim, amount, 0, AttackTypeV1::Skill);
    sim.get_entity(victim).map_or(true, |e| e.hp().0 < hp)
}

fn burst(sim: &mut StableSim<'_>, state: &mut State, owner: usize, team: usize, burst: Burst) {
    let grid = granger::ground(sim);
    let now = sim.tick();
    view(sim, owner, "mlbb_nolan_rift_burst", burst.at);
    if audio::voice_in_visible_match(sim) {
        audio::play_throttled_sfx(
            sim,
            owner,
            "mlbb_gusion_sfx_s1_recast",
            4150,
            &pos(burst.at),
        );
    }
    let mut refund = 0;
    let mut waiting = Vec::new();
    for (target, at, kind) in enemies(sim, team) {
        let hits = burst
            .rifts
            .iter()
            .filter(|r| distance(r.at, at) <= RADIUS && crate::path_is_clear(&grid, r.at, at))
            .count();
        for _ in 0..hits.min(2) {
            let Some(receipt) = Receipt::new(sim, target) else {
                break;
            };
            let Some(amount) = state.rifts.packet(target, now, 50 + burst.ad * 42 / 100) else {
                break;
            };
            let eligible = match kind {
                EntityKindV1::Champion
                | EntityKindV1::Jungle
                | EntityKindV1::Epic
                | EntityKindV1::Serpen => 18,
                EntityKindV1::Minion => 8,
                _ => 0,
            };
            let shielded = sim.get_entity(target).is_some_and(|e| e.shield() >= amount);
            if damage(sim, owner, target, amount) {
                refund = refund.max(eligible);
            } else if eligible > 0 && !shielded {
                waiting.push((receipt, eligible));
            }
        }
    }
    state.replenish(refund * 60);
    trace(
        sim,
        owner,
        format_args!("burst at={:?} refund={refund}", burst.at),
    );
    if !waiting.is_empty() && refund < 18 {
        state.refunds.push(PendingRefund {
            hits: waiting,
            paid: refund,
            tick: now,
        });
    }
}

fn cut(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    team: usize,
    from: Point,
    aim: Point,
    ad: usize,
) {
    let grid = granger::ground(sim);
    let mut targets: Vec<_> = enemies(sim, team)
        .into_iter()
        .filter_map(|(id, at, _)| {
            let along = strip(from, aim, at, EXPANSION_REACH, 7_000.)?;
            crate::path_is_clear(&grid, from, at).then_some((along, id, at))
        })
        .collect();
    targets.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let at = targets
        .first()
        .map_or_else(|| legal(&grid, from, aim, EXPANSION_REACH), |hit| hit.2);
    for (_, id, _) in targets {
        damage(sim, owner, id, 55 + ad * 55 / 100);
    }
    plant(
        sim,
        state,
        owner,
        team,
        ad,
        vec![Rift::new(at, aim, sim.tick())],
        false,
    );
}

fn advance_motion(sim: &mut StableSim<'_>, state: &mut State, owner: usize, team: usize) {
    let Some(mut motion) = state.motion.take() else {
        return;
    };
    let now = sim.tick();
    if now < motion.windup_end {
        state.motion = Some(motion);
        return;
    }
    let Some(e) = sim.get_entity(owner) else {
        return;
    };
    let at = point(&e);
    if granger::blocked(sim, owner, true) {
        return;
    }
    let next = if motion.remaining <= 1 {
        motion.end
    } else {
        step(at, sub(motion.end, at), 1. / motion.remaining as f64)
    };
    let grid = granger::ground(sim);
    if !crate::path_is_clear(&grid, at, next)
        || !sim.entity_set_pos(owner, world_u64(next.0), world_u64(next.1))
    {
        return;
    }
    if let Some(ad) = motion.ad {
        let travel = distance(at, next);
        for (id, target, _) in enemies(sim, team) {
            if strip(
                step(at, motion.aim, -2_000.),
                motion.aim,
                target,
                travel + 8_000.,
                7_000.,
            )
            .is_some()
                && crate::path_is_clear(&grid, at, target)
                && motion.struck.insert(id)
            {
                damage(sim, owner, id, 25 + ad * 30 / 100);
            }
        }
        if motion.remaining == 1 {
            plant(
                sim,
                state,
                owner,
                team,
                ad,
                vec![Rift::new(next, motion.aim, now)],
                false,
            );
        }
    }
    motion.remaining -= 1;
    if motion.remaining > 0 {
        state.motion = Some(motion);
    }
}

fn fracture_tick(sim: &mut StableSim<'_>, state: &mut State, owner: usize, team: usize) {
    let now = sim.tick();
    let Some(mut cast) = state.fracture.take() else {
        return;
    };
    if now < cast.next {
        state.fracture = Some(cast);
        return;
    }
    let grid = granger::ground(sim);
    for (id, at, kind) in enemies(sim, team) {
        if strip(cast.from, cast.aim, at, FRACTURE_REACH, 19_000.).is_some()
            && crate::path_is_clear(&grid, cast.from, at)
        {
            damage(sim, owner, id, 32 + cast.ad * 20 / 100);
            if kind == EntityKindV1::Champion {
                let mut slow = BuffV1::timed("mlbb_nolan_fracture_slow", 30);
                slow.move_speed_mult = -25;
                sim.entity_remove_buff(id, "mlbb_nolan_fracture_slow");
                sim.add_buff(id, &slow);
            }
        }
    }
    cast.cut += 1;
    if cast.cut < 3 {
        cast.next += 5;
        state.fracture = Some(cast);
        return;
    }
    let center = legal(&grid, cast.from, cast.aim, 16_000.);
    let dir = cast.aim;
    let cross = (-dir.1, dir.0);
    let rifts = [
        Rift::new(center, dir, now),
        Rift::new(step(center, cross, -3_000.), step(dir, cross, 0.65), now),
        Rift::new(step(center, cross, 3_000.), step(dir, cross, -0.65), now),
    ];
    plant(sim, state, owner, team, cast.ad, rifts.to_vec(), true);
    if let Some(e) = sim.get_entity(owner) {
        let at = point(&e);
        let aim = (-dir.0, -dir.1);
        let end = legal(&grid, at, aim, RETREAT_REACH);
        if distance(at, end) > 500. {
            state.motion = Some(Motion {
                end,
                aim,
                windup_end: now + 1,
                remaining: 11,
                ad: None,
                struck: BTreeSet::new(),
            });
        }
    }
}

#[derive(Clone, Copy)]
enum Cast {
    Basic,
    Expansion,
    Gauge,
    Fracture,
}

impl StableEffectType for Cast {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        let Some(e) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
            return;
        };
        let (at, team, ad) = (point(&e), e.team(), e.stat().attack);
        if granger::blocked(sim, owner, matches!(self, Self::Gauge)) {
            return;
        }
        let now = sim.tick();
        let key = entity_key_ro(sim, owner);
        let mut state = take(key);
        if matches!(self, Self::Basic) {
            if input.kind == InputTargetKindV1::Target.code() {
                basic(sim, &mut state, owner, team, at, ad, input.target_id);
            }
        } else if state.motion.is_none() && state.fracture.is_none() {
            if let Some(dir) = direction(sim, at, input) {
                match self {
                    Self::Expansion if state.spend() => {
                        voice(sim, owner, "skill", "mlbb_gusion_sfx_s1_throw", 4101);
                        cut(sim, &mut state, owner, team, at, dir, ad);
                    }
                    Self::Gauge => {
                        let aim_at = legal(&granger::ground(sim), at, dir, GAUGE_REACH);
                        if distance(at, aim_at) >= 2_000. && state.spend() {
                            voice(sim, owner, "skill2", "mlbb_gusion_sfx_s1_recast", 4102);
                            state.motion = Some(Motion {
                                end: aim_at,
                                aim: dir,
                                remaining: 11,
                                windup_end: now,
                                ad: Some(ad),
                                struck: BTreeSet::new(),
                            });
                            advance_motion(sim, &mut state, owner, team);
                        }
                    }
                    Self::Fracture => {
                        voice(sim, owner, "ult", "mlbb_gusion_sfx_ult", 4103);
                        state.fracture = Some(Fracture {
                            from: at,
                            aim: dir,
                            cut: 0,
                            next: now,
                            ad,
                        });
                        fracture_tick(sim, &mut state, owner, team);
                    }
                    _ => (),
                }
            }
        }
        save(key, state);
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        let ad = stat.attack;
        (
            match self {
                Self::Basic => ad,
                Self::Expansion => 55 + ad * 55 / 100,
                Self::Gauge => 25 + ad * 30 / 100,
                Self::Fracture => 3 * (32 + ad * 20 / 100),
            },
            0,
        )
    }
}

fn basic(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    team: usize,
    from: Point,
    ad: usize,
    target: usize,
) {
    let Some(victim) = sim
        .get_entity(target)
        .filter(|e| e.is_alive() && e.is_targetable() && e.team() != team)
    else {
        return;
    };
    let at = point(&victim);
    if distance(from, at) > 28_000. {
        return;
    }
    let shield = victim.shield();
    let target_kind = kind(&victim, team);
    let now = sim.tick();
    let Some(aim) = axis(from, at) else {
        sim.deal_damage_typed(
            owner,
            target,
            ad,
            DamageTypeV1::Ad,
            AttackTypeV1::BaseAttack,
        );
        return;
    };
    let grid = granger::ground(sim);
    let leap = state.leap.is_none()
        && now >= state.leap_at
        && target_kind.is_some()
        && !granger::blocked(sim, owner, true)
        && crate::path_is_clear(&grid, from, at);
    if leap {
        let to = legal(
            &grid,
            from,
            aim,
            (distance(from, at) - 12_000.).clamp(0., 10_000.),
        );
        if distance(from, to) >= 2_000.
            && sim.entity_set_pos(owner, world_u64(to.0), world_u64(to.1))
        {
            let effect = if aim.0 < 0. {
                "mlbb_nolan_leap_left"
            } else {
                "mlbb_nolan_leap_right"
            };
            view(sim, owner, effect, from);
        }
    }
    let raw = if leap { ad * 120 / 100 } else { ad };
    let receipt = if leap && shield < raw {
        Receipt::new(sim, target)
    } else {
        None
    };
    if sim.deal_damage_typed(
        owner,
        target,
        raw,
        DamageTypeV1::Ad,
        AttackTypeV1::BaseAttack,
    ) {
        voice(sim, owner, "basic", "mlbb_gusion_sfx_attack", 4100);
        if let Some(hit) = receipt {
            let pending = PendingLeap {
                hit,
                at,
                aim,
                ad,
                tick: now,
            };
            if pending.hit.landed(sim) {
                finish_leap(sim, state, owner, team, pending);
            } else {
                state.leap = Some(pending);
            }
        }
    }
}

fn finish_leap(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    team: usize,
    leap: PendingLeap,
) {
    state.leap_at = leap.tick + LEAP_DELAY;
    let rift = Rift::new(leap.at, leap.aim, sim.tick());
    trace(sim, owner, format_args!("leap contact at={:?}", leap.at));
    plant(sim, state, owner, team, leap.ad, vec![rift], false);
}

fn settle(sim: &mut StableSim<'_>, state: &mut State, owner: usize, team: usize) {
    let now = sim.tick();
    if let Some(leap) = state.leap.take() {
        if leap.hit.landed(sim) {
            finish_leap(sim, state, owner, team, leap);
        } else if now.saturating_sub(leap.tick) < 2 {
            state.leap = Some(leap);
        }
    }
    let mut waiting = std::mem::take(&mut state.refunds);
    for mut group in waiting.drain(..) {
        let floor = group.paid;
        group.hits.retain(|(hit, eligible)| {
            if hit.landed(sim) {
                group.paid = group.paid.max(*eligible);
                false
            } else {
                true
            }
        });
        state.replenish(group.paid.saturating_sub(floor) * 60);
        if !group.hits.is_empty() && group.paid < 18 && now.saturating_sub(group.tick) < 2 {
            state.refunds.push(group);
        }
    }
}

#[derive(Default)]
struct Passive {
    owner: Option<EntityKey>,
}

impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        let key = entity_key(sim, owner);
        if let Some(old) = self.owner.replace(key) {
            take(old);
        }
        states().insert(
            key,
            State {
                leap_at: sim.tick() + LEAP_DELAY,
                ..State::default()
            },
        );
    }

    fn on_dead(&mut self, _: &mut StableSim<'_>, _: usize) {
        if let Some(key) = self.owner.take() {
            take(key);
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
        if *damage > 0 {
            record_combat(sim, owner, target, target, *damage);
        }
    }

    fn on_damaged(
        &mut self,
        sim: &mut StableSim<'_>,
        _: usize,
        owner: usize,
        attacker: usize,
        damage: usize,
    ) {
        if damage > 0 {
            record_combat(sim, owner, attacker, owner, damage);
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let Some(e) = sim
            .get_entity(owner)
            .filter(|e| e.is_alive() && !sim.is_end())
        else {
            take(key);
            return;
        };
        let team = e.team();
        let now = sim.tick();
        let mut state = take(key);
        let elapsed = state.tick.map_or(0, |last| now.saturating_sub(last));
        if state.tick != Some(now) {
            state.tick = Some(now);
            state.replenish(elapsed.saturating_mul(REGEN));
            settle(sim, &mut state, owner, team);
            state.rifts.expire(now);
            advance_motion(sim, &mut state, owner, team);
            fracture_tick(sim, &mut state, owner, team);
            let mut due = std::mem::take(&mut state.rifts.bursts);
            for b in due.drain(..) {
                if b.tick <= now {
                    burst(sim, &mut state, owner, team, b);
                } else {
                    state.rifts.bursts.push(b);
                }
            }
            if now % 9 == 0 && visible_art(sim) {
                for r in &state.rifts.dormant {
                    view(
                        sim,
                        owner,
                        &format!("mlbb_nolan_rift_idle_{}", r.angle),
                        r.at,
                    );
                }
            }
        }
        save(key, state);
    }
}

fn record_combat(sim: &StableSim<'_>, owner: usize, other: usize, defender: usize, amount: usize) {
    if let Some(e) = sim
        .get_entity(other)
        .filter(|e| e.is_champion() && e.is_alive())
    {
        if sim.get_entity(owner).is_some_and(|n| e.team() != n.team())
            && sim
                .get_entity(defender)
                .is_some_and(|e| amount > e.shield())
        {
            states()
                .entry(entity_key_ro(sim, owner))
                .or_default()
                .leap_at = sim.tick() + LEAP_DELAY;
        }
    }
}

struct NolanAi;

impl StablePlayerAi for NolanAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_nolan_positioning".into()
    }
    fn priority(&self) -> i32 {
        100
    }
    fn matches(&self, input: &StableAiInit) -> bool {
        input.champion_name.to_ascii_lowercase().contains("nolan")
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player = ctx.player_id();
        let sim = ctx.sim()?;
        let caster = sim.get_player(player)?.champion()?;
        let (owner, from, team, now) = (caster.id(), point(&caster), caster.team(), sim.tick());
        let key = entity_key_ro(&sim, owner);
        let energy = states().get(&key).map_or(CAPACITY, |s| s.energy);
        let base = base.filter(|i| {
            energy >= COST
                || ![InputKindV1::Skill.code(), InputKindV1::Skill2.code()].contains(&i.kind)
        });
        let all = units(&sim);
        let Some(own) = all.iter().find(|u| u.id == owner) else {
            return base;
        };
        let Some(foe) = all
            .iter()
            .filter(|u| {
                u.champion
                    && u.alive
                    && u.targetable
                    && u.team != team
                    && sim.is_visible(team, u.id)
            })
            .min_by(|a, b| {
                distance(from, a.pos)
                    .total_cmp(&distance(from, b.pos))
                    .then(a.id.cmp(&b.id))
            })
        else {
            return base;
        };
        let Some(d) = axis(from, foe.pos) else {
            return base;
        };
        let reach = distance(from, foe.pos);
        let grid = granger::ground(&sim);
        if reach > 70_000. {
            return base;
        }
        let ready = |slot| {
            caster
                .cooldown(slot)
                .is_some_and(|c| c.unlocked && c.charges > 0 && c.remaining == 0)
        };
        let safe = |p| !crate::is_unsafe_tower_route(&all, own, p, 0.);
        let low_hp = own.hp * 100 <= own.max_hp * 42;
        let reverse = (-d.0, -d.1);
        let retreat = legal(&grid, from, reverse, RETREAT_REACH);
        let direction_input = |k, d: Point| {
            InputV1::action(
                k,
                InputTargetV1::dir(
                    (d.0 * 100_000.).round() as i64,
                    (d.1 * 100_000.).round() as i64,
                ),
            )
        };
        let pairing = |at, dir| {
            states()
                .get(&key)
                .is_some_and(|s| s.rifts.priority(now, Rift::new(at, dir, now)))
        };
        let option = if reach <= FRACTURE_REACH
            && ready(SkillSlotV1::Ult)
            && safe(retreat)
            && distance(from, retreat) >= 7_000.
            && (low_hp || foe.hp * 2 < foe.max_hp || pairing(foe.pos, d))
            && crate::path_is_clear(&grid, from, foe.pos)
        {
            Some(direction_input(InputKindV1::Ult, d))
        } else if energy >= COST
            && ready(SkillSlotV1::Skill2)
            && low_hp
            && reach <= 36_000.
            && safe(retreat)
            && distance(from, retreat) >= 7_000.
        {
            Some(direction_input(InputKindV1::Skill2, reverse))
        } else if energy >= COST
            && reach <= EXPANSION_REACH
            && ready(SkillSlotV1::Skill)
            && crate::path_is_clear(&grid, from, foe.pos)
            && (pairing(foe.pos, d) || energy >= 2 * COST)
        {
            Some(direction_input(InputKindV1::Skill, d))
        } else if energy >= 2 * COST
            && !low_hp
            && ready(SkillSlotV1::Skill2)
            && reach <= 52_000.
            && ready(SkillSlotV1::Skill)
            && safe(legal(&grid, from, d, GAUGE_REACH))
            && distance(from, legal(&grid, from, d, GAUGE_REACH)) >= 12_000.
        {
            Some(direction_input(InputKindV1::Skill2, d))
        } else {
            None
        };
        if let Some(input) = option.filter(|i| ctx.is_valid_input(i)) {
            return Some(input);
        }
        base.filter(|i| i.kind != InputKindV1::Skill2.code() && i.kind != InputKindV1::Ult.code())
    }
}

pub(crate) fn register(module: &mut StableMod) {
    module.add_native_passive(format!("mlbb_heroes:{ID}_passive"), Passive::default());
    for (slot, cast) in [
        ("attack", Cast::Basic),
        ("skill", Cast::Expansion),
        ("skill2", Cast::Gauge),
        ("ult", Cast::Fracture),
    ] {
        module.add_native_effect(format!("mlbb_heroes:{ID}_{slot}"), cast);
    }
    module.add_player_input_ai(NolanAi);
}

#[cfg(test)]
mod tests;
