//! Hayabusa's native effects, per-caster marks and shadow selection.
mod shadows;
mod shuriken;
#[cfg(test)]
mod tests;

use crate::{audio, entity_key, entity_key_ro, granger, sun, world_u64, EntityKey, Grid};
use mod_api_stable::*;
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, LazyLock, Mutex,
};

const ID: &str = "mlbb_hayabusa";
const S1: SkillSlotV1 = SkillSlotV1::Skill;
const S2: SkillSlotV1 = SkillSlotV1::Skill2;
const ENERGY_MAX: u8 = 100;
const MARK_LIFETIME: usize = 360;
const RADIUS: f64 = 43_000.;
const MARK_CAP: usize = 4;
const R_WINDUP: usize = 8;
const R_CADENCE: usize = 12;
const R_FINAL_HOLD: usize = 4;
const R_REACQUIRE: usize = 4;
const R_SWAP_DELAY: usize = 4;
const R_EXIT_BUDGET: usize = R_WINDUP + 5 * (R_CADENCE + R_REACQUIRE) + R_FINAL_HOLD + R_SWAP_DELAY + 18;
type Point = (f64, f64);

#[derive(Clone, Copy)]
struct Enemy {
    id: usize,
    kind: EntityKindV1,
    at: Point,
    hp: usize,
    shield: usize,
}

#[derive(Default)]
struct Marks {
    expires: Vec<usize>,
    last_added: Option<usize>,
}

impl Marks {
    fn count(&self, now: usize) -> usize {
        self.expires.iter().filter(|expiry| **expiry > now).count()
    }

    fn add(&mut self, now: usize) {
        if self.last_added == Some(now) {
            return;
        }
        self.expires.retain(|expiry| *expiry > now);
        if self.expires.len() == MARK_CAP {
            self.expires.remove(0);
        }
        self.expires.push(now + MARK_LIFETIME);
        self.last_added = Some(now);
    }

    fn spend(&mut self, now: usize) {
        self.expires.retain(|expiry| *expiry > now);
        if !self.expires.is_empty() {
            self.expires.remove(0);
        }
    }
}

struct State {
    shadow: shadows::Field,
    blades: Vec<shuriken::Flight>,
    marks: HashMap<usize, Marks>,
    ult: Option<Ultimate>,
    energy: u8,
    next_regen: usize,
    updated: Option<usize>,
    swap_after: usize,
    casts: [Option<usize>; 4],
    receipts: Vec<Receipt>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            shadow: shadows::Field::default(),
            blades: Vec::new(),
            marks: HashMap::new(),
            ult: None,
            energy: ENERGY_MAX,
            next_regen: 0,
            updated: None,
            swap_after: 0,
            casts: [None; 4],
            receipts: Vec::new(),
        }
    }
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);
static PACKETS: LazyLock<Mutex<HashMap<EntityKey, Vec<Witness>>>> = LazyLock::new(Mutex::default);
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_HAYABUSA_TRACE").is_some());

fn states() -> std::sync::MutexGuard<'static, HashMap<EntityKey, State>> {
    STATES.lock().unwrap_or_else(|e| e.into_inner())
}

fn trace(sim: &StableSim<'_>, owner: usize, msg: std::fmt::Arguments<'_>) {
    if *TRACE {
        crate::wlog(format!("HAYABUSA t={} owner={owner} {msg}", sim.tick()));
    }
}

fn point(e: &StableEntity<'_, '_>) -> Point {
    let (x, y) = e.pos();
    (x as f64, y as f64)
}

fn distance(a: Point, b: Point) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

fn direction(a: Point, b: Point) -> Option<Point> {
    let len = distance(a, b);
    (len > 1.).then(|| ((b.0 - a.0) / len, (b.1 - a.1) / len))
}

fn along(at: Point, dir: Point, len: f64) -> Point {
    (at.0 + dir.0 * len, at.1 + dir.1 * len)
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn rotate((x, y): Point, angle: f64) -> Point {
    let (sin, cos) = angle.sin_cos();
    (x * cos - y * sin, x * sin + y * cos)
}

fn crossing(at: Point, from: Point, to: Point, radius: f64) -> Option<f64> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let x = from.0 - at.0;
    let y = from.1 - at.1;
    let c = x * x + y * y - radius * radius;
    if c <= 0. {
        return Some(0.);
    }
    let a = dx * dx + dy * dy;
    if a <= 1. {
        return None;
    }
    let b = x * dx + y * dy;
    let disc = b * b - a * c;
    if disc < 0. {
        return None;
    }
    let t = (-b - disc.sqrt()) / a;
    (0. ..=1.).contains(&t).then_some(t)
}

