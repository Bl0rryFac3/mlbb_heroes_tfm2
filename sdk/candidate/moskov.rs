//! Moskov's projectiles, first-contact knockback and champion-only ultimate reset.
use crate::{audio, entity_key, entity_key_ro, world_u64, EntityKey};
use mod_api_stable::*;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

type Point = (f64, f64);
const HASTE: &str = "mlbb_moskov_abyss_walker";
const REFUND: usize = 18;
const BLINK: f64 = 33_000.;
const S2_RANGE: f64 = 57_000.;
const REAR_RANGE: f64 = 40_000.;
const ULT_RANGE: f64 = 200_000.;
const PUSH_STEP: f64 = 5_000.;
const PUSH_TICKS: usize = 6;
const STUN: u64 = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shot {
    Basic,
    Rear,
    Misery,
    Destruction,
}

impl Shot {
    fn art(self) -> &'static str {
        match self {
            Self::Basic | Self::Rear => "mlbb_moskov_spear",
            Self::Misery => "mlbb_moskov_misery_spear",
            Self::Destruction => "mlbb_moskov_destruction_spear",
        }
    }

    fn contact(self) -> &'static str {
        match self {
            Self::Basic => "mlbb_heroes:mlbb_moskov_basic_contact",
            Self::Rear => "mlbb_heroes:mlbb_moskov_rear_contact",
            Self::Misery => "mlbb_heroes:mlbb_moskov_misery_contact",
            Self::Destruction => "mlbb_heroes:mlbb_moskov_destruction_contact",
        }
    }

    fn speed(self) -> u64 {
        if self == Self::Misery {
            9_000
        } else {
            8_000
        }
    }

    fn radius(self) -> u64 {
        if self == Self::Destruction {
            7_000
        } else {
            4_000
        }
    }

    fn damage(self, ad: usize) -> usize {
        match self {
            Self::Basic | Self::Rear => ad,
            Self::Misery => 80 + ad * 65 / 100,
            Self::Destruction => 150 + ad,
        }
    }

    fn attack_type(self) -> AttackTypeV1 {
        if self == Self::Basic {
            AttackTypeV1::BaseAttack
        } else {
            AttackTypeV1::Skill
        }
    }
}

#[derive(Clone, Copy)]
struct CastStats {
    ad: usize,
    level: usize,
    haste: bool,
}

struct Flight {
    kind: Shot,
    from: Point,
    direction: Point,
    stats: CastStats,
    target: Option<EntityKey>,
    until: usize,
    touched: HashSet<EntityKey>,
    champion_hit: bool,
}

struct Receipt {
    target: EntityKey,
    kind: EntityKindV1,
    flight: Flight,
    at: Point,
    tick: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Impact {
    Wall,
    Champion(usize),
}

struct Push {
    target: EntityKey,
    direction: Point,
    ad: usize,
    remaining: usize,
    previous: Point,
    pending: Option<(Impact, f64)>,
    issued: usize,
}

#[derive(Default)]
struct State {
    flights: Vec<Flight>,
    receipts: Vec<Receipt>,
    pierces: Vec<Receipt>,
    pushes: Vec<Push>,
    updated: Option<usize>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_MOSKOV_TRACE").is_some());

fn trace(line: impl FnOnce() -> String) {
    if *TRACE {
        crate::wlog(line());
    }
}

fn take(key: EntityKey) -> State {
    STATES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&key)
        .unwrap_or_default()
}

fn save(key: EntityKey, state: State) {
    if !state.flights.is_empty()
        || !state.receipts.is_empty()
        || !state.pierces.is_empty()
        || !state.pushes.is_empty()
    {
        STATES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, state);
    }
}

fn point(e: &StableEntity<'_, '_>) -> Point {
    let (x, y) = e.pos();
    (x as f64, y as f64)
}

fn shift(p: Point, d: Point, len: f64) -> Point {
    (p.0 + d.0 * len, p.1 + d.1 * len)
}

fn axis(from: Point, to: Point) -> Option<Point> {
    let (x, y) = (to.0 - from.0, to.1 - from.1);
    let len = x.hypot(y);
    (len >= 1.).then(|| (x / len, y / len))
}

fn projection(from: Point, d: Point, at: Point) -> (f64, f64) {
    let (x, y) = (at.0 - from.0, at.1 - from.1);
    (x * d.0 + y * d.1, (x * d.1 - y * d.0).abs())
}

fn aim(sim: &StableSim<'_>, from: Point, input: InputTargetV1) -> Option<Point> {
    match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Target => axis(from, point(&sim.get_entity(input.target_id)?)),
        InputTargetKindV1::Pos => axis(from, (input.x as f64, input.y as f64)),
        InputTargetKindV1::Dir => axis((0., 0.), (input.dir_x as f64, input.dir_y as f64)),
        _ => None,
    }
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