fn pos(p: Point) -> InputTargetV1 {
    InputTargetV1::pos(world_u64(p.0), world_u64(p.1))
}

fn destination(input: InputTargetV1) -> Point {
    (input.x as f64, input.y as f64)
}

fn aim(sim: &StableSim<'_>, from: Point, input: InputTargetV1) -> Option<Point> {
    match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Pos => direction(from, destination(input)),
        InputTargetKindV1::Target => direction(from, point(&sim.get_entity(input.target_id)?)),
        InputTargetKindV1::Dir => direction((0., 0.), (input.dir_x as f64, input.dir_y as f64)),
        _ => None,
    }
}

fn footing(g: &Grid, p: Point) -> bool {
    const PAD: f64 = 3_000.;
    [(0., 0.), (PAD, 0.), (-PAD, 0.), (0., PAD), (0., -PAD)]
        .into_iter()
        .all(|d| !g.solid(p.0 + d.0, p.1 + d.1))
}

fn move_to(sim: &mut StableSim<'_>, owner: usize, at: Point) -> bool {
    sim.entity_set_pos(owner, world_u64(at.0), world_u64(at.1))
}

fn organic(kind: EntityKindV1) -> bool {
    matches!(
        kind,
        EntityKindV1::Champion
            | EntityKindV1::Minion
            | EntityKindV1::Jungle
            | EntityKindV1::Epic
            | EntityKindV1::Serpen
            | EntityKindV1::Summon
    )
}

fn camp(kind: EntityKindV1) -> bool {
    matches!(
        kind,
        EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen
    )
}

fn enemy(entity: StableEntity<'_, '_>, team: usize, structures: bool) -> Option<Enemy> {
    let kind = entity.kind()?;
    let structure = structures && matches!(kind, EntityKindV1::Tower | EntityKindV1::Nexus);
    (entity.team() != team
        && entity.is_alive()
        && (entity.is_targetable() || structure)
        && (organic(kind) || structure))
        .then(|| Enemy {
            id: entity.id(),
            kind,
            at: point(&entity),
            hp: entity.hp().0,
            shield: entity.shield(),
        })
}

fn targets<'a>(sim: &'a StableSim<'_>, team: usize) -> impl Iterator<Item = Enemy> + 'a {
    (0..sim.entity_count()).filter_map(move |i| enemy(sim.entity_at(i)?, team, false))
}

fn champions<'a>(sim: &'a StableSim<'_>, team: usize) -> impl Iterator<Item = Enemy> + 'a {
    (0..sim.champion_count())
        .filter_map(move |i| enemy(sim.get_entity(sim.champion_id_at(i))?, team, false))
        .filter(|e| e.kind == EntityKindV1::Champion)
}

fn first_champion(
    sim: &StableSim<'_>,
    team: usize,
    from: Point,
    to: Point,
    radius: f64,
) -> Option<(f64, Enemy)> {
    champions(sim, team)
        .filter_map(|e| crossing(e.at, from, to, radius).map(|t| (t, e)))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)))
}

fn pure_art(sim: &StableSim<'_>) -> bool {
    !matches!(
        sim.sim_origin()
            .and_then(|o| SimOriginKindV1::from_code(o.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    )
}

fn view(sim: &mut StableSim<'_>, owner: usize, track: &str, at: Point) {
    if pure_art(sim) {
        sim.play_view_effect(&format!("{ID}_{track}"), owner, &pos(at), 0, 0, 0);
    }
}

fn sound(sim: &mut StableSim<'_>, owner: usize, cue: usize, name: &str, at: Point) {
    if audio::voice_in_visible_match(sim) {
        audio::play_throttled_sfx(sim, owner, name, cue, &pos(at));
    }
}

fn slow(sim: &mut StableSim<'_>, victim: usize, name: &str, pct: i32, ticks: usize) {
    let mut buff = BuffV1::timed(name, ticks);
    buff.move_speed_mult = -pct;
    sim.entity_remove_buff(victim, name);
    sim.add_buff(victim, &buff);
}

fn cooldown(sim: &StableSim<'_>, owner: usize, slot: SkillSlotV1) -> Option<CooldownV1> {
    sim.get_entity(owner)?.cooldown(slot)
}

fn ready(sim: &StableSim<'_>, owner: usize, slot: SkillSlotV1) -> bool {
    cooldown(sim, owner, slot).is_some_and(|cd| cd.unlocked && cd.remaining == 0 && cd.charges > 0)
}

fn safe(sim: &StableSim<'_>, team: usize, from: Point, to: Point) -> bool {
    (0..sim.tower_count())
        .filter_map(|i| sim.get_entity(sim.tower_id_at(i)))
        .filter(|tower| tower.team() != team && tower.is_alive())
        .all(|tower| distance(to, point(&tower)) + 1. >= distance(from, point(&tower)).min(55_000.))
}

fn scorable(sim: &StableSim<'_>, team: usize, target: Enemy) -> bool {
    sim.is_visible(team, target.id)
}

#[derive(Clone, Copy)]
enum Hit {
    Basic,
    Shuriken,
    Skill,
    Ultimate,
}

struct Witness {
    target: EntityKey,
    tick: usize,
    ceiling: Arc<AtomicUsize>,
}

struct Receipt {
    target: Enemy,
    key: EntityKey,
    tick: usize,
    raw: usize,
    hit: Hit,
    ceiling: Arc<AtomicUsize>,
}

fn packets() -> std::sync::MutexGuard<'static, HashMap<EntityKey, Vec<Witness>>> {
    PACKETS.lock().unwrap_or_else(|e| e.into_inner())
}

impl Receipt {
    fn hp_after(&self, sim: &StableSim<'_>) -> Option<usize> {
        let id = self.target.id;
        if let Some(e) = sim.get_entity(id) {
            return (entity_key_ro(sim, id) == self.key).then(|| e.hp().0);
        }
        Some(0)
    }

    fn loss(&self, hp: usize) -> usize {
        let reported = self.ceiling.load(Ordering::Relaxed);
        let ceiling = if reported == usize::MAX {
            self.raw.saturating_sub(self.target.shield)
        } else {
            reported
        };
        self.target.hp.saturating_sub(hp).min(ceiling)
    }

    fn confirm(
        &self,
        sim: &mut StableSim<'_>,
        owner: usize,
        s: &mut State,
        hp: usize,
        loss: usize,
    ) {
        let id = self.target.id;
        let before = s.marks.get(&id).map_or(0, |m| m.count(self.tick));
        if hp > 0 {
            let marks = s.marks.entry(id).or_default();
            if matches!(self.hit, Hit::Ultimate) {
                marks.spend(self.tick);
            } else {
                marks.add(self.tick);
            }
        }
        if matches!(self.hit, Hit::Shuriken) {
            if self.target.kind == EntityKindV1::Champion || camp(self.target.kind) {
                s.energy = s.energy.saturating_add(10).min(ENERGY_MAX);
            }
            if hp > 0 {
                slow(sim, id, "mlbb_hayabusa_shuriken_slow", 30, 72);
            }
        }
        if !matches!(self.hit, Hit::Basic) {
            let heal = loss * 3 / 100;
            if heal > 0 && sim.get_entity(owner).is_some_and(|a| a.is_alive()) {
                sim.checked_heal(owner, owner, heal);
            }
        }
        if self.target.kind == EntityKindV1::Champion || matches!(self.hit, Hit::Ultimate) {
            let after = s.marks.get(&id).map_or(0, |m| m.count(sim.tick()));
            trace(sim, owner, format_args!("confirmed target={id} impact={} hp_loss={loss} marks={before}->{after} energy={}", self.tick, s.energy));
        }
    }
}

fn strike(
    sim: &mut StableSim<'_>,
    owner: usize,
    s: &mut State,
    target: Enemy,
    raw: usize,
    hit: Hit,
) -> usize {
    let now = sim.tick();
    let count = s.marks.get(&target.id).map_or(0, |m| m.count(now));
    let amount = raw * (100 + 5 * count) / 100;
    let ty = if matches!(hit, Hit::Basic) {
        AttackTypeV1::BaseAttack
    } else {
        AttackTypeV1::Skill
    };
    if !organic(target.kind) {
        sim.checked_deal_damage_typed(owner, target.id, amount, DamageTypeV1::Ad, ty);
        return 0;
    }
    let key = entity_key_ro(sim, target.id);
    let ceiling = Arc::new(AtomicUsize::new(usize::MAX));
    let owner_key = entity_key_ro(sim, owner);
    {
        let mut all = packets();
        let list = all.entry(owner_key).or_default();
        list.retain(|p| now.saturating_sub(p.tick) <= 2);
        list.push(Witness {
            target: key,
            tick: now,
            ceiling: Arc::clone(&ceiling),
        });
    }
    if !sim.checked_deal_damage_typed(owner, target.id, amount, DamageTypeV1::Ad, ty) {
        let mut all = packets();
        if let Some(list) = all.get_mut(&owner_key) {
            list.retain(|p| !Arc::ptr_eq(&p.ceiling, &ceiling));
        }
        return 0;
    }
    let hit = Receipt {
        target,
        key,
        tick: now,
        raw: amount,
        ceiling,
        hit,
    };
    let Some(hp) = hit.hp_after(sim) else {
        return 0;
    };
    let loss = hit.loss(hp);
    if loss > 0 {
        hit.confirm(sim, owner, s, hp, loss);
    } else {
        s.receipts.push(hit);
    }
    loss
}

fn settle(sim: &mut StableSim<'_>, owner: usize, s: &mut State) {
    let now = sim.tick();
    let mut spent: HashMap<(usize, usize, usize), usize> = HashMap::new();
    for hit in std::mem::take(&mut s.receipts) {
        let Some(hp) = hit.hp_after(sim) else {
            continue;
        };
        let budget = spent
            .entry((hit.target.id, hit.tick, hit.target.hp))
            .or_default();
        let loss = hit
            .loss(hp)
            .min(hit.target.hp.saturating_sub(hp).saturating_sub(*budget));
        if loss > 0 {
            *budget += loss;
            hit.confirm(sim, owner, s, hp, loss);
        } else if now.saturating_sub(hit.tick) < 2 {
            s.receipts.push(hit);
        }
    }
}

struct Ultimate {
    center: Point,
    last_legal: Point,
    last: Option<usize>,
    next: usize,
    hits: usize,
    ad: usize,
    seed: Option<usize>,
    opening_guard: bool,
    search_until: Option<usize>,
}

fn ult_target(s: &State, u: &Ultimate, now: usize, mut candidates: Vec<Enemy>) -> Option<Enemy> {
    candidates.sort_by_key(|e| e.id);
    let stacks = |e: &Enemy| s.marks.get(&e.id).map_or(0, |m| m.count(now));
    let preferred = candidates
        .iter()
        .copied()
        .filter(|e| stacks(e) > 0)
        .max_by_key(|e| {
            (
                stacks(e),
                e.id == u.seed.unwrap_or(usize::MAX),
                std::cmp::Reverse(e.id),
            )
        });
    preferred.or_else(|| {
        if candidates.len() > 1 {
            candidates.retain(|e| Some(e.id) != u.last);
        }
        candidates.get(u.hits % candidates.len().max(1)).copied()
    })
}

fn ult_step(sim: &mut StableSim<'_>, owner: usize, team: usize, s: &mut State) {
    let Some(mut u) = s.ult.take() else {
        return;
    };
    let now = sim.tick();
    if now < u.next {
        if u.hits == 0 && now + 1 == u.next && !u.opening_guard
            && targets(sim, team).any(|e| distance(e.at, u.center) <= RADIUS && scorable(sim, team, e))
        {
            u.opening_guard = sim.checked_entity_banish(owner, owner, 2, "", "");
            trace(sim, owner, format_args!("r_open_guard armed={}", u.opening_guard));
        }
        s.ult = Some(u);
        return;
    }
    let reason = if u.hits < 6 {
        let eligible = targets(sim, team)
            .filter(|e| distance(e.at, u.center) <= RADIUS && scorable(sim, team, *e))
            .collect();
        if let Some(target) = ult_target(s, &u, now, eligible) {
            if u.hits == 0 && !u.opening_guard && sim.checked_entity_banish(owner, owner, 2, "", "") {
                u.opening_guard = true;
                u.next = now + 1;
                s.ult = Some(u);
                return;
            }
            let span = if u.hits == 5 { R_FINAL_HOLD } else { R_CADENCE };
            if sim.checked_entity_banish(owner, owner, span, "", "") {
                let grid = granger::ground(sim);
                let side = if u.hits % 2 == 0 { 1. } else { -1. };
                for dir in [(side, 0.), (-side, 0.), (0., 1.), (0., -1.)] {
                    let near = along(target.at, dir, 9_000.);
                    if footing(&grid, near) && move_to(sim, owner, near) {
                        u.last_legal = near;
                        break;
                    }
                }
                let first = u.hits == 0;
                u.hits += 1;
                u.last = Some(target.id);
                u.next = now + span;
                u.search_until = None;
                let marked = s.marks.get(&target.id).is_some_and(|m| m.count(now) > 0);
                let raw = 18 + u.ad * 20 / 100 + if marked { 12 + u.ad * 15 / 100 } else { 0 };
                view(
                    sim,
                    owner,
                    if side > 0. { "cut_right" } else { "cut_left" },
                    target.at,
                );
                if first {
                    ult_voice(sim, owner, target.at);
                } else {
                    sound(sim, owner, 4384, "mlbb_gusion_sfx_s1_recast", target.at);
                }
                strike(sim, owner, s, target, raw, Hit::Ultimate);
                trace(
                    sim,
                    owner,
                    format_args!(
                        "r_slash={} target={} marked={marked} targetable={}",
                        u.hits,
                        target.id,
                        sim.get_entity(owner).is_some_and(|x| x.is_targetable())
                    ),
                );
                s.ult = Some(u);
                return;
            }
            trace(
                sim,
                owner,
                format_args!("r_protection_rejected hits={}", u.hits),
            );
            "protection_rejected"
        } else {
            if u.hits > 0 {
                let stop = *u.search_until.get_or_insert_with(|| {
                    trace(sim, owner, format_args!("r_reacquire hits={} until={}", u.hits, now + R_REACQUIRE));
                    now + R_REACQUIRE
                });
                if now < stop && sim.checked_entity_banish(owner, owner, 1, "", "") {
                    u.next = now + 1;
                    s.ult = Some(u);
                    return;
                }
            }
            "no_eligible_target"
        }
    } else { "complete" };
    sun::animate(sim, owner, "ult_reappear", 12);
    s.swap_after = now + R_SWAP_DELAY;
    trace(
        sim,
        owner,
        format_args!(
            "r_exit hits={} at={:?} targetable={} reason={reason}",
            u.hits,
            u.last_legal,
            sim.get_entity(owner).is_some_and(|x| x.is_targetable())
        ),
    );
}

fn ult_voice(sim: &mut StableSim<'_>, owner: usize, at: Point) {
    if audio::voice_in_visible_match(sim)
        && !audio::play_priority_voice(sim, owner, "mlbb_hayabusa_voice_ult")
    {
        sound(sim, owner, 4383, "mlbb_gusion_sfx_s1_recast", at);
    }
}

#[derive(Clone, Copy)]
enum Cast {
    Basic,
    Shuriken,
    Shadow,
    Kill,
}

impl StableEffectType for Cast {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        let Some(a) = sim.get_entity(owner).filter(|a| a.is_alive()) else {
            return;
        };
        let (from, team, ad) = (point(&a), a.team(), a.stat().attack);
        let key = entity_key(sim, owner);
        let mut s = states().remove(&key).unwrap_or_default();
        let now = sim.tick();
        let slot = *self as usize;
        if s.casts[slot].is_none_or(|last| now >= last + 8) && s.ult.is_none() {
            s.casts[slot] = Some(now);
            match self {
                Self::Basic => {
                    if let Some(target) = sim
                        .get_entity(input.target_id)
                        .and_then(|e| enemy(e, team, true))
                    {
                        if distance(from, target.at) <= 38_000. {
                            strike(sim, owner, &mut s, target, ad, Hit::Basic);
                            sound(sim, owner, 4380, "mlbb_gusion_sfx_attack", target.at);
                        }
                    }
                }
                Self::Shuriken => shuriken::cast(sim, owner, &mut s, from, ad, input),
                Self::Shadow => shadows::cast(sim, owner, &mut s, from, team, ad, input),
                Self::Kill => {
                    let seed = targets(sim, team)
                        .filter(|e| distance(e.at, from) <= RADIUS && scorable(sim, team, *e))
                        .max_by_key(|e| {
                            (
                                s.marks.get(&e.id).map_or(0, |m| m.count(now)),
                                e.kind == EntityKindV1::Champion,
                            )
                        })
                        .map(|e| e.id);
                    if seed.is_some() && !granger::blocked(sim, owner, true) {
                        s.ult = Some(Ultimate {
                            center: from,
                            last_legal: from,
                            last: None,
                            next: now + R_WINDUP,
                            hits: 0,
                            ad,
                            seed,
                            opening_guard: false,
                            search_until: None,
                        });
                        trace(
                            sim,
                            owner,
                            format_args!("r_windup seed={seed:?} energy={}", s.energy),
                        );
                    }
                }
            }
        }
        states().insert(key, s);
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (
            match self {
                Self::Basic => stat.attack,
                Self::Shuriken => 72 + stat.attack * 60 / 100,
                Self::Shadow => 40 + stat.attack * 30 / 100,
                Self::Kill => 6 * (18 + stat.attack * 20 / 100),
            },
            0,
        )
    }
}