fn foe(sim: &StableSim<'_>, team: usize, id: usize, basic: bool) -> Option<(EntityKindV1, Point)> {
    let e = sim.get_entity(id)?;
    let kind = e.kind()?;
    let structure = matches!(kind, EntityKindV1::Tower | EntityKindV1::Nexus);
    (e.is_alive()
        && e.team() != team
        && (e.is_targetable() || basic && structure)
        && (organic(kind) || basic && structure))
        .then(|| (kind, point(&e)))
}

fn combat_voice(sim: &mut StableSim<'_>, owner: usize, slot: &str) {
    if audio::voice_in_visible_match(sim) {
        let cue = format!("mlbb_moskov_voice_{slot}");
        if slot == "basic" {
            audio::play_voice(sim, owner, &cue);
        } else {
            audio::play_priority_voice(sim, owner, &cue);
        }
    }
}

fn view(sim: &mut StableSim<'_>, owner: usize, name: &str, at: Point) {
    if !matches!(
        sim.sim_origin()
            .and_then(|origin| SimOriginKindV1::from_code(origin.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    ) {
        sim.play_view_effect(
            name,
            owner,
            &InputTargetV1::pos(world_u64(at.0), world_u64(at.1)),
            0,
            0,
            0,
        );
    }
}

fn trail(sim: &mut StableSim<'_>, owner: usize, at: Point, direction: Point) {
    let (dx, dy) = direction;
    let angle = ((dy.atan2(dx) * 24. / std::f64::consts::TAU).round() as i32).rem_euclid(24);
    view(
        sim,
        owner,
        &format!("mlbb_moskov_departure_{angle}"),
        (at.0, at.1 - 17_000.),
    );
}

fn spawn(
    sim: &mut StableSim<'_>,
    owner: usize,
    kind: Shot,
    flight: Flight,
    muzzle: Point,
    to: Point,
) -> bool {
    let Some(team) = sim.get_entity(owner).map(|e| e.team()) else {
        return false;
    };
    let key = entity_key(sim, owner);
    let mut state = take(key);
    let target = flight.target.map(|e| e.entity_id);
    state.flights.push(flight);
    save(key, state);
    let ok = sim.spawn_projectile(
        kind.art(),
        kind.contact(),
        &ProjectileSpawnV1 {
            caster_id: owner,
            team,
            x: world_u64(muzzle.0),
            y: world_u64(muzzle.1),
            radius: kind.radius(),
            speed: kind.speed(),
            move_kind: if target.is_some() {
                ProjectileMoveKindV1::Target
            } else {
                ProjectileMoveKindV1::Linear
            }
            .code(),
            target_id: target.unwrap_or_default(),
            target_x: world_u64(to.0),
            target_y: world_u64(to.1),
            penetrate: target.is_none(),
            attack_type: kind.attack_type().code(),
            casting_type: CastingTypeV1::Targeting.code(),
            casting_target: if kind == Shot::Basic {
                CastingTargetV1::Enemy
            } else {
                CastingTargetV1::EnemyWithoutTower
            }
            .code(),
        },
    );
    if !ok {
        let mut state = take(key);
        if let Some(i) = state.flights.iter().rposition(|f| f.kind == kind) {
            state.flights.remove(i);
        }
        save(key, state);
    }
    ok
}

fn cast_shot(sim: &mut StableSim<'_>, owner: usize, input: InputTargetV1, kind: Shot) {
    let Some(e) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
        return;
    };
    let from = point(&e);
    let stats = CastStats {
        ad: e.stat().attack,
        level: e.level(),
        haste: crate::has_named_buff(sim, owner, HASTE),
    };
    let (to, target, direction, muzzle_offset) = if kind == Shot::Destruction {
        let Some(direction) = aim(sim, from, input) else {
            return;
        };
        (shift(from, direction, ULT_RANGE), None, direction, 13_000.)
    } else {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let id = input.target_id;
        let Some((class, to)) = foe(sim, e.team(), id, kind == Shot::Basic) else {
            return;
        };
        if kind == Shot::Misery && class != EntityKindV1::Champion {
            return;
        }
        let direction = axis(from, to).unwrap_or((1., 0.));
        let offset = (crate::distance(from, to) / 2.).min(10_000.);
        (to, Some(entity_key(sim, id)), direction, offset)
    };
    let now = sim.tick();
    let flight = Flight {
        kind,
        from,
        direction,
        stats,
        target,
        until: now + 90,
        touched: HashSet::new(),
        champion_hit: false,
    };
    if spawn(
        sim,
        owner,
        kind,
        flight,
        shift(from, direction, muzzle_offset),
        to,
    ) {
        combat_voice(
            sim,
            owner,
            match kind {
                Shot::Basic => "basic",
                Shot::Misery => "skill2",
                _ => "ult",
            },
        );
        trace(|| {
            format!(
                "MOSKOV release {kind:?} tick={now} caster={owner} target={:?} range={:.0}",
                target.map(|e| e.entity_id),
                crate::distance(from, to)
            )
        });
    }
}

fn rear_damage(stats: CastStats) -> usize {
    let pct = 60 + 2 * stats.level.saturating_sub(1).min(14) + if stats.haste { 10 } else { 0 };
    stats.ad * pct / 100
}

fn rear_eligible(from: Point, direction: Point, at: Point, radius: f64) -> bool {
    let (ahead, side) = projection(from, direction, at);
    ahead > 1. && ahead <= REAR_RANGE && side <= radius + Shot::Rear.radius() as f64
}

fn begin_rear(sim: &mut StableSim<'_>, owner: usize, receipt: Receipt) {
    let from = receipt.at;
    let mut flight = receipt.flight;
    // Continue from primary contact along the bearing of the incoming spear.
    flight.direction = axis(flight.from, from).unwrap_or(flight.direction);
    flight.kind = Shot::Rear;
    flight.from = from;
    flight.target = None;
    flight.touched.clear();
    flight.touched.insert(receipt.target);
    flight.until = sim.tick() + 10;
    let to = shift(from, flight.direction, REAR_RANGE);
    let start = shift(from, flight.direction, 1_000.);
    spawn(sim, owner, Shot::Rear, flight, start, to);
}

fn ultimate_contact(flight: &mut Flight, champ: bool) -> (usize, bool) {
    let raw = Shot::Destruction.damage(flight.stats.ad);
    let damage = if flight.champion_hit {
        raw * 110 / 100
    } else {
        raw
    };
    let first = champ && !flight.champion_hit;
    flight.champion_hit |= champ;
    (damage, first)
}

impl StableEffectType for Shot {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let Some(team) = sim
            .get_entity(owner)
            .filter(|e| e.is_alive())
            .map(|e| e.team())
        else {
            return;
        };
        let id = input.target_id;
        let Some((kind, at)) = foe(sim, team, id, *self == Shot::Basic) else {
            return;
        };
        let target = entity_key(sim, id);
        let key = entity_key_ro(sim, owner);
        let now = sim.tick();
        let mut state = take(key);
        let Some(index) = state.flights.iter().position(|f| {
            f.kind == *self
                && now < f.until
                && f.target.is_none_or(|t| t == target)
                && !f.touched.contains(&target)
                && (*self != Shot::Rear
                    || f.touched.len() < 3
                        && rear_eligible(
                            f.from,
                            f.direction,
                            at,
                            sim.get_entity(id).map_or(0., |e| e.radius() as f64),
                        ))
        }) else {
            save(key, state);
            return;
        };

        let (damage, first_champion, origin, ad) = match self {
            Self::Basic | Self::Misery => {
                let flight = state.flights.remove(index);
                let damage = self.damage(flight.stats.ad);
                let origin = flight.from;
                let ad = flight.stats.ad;
                if *self == Self::Basic && organic(kind) {
                    state.receipts.push(Receipt {
                        target,
                        kind,
                        flight,
                        at,
                        tick: now,
                    });
                }
                (damage, false, origin, ad)
            }
            Self::Rear | Self::Destruction => {
                let flight = &mut state.flights[index];
                flight.touched.insert(target);
                let (damage, first) = if *self == Self::Rear {
                    (rear_damage(flight.stats), false)
                } else {
                    ultimate_contact(flight, kind == EntityKindV1::Champion)
                };
                (damage, first, flight.from, flight.stats.ad)
            }
        };

        save(key, state);
        sim.checked_deal_damage(owner, id, damage, 0, self.attack_type());
        trace(|| {
            format!("MOSKOV contact {self:?} tick={now} caster={owner} target={id} kind={kind:?} raw={damage} first={first_champion}")
        });
        if *self == Self::Misery && kind == EntityKindV1::Champion {
            begin_push(sim, owner, target, origin, ad);
        }
        if *self == Self::Destruction && kind == EntityKindV1::Champion {
            let duration = (45. + 45. * (crate::distance(origin, at) / ULT_RANGE).min(1.)) as usize;
            let mut slow = BuffV1::timed("mlbb_moskov_destruction_slow", duration);
            slow.move_speed_mult = -30;
            sim.entity_remove_buff(id, slow.name());
            sim.add_buff(id, &slow);
            if first_champion {
                sim.entity_reduce_cooldown(owner, SkillSlotV1::Skill, 9_999);
            }
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (self.damage(stat.attack), 0)
    }
}

fn blink_destination(grid: &crate::Grid, from: Point, d: Point, length: f64) -> Option<Point> {
    // This is a blink. Cross thin terrain where the far endpoint is on legal ground.
    (0..=(length / 1_000.) as usize)
        .map(|i| shift(from, d, length - i as f64 * 1_000.))
        .find(|&(x, y)| !grid.solid(x, y) && crate::distance(from, (x, y)) >= 3_000.)
}

fn blink(sim: &mut StableSim<'_>, owner: usize, input: InputTargetV1) {
    let Some(e) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
        return;
    };
    if crate::granger::blocked(sim, owner, true) {
        return;
    }
    let from = point(&e);
    let Some(d) = aim(sim, from, input) else {
        return;
    };
    let length = if input.kind == InputTargetKindV1::Pos.code() {
        crate::distance(from, (input.x as f64, input.y as f64)).min(BLINK)
    } else {
        BLINK
    };
    let Some(to) = blink_destination(&crate::granger::ground(sim), from, d, length) else {
        return;
    };
    if !sim.entity_set_pos(owner, world_u64(to.0), world_u64(to.1)) {
        return;
    }
    let mut buff = BuffV1::timed(HASTE, 150);
    buff.attack_speed_mult = 25;
    sim.entity_remove_buff(owner, HASTE);
    sim.add_buff(owner, &buff);
    trail(sim, owner, from, d);
    view(sim, owner, "mlbb_moskov_arrival", (to.0, to.1 - 13_000.));
    combat_voice(sim, owner, "skill");
    trace(|| {
        format!(
            "MOSKOV release Walker tick={} caster={owner} from={from:?} to={to:?}",
            sim.tick()
        )
    });
}