#[derive(Default)]
struct Passive {
    key: Option<EntityKey>,
    deadline: usize,
}

impl Drop for Passive {
    fn drop(&mut self) {
        if let Some(key) = self.key {
            states().remove(&key);
            packets().remove(&key);
        }
    }
}

impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        let key = entity_key(sim, owner);
        let mut all = states();
        if let Some(old) = self.key.replace(key) {
            all.remove(&old);
        }
        let mut s = State {
            next_regen: sim.tick() + 60,
            ..State::default()
        };
        s.shadow.deadline = self.deadline;
        all.insert(key, s);
    }

    fn on_dead(&mut self, _: &mut StableSim<'_>, _: usize) {
        if let Some(key) = self.key.take() {
            if let Some(s) = states().remove(&key) {
                self.deadline = s.shadow.deadline;
            }
            packets().remove(&key);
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
        let owner = entity_key_ro(sim, owner);
        let victim = entity_key_ro(sim, target);
        let now = sim.tick();
        let witness = packets().get_mut(&owner).and_then(|list| {
            list.retain(|p| now.saturating_sub(p.tick) <= 2);
            let i = list.iter().position(|p| p.target == victim)?;
            Some(list.remove(i))
        });
        if let Some(witness) = witness {
            let shield = sim.get_entity(target).map_or(0, |e| e.shield());
            witness
                .ceiling
                .store(damage.saturating_sub(shield), Ordering::Relaxed);
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let Some(a) = sim.get_entity(owner).filter(|a| a.is_alive()) else {
            return;
        };
        let (at, team) = (point(&a), a.team());
        let now = sim.tick();
        if sim.is_end() {
            states().remove(&key);
            return;
        }
        let Some(mut s) = states().remove(&key) else {
            return;
        };
        if s.updated != Some(now) {
            s.updated = Some(now);
            if *TRACE && now % 300 == 0 {
                trace(
                    sim,
                    owner,
                    format_args!(
                        "update team={team} at={at:?} energy={} s1={:?} s2={:?} ult={:?}",
                        s.energy,
                        cooldown(sim, owner, S1).map(|cd| cd.remaining),
                        cooldown(sim, owner, S2).map(|cd| cd.remaining),
                        cooldown(sim, owner, SkillSlotV1::Ult).map(|cd| cd.remaining)
                    ),
                );
            }
            if now >= s.next_regen {
                s.energy = s.energy.saturating_add(10).min(ENERGY_MAX);
                s.next_regen = now + 60;
            }
            settle(sim, owner, &mut s);
            shadows::step(sim, owner, &mut s, at, team);
            shuriken::step(sim, owner, &mut s, at, team);
            ult_step(sim, owner, team, &mut s);
            s.marks.retain(|id, m| {
                m.count(now) > 0 && sim.get_entity(*id).is_some_and(|e| e.is_alive())
            });
            if pure_art(sim) && now % 4 == 0 {
                let earlier: Vec<_> = (0..sim.champion_count())
                    .map(|i| sim.champion_id_at(i))
                    .filter(|&id| id < owner)
                    .map(|id| entity_key_ro(sim, id))
                    .collect();
                for (&id, marks) in &s.marks {
                    if let Some(e) = sim.get_entity(id) {
                        let mut at = point(&e);
                        let row = {
                            let all = states();
                            earlier
                                .iter()
                                .filter(|key| {
                                    all.get(key)
                                        .and_then(|state| state.marks.get(&id))
                                        .is_some_and(|marks| marks.count(now) > 0)
                                })
                                .count()
                        };
                        at.1 = (at.1 - row as f64 * 12_000.).max(0.);
                        view(sim, owner, &format!("marks_{}", marks.count(now)), at);
                    }
                }
            }
        }
        states().insert(key, s);
    }
}

pub(crate) fn register(module: &mut StableMod) {
    for (slot, cast) in [
        ("attack", Cast::Basic),
        ("skill", Cast::Shuriken),
        ("skill2", Cast::Shadow),
        ("ult", Cast::Kill),
    ] {
        module.scoped().add_native_effect(format!("mlbb_heroes:{ID}_{slot}"), cast);
    }
    module.add_native_passive(format!("mlbb_heroes:{ID}_passive"), Passive::default());
    module.add_player_input_ai(shadows::HayabusaAi);
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