fn immune(e: &StableEntity<'_, '_>) -> bool {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .any(|b| b.cc_immune)
}

fn circle_entry(from: Point, direction: Point, at: Point, radius: f64, reach: f64) -> Option<f64> {
    let (along, side) = projection(from, direction, at);
    if along <= 0. || side > radius {
        return None;
    }
    let entry = (along - (radius * radius - side * side).sqrt()).max(0.);
    (entry <= reach).then_some(entry)
}

fn collision<'a>(
    grid: &crate::Grid,
    foes: impl IntoIterator<Item = &'a crate::UnitSnap>,
    team: usize,
    target: usize,
    from: Point,
    direction: Point,
    reach: f64,
) -> Option<(Impact, f64)> {
    let steps = (reach / 500.).ceil().max(1.) as usize;
    let wall = (0..=steps)
        .map(|i| i as f64 * reach / steps as f64)
        .find(|&travel| {
            let edge = shift(from, direction, travel + 4_000.);
            grid.solid(edge.0, edge.1)
        })
        .map(|travel| (Impact::Wall, travel));

    foes.into_iter()
        .filter(|u| u.id != target && u.team != team && u.champion && u.alive && u.targetable)
        .filter_map(|u| {
            circle_entry(
                from,
                direction,
                u.pos,
                (u.radius + 4_000.).min(15_000.),
                reach,
            )
            .map(|at| (Impact::Champion(u.id), at))
        })
        .fold(wall, |first, candidate| {
            if first.is_none_or(|(hit, at)| {
                candidate.1 < at
                    || candidate.1 == at
                        && matches!((candidate.0, hit),
                    (Impact::Champion(a), Impact::Champion(b)) if a < b)
            }) {
                Some(candidate)
            } else {
                first
            }
        })
}

fn apply_impact(sim: &mut StableSim<'_>, owner: usize, push: &Push, hit: Impact, at: Point) {
    let id = push.target.entity_id;
    if let Impact::Champion(other) = hit {
        for target in [id, other] {
            sim.checked_deal_damage(
                owner,
                target,
                38 + push.ad * 35 / 100,
                0,
                AttackTypeV1::Skill,
            );
        }
        if sim.get_entity(other).is_some_and(|e| !immune(&e)) {
            sim.checked_apply_cc(owner, other, &CcV1::stun(STUN));
        }
    }
    sim.checked_apply_cc(owner, id, &CcV1::stun(STUN));
    view(sim, owner, "mlbb_moskov_collision", (at.0, at.1 - 13_000.));
    trace(|| {
        format!(
            "MOSKOV impact {hit:?} tick={} caster={owner} victim={id}",
            sim.tick()
        )
    });
}

fn issue_step(
    sim: &mut StableSim<'_>,
    owner: usize,
    push: &mut Push,
    from: Point,
    team: usize,
) -> bool {
    push.pending = collision(
        &crate::granger::ground(sim),
        &crate::units(sim),
        team,
        push.target.entity_id,
        from,
        push.direction,
        PUSH_STEP,
    );
    let length = push.pending.map_or(PUSH_STEP, |(_, travel)| travel);
    if length < 500. {
        if let Some((hit, _)) = push.pending {
            apply_impact(sim, owner, push, hit, from);
        }
        return false;
    }
    let mut move_cc = CcV1::of_kind(CcKindV1::ForceMove, 1);
    move_cc.dx = (push.direction.0 * length).round() as i64;
    move_cc.dy = (push.direction.1 * length).round() as i64;
    move_cc.speed = length.round() as u64;
    sim.checked_apply_cc(owner, push.target.entity_id, &move_cc);
    push.previous = from;
    push.issued = sim.tick();
    push.remaining -= 1;
    true
}

fn begin_push(sim: &mut StableSim<'_>, owner: usize, target: EntityKey, from: Point, ad: usize) {
    let Some((caster, e)) = sim.get_entity(owner).zip(sim.get_entity(target.entity_id)) else {
        return;
    };
    if !e.is_alive()
        || immune(&e)
        || (0..e.cc_count()).filter_map(|i| e.cc_at(i)).any(|cc| {
            matches!(
                CcKindV1::from_code(cc.kind),
                Some(CcKindV1::ForceMove | CcKindV1::Airborne)
            )
        })
    {
        return;
    }
    let at = point(&e);
    let team = caster.team();
    let Some(direction) = axis(from, at).or_else(|| axis(point(&caster), at)) else {
        return;
    };
    let mut push = Push {
        target,
        direction,
        ad,
        remaining: PUSH_TICKS,
        previous: at,
        pending: None,
        issued: sim.tick(),
    };
    if issue_step(sim, owner, &mut push, at, team) {
        let key = entity_key_ro(sim, owner);
        let mut state = take(key);
        state.pushes.push(push);
        save(key, state);
    }
}

fn advance_push(sim: &mut StableSim<'_>, owner: usize, push: &mut Push, team: usize) -> bool {
    let id = push.target.entity_id;
    let Some(e) = sim
        .get_entity(id)
        .filter(|e| e.is_alive() && e.team() != team && !immune(e))
    else {
        return false;
    };
    if entity_key_ro(sim, id) != push.target {
        return false;
    }
    if sim.tick() == push.issued {
        return true;
    }
    let at = point(&e);
    let (ahead, side) = projection(push.previous, push.direction, at);
    if let Some((hit, expected)) = push.pending {
        let contact = match hit {
            Impact::Wall => ahead >= expected - 1_000.,
            Impact::Champion(other) => foe(sim, team, other, false).is_some_and(|(kind, pos)| {
                kind == EntityKindV1::Champion
                    && crate::distance(at, pos)
                        <= sim.get_entity(other).map_or(12_000., |enemy| {
                            (enemy.radius() as f64 + 4_000.).min(15_000.)
                        }) + 900.
            }),
        };
        if side <= 2_000. && ahead >= -500. && contact {
            apply_impact(sim, owner, push, hit, at);
            return false;
        }
    }
    push.remaining > 0 && ahead >= 500. && side <= 2_000. && issue_step(sim, owner, push, at, team)
}

#[derive(Clone, Copy)]
struct Passive;
impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(*self)
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        take(entity_key(sim, owner));
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, owner: usize) {
        take(entity_key_ro(sim, owner));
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
        let receipt = state
            .receipts
            .iter()
            .position(|r| r.target == target && now <= r.tick + 1)
            .map(|index| state.receipts.remove(index));
        if let Some(receipt) = receipt {
            state.pierces.push(receipt);
            if *damage > 0 {
                for slot in [SkillSlotV1::Skill, SkillSlotV1::Skill2] {
                    sim.entity_reduce_cooldown(owner, slot, REFUND);
                }
            }
            trace(|| {
                format!("MOSKOV resolved Basic tick={now} caster={owner} target={} kind={:?} damage={damage}",
                target.entity_id, state.pierces.last().unwrap().kind)
            });
        }
        save(key, state);
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let mut state = take(key);
        let Some(team) = sim
            .get_entity(owner)
            .filter(|e| e.is_alive() && !sim.is_end())
            .map(|e| e.team())
        else {
            return;
        };
        let now = sim.tick();
        if state.updated == Some(now) {
            save(key, state);
            return;
        }
        state.updated = Some(now);
        state.flights.retain(|f| now < f.until);
        // Some shields absorb the whole hit before the engine runs on_attack.
        // The spear still leaves primary contact, without a confirmed-damage refund.
        let mut index = 0;
        while index < state.receipts.len() {
            if now > state.receipts[index].tick + 1 {
                state.pierces.push(state.receipts.remove(index));
            } else {
                index += 1;
            }
        }
        let pierces = std::mem::take(&mut state.pierces);
        let mut pushes = std::mem::take(&mut state.pushes);
        save(key, state);
        for receipt in pierces {
            begin_rear(sim, owner, receipt);
        }
        pushes.retain_mut(|push| advance_push(sim, owner, push, team));
        if !pushes.is_empty() {
            let mut state = take(key);
            state.pushes.extend(pushes);
            save(key, state);
        }
    }
}

#[derive(Clone, Copy)]
enum Cast {
    Projectile(Shot),
    Blink,
}

impl StableEffectType for Cast {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        match self {
            Cast::Blink => blink(sim, owner, input),
            Cast::Projectile(shot) => cast_shot(sim, owner, input, *shot),
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        match self {
            Cast::Blink => (0, 0),
            Cast::Projectile(shot) => shot.expected_damage(stat),
        }
    }
}

fn dir_input(kind: InputKindV1, d: Point) -> InputV1 {
    InputV1::action(
        kind,
        InputTargetV1::dir(
            (d.0 * 100_000.).round() as i64,
            (d.1 * 100_000.).round() as i64,
        ),
    )
}

fn ready(caster: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    caster
        .cooldown(slot)
        .is_some_and(|c| c.unlocked && c.charges > 0 && c.remaining == 0)
}

struct MoskovAi;
impl StablePlayerAi for MoskovAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_moskov_positioning".into()
    }
    fn priority(&self) -> i32 {
        100
    }
    fn matches(&self, input: &StableAiInit) -> bool {
        input.champion_name.to_ascii_lowercase().contains("moskov")
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player_id = ctx.player_id();
        let action = (|| {
            let sim = ctx.sim()?;
            let caster = sim.get_player(player_id)?.champion()?;
            let from = point(&caster);
            let team = caster.team();
            let units = crate::units(&sim);
            let own = units.iter().find(|u| u.id == caster.id())?;
            let foes: Vec<_> = units
                .iter()
                .filter(|u| {
                    u.champion
                        && u.team != team
                        && u.alive
                        && u.targetable
                        && sim.is_visible(team, u.id)
                })
                .collect();
            let near = foes.iter().copied().min_by(|a, b| {
                crate::distance(from, a.pos)
                    .total_cmp(&crate::distance(from, b.pos))
                    .then(a.id.cmp(&b.id))
            })?;
            let grid = crate::granger::ground(&sim);
            let distance = crate::distance(from, near.pos);
            let pin = |position, enemy: &crate::UnitSnap| {
                crate::distance(position, enemy.pos) <= S2_RANGE
                    && axis(position, enemy.pos).is_some_and(|d| {
                        collision(
                            &grid,
                            foes.iter().copied(),
                            team,
                            enemy.id,
                            enemy.pos,
                            d,
                            PUSH_STEP * PUSH_TICKS as f64,
                        )
                        .is_some()
                    })
            };
            let misery_ready = ready(&caster, SkillSlotV1::Skill2);
            if misery_ready {
                let priority_target = foes.iter().copied().find(|enemy| pin(from, enemy));
                if let Some(target) = priority_target.or((distance <= 24_000.).then_some(near)) {
                    return Some(InputV1::action(
                        InputKindV1::Skill2,
                        InputTargetV1::target(target.id),
                    ));
                }
            }
            if ready(&caster, SkillSlotV1::Skill)
                && !crate::granger::blocked(&sim, caster.id(), true)
            {
                let aim = axis(from, near.pos)?;
                let healthy = own.hp * 100 > own.max_hp * 65;
                let safe_blink = |d| {
                    blink_destination(&grid, from, d, BLINK).filter(|to| {
                        !crate::is_unsafe_tower_route(&units, own, *to, 0.)
                            && foes
                                .iter()
                                .all(|foe| crate::distance(foe.pos, *to) >= 25_000.)
                    })
                };
                let retreat = distance < 32_000. && !healthy;
                let engage = (63_000. ..=85_000.).contains(&distance) && healthy;
                if retreat || engage {
                    let d = if retreat { (-aim.0, -aim.1) } else { aim };
                    if safe_blink(d).is_some() {
                        return Some(dir_input(InputKindV1::Skill, d));
                    }
                } else if healthy && misery_ready && distance <= 65_000. {
                    for d in [(-aim.1, aim.0), (aim.1, -aim.0)] {
                        if safe_blink(d).is_some_and(|to| pin(to, near)) {
                            return Some(dir_input(InputKindV1::Skill, d));
                        }
                    }
                }
            }
            if !ready(&caster, SkillSlotV1::Ult) {
                return None;
            }
            let kill = Shot::Destruction.damage(caster.stat().attack) * 65 / 100;
            foes.iter()
                .filter_map(|enemy| {
                    let d = axis(from, enemy.pos)?;
                    if crate::distance(from, enemy.pos) > ULT_RANGE {
                        return None;
                    }
                    let count = foes
                        .iter()
                        .filter(|other| {
                            let (along, lateral) = projection(from, d, other.pos);
                            (0. ..=ULT_RANGE).contains(&along) && lateral <= other.radius + 7_000.
                        })
                        .count();
                    (count >= 2 || enemy.hp <= kill).then_some((
                        count,
                        std::cmp::Reverse(enemy.hp),
                        std::cmp::Reverse(enemy.id),
                        d,
                    ))
                })
                .max_by_key(|&(count, hp, id, _)| (count, hp, id))
                .map(|(_, _, _, d)| dir_input(InputKindV1::Ult, d))
        })();
        action
            .filter(|i| ctx.is_valid_input(i))
            .or(base.filter(|i| {
                !matches!(
                    InputKindV1::from_code(i.kind),
                    Some(InputKindV1::Skill | InputKindV1::Skill2 | InputKindV1::Ult)
                )
            }))
    }
}

pub(crate) fn register(module: &mut StableMod) {
    module.add_native_passive("mlbb_heroes:mlbb_moskov_passive", Passive);
    module.add_player_input_ai(MoskovAi);
    for shot in [Shot::Basic, Shot::Rear, Shot::Misery, Shot::Destruction] {
        module.scoped().add_native_effect(shot.contact(), shot);
    }
    for (slot, effect) in [
        ("attack", Cast::Projectile(Shot::Basic)),
        ("skill", Cast::Blink),
        ("skill2", Cast::Projectile(Shot::Misery)),
        ("ult", Cast::Projectile(Shot::Destruction)),
    ] {
        module.scoped().add_native_effect(format!("mlbb_heroes:mlbb_moskov_{slot}"), effect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hanzo::tests::{add_unit, Host};

    fn host() -> Host {
        let mut host = Host::new();
        host.capture_projectiles = true;
        host
    }

    fn update(host: &mut Host) {
        host.now += 1;
        host.sim(|sim| Passive.on_update(sim, 0, 1, 1));
    }

    #[test]
    fn basic_uses_native_packet_and_single_refund_with_two_rear_contacts() {
        for kind in [
            EntityKindV1::Champion,
            EntityKindV1::Minion,
            EntityKindV1::Jungle,
            EntityKindV1::Epic,
        ] {
            let mut host = host();
            host.set_unit_position(2, (260_000, 200_000));
            host.set_unit_kind(2, kind);
            for (id, at) in [(3, 275_000), (4, 284_000), (5, 292_000)] {
                add_unit(&mut host, id, EntityKindV1::Minion, 1, (at, 200_000));
            }
            add_unit(&mut host, 6, EntityKindV1::Champion, 1, (284_000, 220_000));
            host.sim(|sim| cast_shot(sim, 1, InputTargetV1::target(2), Shot::Basic));
            assert!(host.damage_packets().is_empty());
            assert_eq!(host.projectiles[0].2.target_id, 2);
            assert_eq!(
                host.projectiles[0].2.move_kind,
                ProjectileMoveKindV1::Target.code()
            );
            host.sim(|sim| {
                for _ in 0..2 {
                    Shot::Basic.apply(sim, 0, 1, InputTargetV1::target(2));
                    Passive.on_attack(sim, 0, 1, 2, &mut 110);
                }
            });
            assert_eq!(
                host.cooldown_reductions,
                vec![
                    (1, SkillSlotV1::Skill.code(), REFUND),
                    (1, SkillSlotV1::Skill2.code(), REFUND)
                ]
            );
            update(&mut host);
            assert_eq!(
                host.projectiles[1].2.move_kind,
                ProjectileMoveKindV1::Linear.code()
            );
            assert!(host.projectiles[1].2.penetrate);
            host.sim(|sim| {
                for id in [2, 6, 3, 3, 4, 5] {
                    Shot::Rear.apply(sim, 0, 1, InputTargetV1::target(id));
                    Passive.on_attack(sim, 0, 1, id, &mut 66);
                }
            });
            let base = AttackTypeV1::BaseAttack.code();
            let skill = AttackTypeV1::Skill.code();
            assert_eq!(
                host.damage_packets(),
                &[(2, 110, base, 0), (3, 74, skill, 0), (4, 74, skill, 0)]
            );
            assert_eq!(host.cooldown_reductions.len(), 2);
        }
    }

    #[test]
    fn shielded_hit_can_pierce_and_structures_never_refund() {
        let mut host = host();
        host.set_test_shield(2, 500);
        host.sim(|sim| {
            cast_shot(sim, 1, InputTargetV1::target(2), Shot::Basic);
            Shot::Basic.apply(sim, 0, 1, InputTargetV1::target(2));
        });
        update(&mut host);
        update(&mut host);
        assert_eq!(host.projectiles.len(), 2);
        assert!(host.cooldown_reductions.is_empty());

        host.set_unit_kind(2, EntityKindV1::Tower);
        host.sim(|sim| {
            cast_shot(sim, 1, InputTargetV1::target(2), Shot::Basic);
            Shot::Basic.apply(sim, 0, 1, InputTargetV1::target(2));
            Passive.on_attack(sim, 0, 1, 2, &mut 20);
        });
        update(&mut host);
        assert_eq!(host.projectiles.len(), 3);
        assert!(host.cooldown_reductions.is_empty());
    }

    #[test]
    fn ultimate_passes_minion_refreshes_once_and_keeps_ultimate_cooldown() {
        let mut host = host();
        host.set_unit_kind(2, EntityKindV1::Minion);
        add_unit(&mut host, 3, EntityKindV1::Champion, 1, (241_000, 200_000));
        add_unit(&mut host, 4, EntityKindV1::Champion, 1, (280_000, 200_000));
        host.sim(|sim| {
            cast_shot(sim, 1, InputTargetV1::dir(1_000, 0), Shot::Destruction);
            Shot::Destruction.apply(sim, 0, 1, InputTargetV1::target(2));
        });
        assert!(host.cooldown_reductions.is_empty());
        assert!(host.projectiles[0].2.penetrate);
        host.sim(|sim| {
            for id in [3, 3, 4] {
                Shot::Destruction.apply(sim, 0, 1, InputTargetV1::target(id));
            }
            assert!(sim.get_entity(3).unwrap().buff_count() > 1);
        });
        assert_eq!(
            host.cooldown_reductions,
            vec![(1, SkillSlotV1::Skill.code(), 9_999)]
        );
        assert_eq!(
            host.damage_packets()
                .iter()
                .map(|x| x.1)
                .collect::<Vec<_>>(),
            [260, 260, 286]
        );
    }

    #[test]
    fn ultimate_miss_expires_without_reset_and_death_clears_old_contact() {
        let mut host = host();
        host.sim(|sim| cast_shot(sim, 1, InputTargetV1::dir(1_000, 0), Shot::Destruction));
        host.now = 100;
        update(&mut host);
        host.sim(|sim| Shot::Destruction.apply(sim, 0, 1, InputTargetV1::target(2)));
        assert!(host.damage_packets().is_empty());
        assert!(host.cooldown_reductions.is_empty());

        host.sim(|sim| {
            cast_shot(sim, 1, InputTargetV1::dir(1_000, 0), Shot::Destruction);
            Passive.on_dead(sim, 1);
            Shot::Destruction.apply(sim, 0, 1, InputTargetV1::target(2));
        });
        assert!(host.cooldown_reductions.is_empty());
    }

    #[test]
    fn walker_crosses_a_thin_wall_but_never_lands_in_one() {
        let grid = crate::Grid::from_rows(&["..#..."]);
        let from = (crate::CELL * 1.5, 4_000.);
        let goal = blink_destination(&grid, from, (1., 0.), crate::CELL * 2.).unwrap();
        assert!(goal.0 >= crate::CELL * 3.);
        let short = blink_destination(&grid, from, (1., 0.), crate::CELL).unwrap();
        assert!(short.0 < crate::CELL * 2.);
        assert_eq!(
            rear_damage(CastStats {
                ad: 100,
                level: 1,
                haste: true
            }),
            70
        );
        assert_eq!(
            rear_damage(CastStats {
                ad: 100,
                level: 15,
                haste: false
            }),
            88
        );
    }

    #[test]
    fn collision_uses_first_wall_or_champion_and_open_ground_has_no_impact() {
        let grid = crate::Grid::from_rows(&["...#...", "......."]);
        let from = (crate::CELL * 2., 6_000.);
        let reach = crate::CELL * 1.5;
        let mut host = host();
        host.set_unit_position(2, (from.0 as u64, from.1 as u64));
        add_unit(
            &mut host,
            3,
            EntityKindV1::Champion,
            1,
            ((from.0 + 10_000.) as u64, 6_000),
        );
        let collect = |host: &mut Host| host.sim(|sim| crate::units(sim));
        let mut units = collect(&mut host);
        assert!(matches!(
            collision(&grid, &units, 0, 2, from, (1., 0.), reach),
            Some((Impact::Champion(3), _))
        ));
        units.retain(|u| u.id != 3);
        assert!(matches!(
            collision(&grid, &units, 0, 2, from, (1., 0.), reach),
            Some((Impact::Wall, _))
        ));
        assert!(collision(
            &grid,
            &units,
            0,
            2,
            (from.0, crate::CELL + 6_000.),
            (1., 0.),
            reach
        )
        .is_none());
    }
    #[test]
    fn confirmed_second_champion_contact_damages_and_stuns_both_once() {
        let mut host = host();
        host.set_unit_position(2, (220_000, 200_000));
        add_unit(&mut host, 3, EntityKindV1::Champion, 1, (231_000, 200_000));
        host.now = 10;
        host.sim(|sim| {
            let target = entity_key(sim, 2);
            let mut push = Push {
                target,
                direction: (1., 0.),
                ad: 110,
                remaining: 4,
                previous: (215_000., 200_000.),
                pending: Some((Impact::Champion(3), 5_000.)),
                issued: 9,
            };
            assert!(!advance_push(sim, 1, &mut push, 0));
        });
        assert_eq!(
            host.cc
                .iter()
                .map(|(id, cc)| (*id, cc.kind, cc.tick))
                .collect::<Vec<_>>(),
            [
                (3, CcKindV1::Stun.code(), STUN),
                (2, CcKindV1::Stun.code(), STUN)
            ]
        );
        assert_eq!(
            host.damage_packets()
                .iter()
                .map(|(id, n, _, _)| (*id, *n))
                .collect::<Vec<_>>(),
            [(2, 76), (3, 76)]
        );
    }

    #[test]
    fn misery_damage_lands_on_an_immune_champion_without_starting_a_push() {
        let mut host = host();
        host.sim(|sim| {
            let mut immunity = BuffV1::timed("test_guard", 30);
            immunity.cc_immune = true;
            sim.add_buff(2, &immunity);
            cast_shot(sim, 1, InputTargetV1::target(2), Shot::Misery);
            Shot::Misery.apply(sim, 0, 1, InputTargetV1::target(2));
        });
        assert_eq!(host.damage_packets().len(), 1);
        assert!(host.cc.is_empty());
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
