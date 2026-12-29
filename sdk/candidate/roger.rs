//! Roger keeps one native champion and one native cooldown per input slot.
mod body;

use crate::{audio, distance, entity_key, entity_key_ro, granger, units, world_u64, EntityKey};
use mod_api_stable::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};

const ID: &str = "mlbb_roger";
const WOLF: &str = "mlbb_roger_wolf";
const HUMAN_SPEED: &str = "mlbb_roger_steps";
const HOWL: &str = "mlbb_roger_howl_speed";
const HUNT: &str = "mlbb_roger_hunt";
const GUARD: &str = "mlbb_roger_pounce_guard";
const POUNCE_CLOCK: &str = "mlbb_roger_pounce_clock";
const HUMAN_RANGE: u64 = 52_000;
const WOLF_RANGE: u64 = 24_000;
const OPEN_FIRE_RANGE: f64 = 67_000.;
const POUNCE_RANGE: f64 = 48_000.;
const ENTRY_RANGE: f64 = 33_000.;
const RETURN_RANGE: f64 = 32_000.;
const TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_ROGER_TRACE").is_some());

type Point = (f64, f64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Form {
    #[default]
    Human,
    Wolf,
}

impl Form {
    fn tag(self) -> &'static str {
        if self == Self::Human {
            "h"
        } else {
            "w"
        }
    }
    fn basic_range(self) -> u64 {
        if self == Self::Human {
            HUMAN_RANGE
        } else {
            WOLF_RANGE
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cast {
    Basic,
    Skill,
    Skill2,
    Switch,
    BasicImpact,
    NetImpact,
    BulletImpact,
}

#[derive(Clone, Copy)]
struct OpenFire {
    direction: Point,
    bullet_at: usize,
    hit: [bool; 2],
}

#[derive(Clone, Copy)]
struct Switch {
    form: Form,
    end: Point,
    commit: usize,
}

struct Pounce {
    targets: Vec<EntityKey>,
    contact: usize,
    index: usize,
}

#[derive(Default)]
struct State {
    body: body::Body,
    last_update: Option<usize>,
    last_cast: [Option<usize>; 4],
    open_fire: Option<OpenFire>,
    open_bonus: BTreeSet<usize>,
    basic: Option<(EntityKey, usize, usize)>,
    transform: Option<Switch>,
    pounce: Option<Pounce>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);

fn take(key: EntityKey) -> State {
    STATES.lock().unwrap().remove(&key).unwrap_or_default()
}
fn save(key: EntityKey, state: State) {
    STATES.lock().unwrap().insert(key, state);
}
fn trace(sim: &StableSim<'_>, owner: usize, message: std::fmt::Arguments<'_>) {
    if *TRACE {
        crate::wlog(format!("ROGER tick={} owner={owner} {message}", sim.tick()));
    }
}

fn point(entity: &StableEntity<'_, '_>) -> Point {
    let (x, y) = entity.pos();
    (x as f64, y as f64)
}
fn add(at: Point, direction: Point, length: f64) -> Point {
    (at.0 + direction.0 * length, at.1 + direction.1 * length)
}
fn unit(x: f64, y: f64) -> Option<Point> {
    let magnitude = x.hypot(y);
    (magnitude > 0.).then(|| (x / magnitude, y / magnitude))
}
fn towards(from: Point, to: Point) -> Option<Point> {
    unit(to.0 - from.0, to.1 - from.1)
}
fn position(at: Point) -> InputTargetV1 {
    InputTargetV1::pos(world_u64(at.0), world_u64(at.1))
}
fn direction(sim: &StableSim<'_>, at: Point, input: InputTargetV1) -> Option<Point> {
    match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Dir => unit(input.dir_x as f64, input.dir_y as f64),
        InputTargetKindV1::Target => towards(at, point(&sim.get_entity(input.target_id)?)),
        InputTargetKindV1::Pos => towards(at, (input.x as f64, input.y as f64)),
        _ => None,
    }
}
fn legal(grid: &crate::Grid, from: Point, direction: Point, length: f64) -> Point {
    let mut end = from;
    for step in 1..=(length / 1000.).ceil() as usize {
        let to = add(from, direction, (step as f64 * 1000.).min(length));
        if !crate::path_is_clear(grid, end, to) {
            break;
        }
        end = to;
    }
    end
}
fn lane_unit(kind: EntityKindV1) -> bool {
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
fn enemy(sim: &StableSim<'_>, id: usize, team: usize) -> bool {
    sim.get_entity(id)
        .is_some_and(|e| e.is_alive() && e.is_targetable() && e.team() != team)
}
fn targets<'a>(sim: &'a StableSim<'_>, team: usize) -> impl Iterator<Item = (usize, Point)> + 'a {
    (0..sim.entity_count()).filter_map(move |index| {
        let e = sim.entity_at(index)?;
        (e.is_alive() && e.is_targetable() && e.team() != team && e.kind().is_some_and(lane_unit))
            .then(|| (e.id(), point(&e)))
    })
}
fn has_buff(entity: &StableEntity<'_, '_>, name: &str) -> bool {
    (0..entity.buff_count())
        .filter_map(|index| entity.buff_at(index))
        .any(|buff| buff.name() == name)
}
fn form(sim: &StableSim<'_>, owner: usize) -> Form {
    if sim.get_entity(owner).is_some_and(|e| has_buff(&e, WOLF)) {
        Form::Wolf
    } else {
        Form::Human
    }
}
fn visible_art(sim: &StableSim<'_>) -> bool {
    !matches!(
        sim.sim_origin()
            .and_then(|o| SimOriginKindV1::from_code(o.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    )
}
fn view(sim: &mut StableSim<'_>, owner: usize, name: &str, target: InputTargetV1) {
    if visible_art(sim) {
        sim.play_view_effect(name, owner, &target, 0, 0, 0);
    }
}
fn voice(sim: &mut StableSim<'_>, owner: usize, slot: &str, fallback: &str, cue: usize) {
    if !audio::voice_sim_is_audible(sim) {
        return;
    }
    let bank = format!("{ID}_voice_{slot}");
    let played = audio::play_voice(sim, owner, &bank);
    if !played {
        audio::play_throttled_sfx(sim, owner, fallback, cue, &InputTargetV1::target(owner));
    }
}
fn sfx(sim: &mut StableSim<'_>, owner: usize, event: &str, cue: usize, at: Point) {
    if audio::voice_sim_is_audible(sim) {
        audio::play_throttled_sfx(sim, owner, event, cue, &position(at));
    }
}

fn curse(form: Form, kind: EntityKindV1, (hp, max): (usize, usize)) -> usize {
    let basis = if form == Form::Human {
        hp
    } else {
        max.saturating_sub(hp)
    };
    let cap = match kind {
        EntityKindV1::Champion => usize::MAX,
        EntityKindV1::Minion => 18,
        EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen => 30,
        _ => 0,
    };
    (basis.saturating_mul(3) / 100).min(cap)
}

fn open_fire_damage(ad: usize, bullet: bool) -> usize {
    if bullet {
        105 + ad
    } else {
        45 + ad * 25 / 100
    }
}

fn wolf_entry_damage(ad: usize) -> usize {
    75 + ad * 65 / 100
}

fn damage(
    sim: &mut StableSim<'_>,
    owner: usize,
    target: usize,
    form: Form,
    base: usize,
    is_basic: bool,
    bonus: bool,
) {
    let Some(victim) = sim
        .get_entity(target)
        .filter(|e| e.is_alive() && e.is_targetable())
    else {
        return;
    };
    let (before, max) = victim.hp();
    let added = if bonus {
        victim.kind().map_or(0, |k| curse(form, k, (before, max)))
    } else {
        0
    };
    let attack = if is_basic {
        AttackTypeV1::BaseAttack
    } else {
        AttackTypeV1::Skill
    };
    sim.checked_deal_damage_typed(owner, target, base + added, DamageTypeV1::Ad, attack);
    trace(sim, owner, format_args!("damage form={form:?} target={target} basic={is_basic} base={base} curse={added} hp_before={before}"));
}

fn projectile(
    sim: &mut StableSim<'_>,
    owner: usize,
    team: usize,
    name: &str,
    from: Point,
    to: Point,
    target: Option<usize>,
) -> bool {
    let (speed, radius) = match name {
        "basic" => (5600, 4200),
        "net" => (4900, 8500),
        _ => (7200, 4200),
    };
    let spawned = sim.spawn_projectile(
        &format!("{ID}_projectile_{name}"),
        &format!("mlbb_heroes:{ID}_{name}_impact"),
        &ProjectileSpawnV1 {
            caster_id: owner,
            team,
            x: world_u64(from.0),
            y: world_u64(from.1),
            radius,
            speed,
            move_kind: if target.is_some() {
                ProjectileMoveKindV1::Target
            } else {
                ProjectileMoveKindV1::Linear
            }
            .code(),
            target_id: target.unwrap_or_default(),
            target_x: world_u64(to.0),
            target_y: world_u64(to.1),
            penetrate: false,
            // The native contact callback sends the sole attributed attack packet.
            attack_type: AttackTypeV1::Skill.code(),
            casting_type: CastingTypeV1::Targeting.code(),
            casting_target: if target.is_some() {
                CastingTargetV1::Enemy
            } else {
                CastingTargetV1::EnemyWithoutTower
            }
            .code(),
        },
    );
    trace(
        sim,
        owner,
        format_args!("projectile={name} spawned={spawned} from={from:?} to={to:?}"),
    );
    spawned
}

fn open_shot(
    sim: &mut StableSim<'_>,
    owner: usize,
    team: usize,
    at: Point,
    aim: Point,
    name: &str,
) {
    let grid = granger::ground(sim);
    let tip = legal(&grid, at, aim, OPEN_FIRE_RANGE);
    let start = legal(&grid, at, aim, 7_000.);
    if distance(start, tip) >= 1_000. {
        projectile(sim, owner, team, name, start, tip, None);
    }
}

fn pounce_targets(sim: &StableSim<'_>, team: usize, at: Point, aim: Point) -> Vec<EntityKey> {
    let grid = granger::ground(sim);
    let primary = targets(sim, team)
        .filter(|(id, pos)| {
            let rel = (pos.0 - at.0, pos.1 - at.1);
            let along = rel.0 * aim.0 + rel.1 * aim.1;
            let side = (rel.0 * aim.1 - rel.1 * aim.0).abs();
            along > 0.
                && side <= 13_000.
                && distance(at, *pos) <= POUNCE_RANGE
                && sim.is_visible(team, *id)
                && crate::path_is_clear(&grid, at, *pos)
        })
        .min_by(|a, b| {
            distance(at, a.1)
                .total_cmp(&distance(at, b.1))
                .then(a.0.cmp(&b.0))
        });
    let Some((id, anchor)) = primary else {
        return Vec::new();
    };
    let mut close = targets(sim, team)
        .filter(|(other, pos)| {
            *other != id
                && distance(anchor, *pos) <= 23_000.
                && sim.is_visible(team, *other)
                && crate::path_is_clear(&grid, anchor, *pos)
        })
        .collect::<Vec<_>>();
    close.sort_by(|a, b| {
        distance(anchor, a.1)
            .total_cmp(&distance(anchor, b.1))
            .then(a.0.cmp(&b.0))
    });
    std::iter::once(id)
        .chain(close.into_iter().take(2).map(|(id, _)| id))
        .map(|id| entity_key_ro(sim, id))
        .collect()
}

fn start_pounce(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    team: usize,
    at: Point,
    aim: Point,
) {
    let hits = pounce_targets(sim, team, at, aim);
    if hits.is_empty() {
        return;
    }
    let mut guard = BuffV1::timed(GUARD, 12);
    guard.damaged_reduce = 100;
    sim.add_buff(owner, &guard);
    sim.add_buff(owner, &BuffV1::timed(POUNCE_CLOCK, 480));
    state.pounce = Some(Pounce {
        targets: hits,
        contact: sim.tick() + 4,
        index: 0,
    });
    voice(sim, owner, "wolf_skill", "mlbb_gusion_sfx_s2_throw", 4231);
}

fn step_pounce(sim: &mut StableSim<'_>, state: &mut State, owner: usize, team: usize, ad: usize) {
    let Some(mut pounce) = state.pounce.take() else {
        return;
    };
    if sim.tick() < pounce.contact {
        state.pounce = Some(pounce);
        return;
    }
    if granger::blocked(sim, owner, true) {
        sim.entity_remove_buff(owner, GUARD);
        return;
    }
    let key = pounce.targets[pounce.index];
    if let Some((from, to)) = sim
        .get_entity(owner)
        .zip(sim.get_entity(key.entity_id))
        .filter(|(_, e)| {
            entity_key_ro(sim, e.id()) == key
                && enemy(sim, e.id(), team)
                && sim.is_visible(team, e.id())
        })
        .map(|(caster, e)| (point(&caster), point(&e)))
    {
        let grid = granger::ground(sim);
        if distance(from, to) <= POUNCE_RANGE && crate::path_is_clear(&grid, from, to) {
            if let Some(dir) = towards(from, to) {
                let landing = legal(&grid, from, dir, (distance(from, to) - 10_000.).max(0.));
                sim.entity_set_pos(owner, world_u64(landing.0), world_u64(landing.1));
                view(
                    sim,
                    owner,
                    if dir.0 < 0. {
                        "mlbb_roger_pounce_left"
                    } else {
                        "mlbb_roger_pounce_right"
                    },
                    position(to),
                );
            }
            let packet = 130 + ad * 125 / 100;
            damage(
                sim,
                owner,
                key.entity_id,
                Form::Wolf,
                if pounce.index == 0 {
                    packet
                } else {
                    packet * 70 / 100
                },
                false,
                true,
            );
            sfx(sim, owner, "mlbb_gusion_sfx_attack", 4234, to);
        }
    }
    pounce.index += 1;
    if pounce.index < pounce.targets.len() {
        pounce.contact += 3;
        state.pounce = Some(pounce);
    }
}

fn start_transform(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    at: Point,
    aim: Point,
    current: Form,
) {
    let grid = granger::ground(sim);
    let end = legal(
        &grid,
        at,
        aim,
        if current == Form::Human {
            ENTRY_RANGE
        } else {
            RETURN_RANGE
        },
    );
    let next = if current == Form::Human {
        Form::Wolf
    } else {
        Form::Human
    };
    state.transform = Some(Switch {
        form: next,
        end,
        commit: sim.tick() + 6,
    });
    voice(
        sim,
        owner,
        if next == Form::Wolf {
            "ult"
        } else {
            "wolf_ult"
        },
        "mlbb_gusion_sfx_ult",
        4233,
    );
}

fn step_transform(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    team: usize,
    ad: usize,
    level: usize,
) {
    let Some(switch) = state.transform else {
        return;
    };
    if granger::blocked(sim, owner, true) {
        state.transform = None;
        return;
    }
    let Some(from) = sim.get_entity(owner).map(|e| point(&e)) else {
        return;
    };
    let remaining = switch.commit.saturating_sub(sim.tick()) + 1;
    let delta = (switch.end.0 - from.0, switch.end.1 - from.1);
    let next = add(from, delta, 1. / remaining as f64);
    if crate::path_is_clear(&granger::ground(sim), from, next) {
        sim.entity_set_pos(owner, world_u64(next.0), world_u64(next.1));
    }
    if sim.tick() < switch.commit {
        return;
    }
    state.transform = None;
    let land = sim.get_entity(owner).map_or(from, |entity| point(&entity));
    if switch.form == Form::Wolf {
        sim.entity_remove_buff(owner, HUMAN_SPEED);
        let mut stance = BuffV1::named(WOLF);
        stance.defence = 10;
        stance.magic_resistance = 8;
        stance.move_speed_mult = 8;
        sim.add_buff(owner, &stance);
        let grid = granger::ground(sim);
        let impacted = targets(sim, team)
            .filter(|(_, p)| distance(land, *p) <= 19_000. && crate::path_is_clear(&grid, land, *p))
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        for target in impacted {
            damage(
                sim,
                owner,
                target,
                Form::Wolf,
                wolf_entry_damage(ad),
                false,
                true,
            );
            let mut slow = BuffV1::timed("mlbb_roger_entry_slow", 36);
            slow.move_speed_mult = -45;
            sim.add_buff(target, &slow);
        }
    } else {
        for name in [WOLF, HOWL, HUNT, GUARD] {
            sim.entity_remove_buff(owner, name);
        }
        let bonus_ad = ad.saturating_sub(92 + level.saturating_sub(1) * 6);
        sim.entity_add_shield(owner, 110 + bonus_ad * 60 / 100, 90);
    }
    let hp = sim.get_entity(owner).map_or((0, 0), |e| e.hp());
    let clocks = sim.get_entity(owner).map(|e| {
        [SkillSlotV1::Skill, SkillSlotV1::Skill2, SkillSlotV1::Ult]
            .map(|slot| e.cooldown(slot).map_or(0, |clock| clock.remaining))
    });
    trace(
        sim,
        owner,
        format_args!(
            "transition form={:?} hp={hp:?} clocks={clocks:?} land={land:?}",
            switch.form
        ),
    );
}

fn update_hunt(sim: &mut StableSim<'_>, owner: usize, team: usize, at: Point) {
    let Some(entity) = sim.get_entity(owner) else {
        return;
    };
    let current = has_buff(&entity, HUNT);
    let active = has_buff(&entity, HOWL);
    let hunt = active
        && (0..sim.champion_count()).any(|index| {
            let id = sim.champion_id_at(index);
            sim.get_entity(id).is_some_and(|e| {
                let (hp, max) = e.hp();
                e.team() != team
                    && e.is_alive()
                    && e.is_targetable()
                    && hp * 100 < max * 40
                    && distance(at, point(&e)) <= 65_000.
                    && sim.is_visible(team, id)
            })
        });
    if current != hunt {
        if hunt {
            let mut buff = BuffV1::named(HUNT);
            buff.move_speed_mult = 30;
            sim.add_buff(owner, &buff);
        } else {
            sim.entity_remove_buff(owner, HUNT);
        }
    }
}

impl Cast {
    fn slot(self) -> Option<usize> {
        match self {
            Self::Basic => Some(0),
            Self::Skill => Some(1),
            Self::Skill2 => Some(2),
            Self::Switch => Some(3),
            _ => None,
        }
    }

    fn impact(
        self,
        sim: &mut StableSim<'_>,
        state: &mut State,
        owner: usize,
        team: usize,
        ad: usize,
        input: InputTargetV1,
    ) {
        let target = input.target_id;
        if input.kind != InputTargetKindV1::Target.code() || !enemy(sim, target, team) {
            return;
        }
        if self == Self::BasicImpact {
            if state.basic.is_some_and(|(victim, expire, _)| {
                entity_key_ro(sim, target) == victim && sim.tick() <= expire
            }) {
                let (_, _, launch_ad) = state.basic.take().unwrap();
                damage(sim, owner, target, Form::Human, launch_ad, true, true);
            }
            return;
        }
        let Some(shot) = state.open_fire.as_mut() else {
            return;
        };
        if sim.tick() > shot.bullet_at + 30 {
            return;
        }
        let second = usize::from(self == Self::BulletImpact);
        if std::mem::replace(&mut shot.hit[second], true) {
            return;
        }
        let bonus = state.open_bonus.insert(target);
        let (name, duration) = if second == 0 {
            ("mlbb_roger_net", 54)
        } else {
            ("mlbb_roger_shred", 180)
        };
        let amount = open_fire_damage(ad, second == 1);
        damage(sim, owner, target, Form::Human, amount, false, bonus);
        let mut debuff = BuffV1::timed(name, duration);
        if second == 0 {
            debuff.move_speed_mult = -35;
        } else {
            debuff.defence = -8;
        }
        sim.entity_remove_buff(target, name);
        sim.add_buff(target, &debuff);
        if let Some(at) = sim.get_entity(target).map(|e| point(&e)) {
            sfx(sim, owner, "mlbb_gusion_sfx_attack", 4235 + second, at);
        }
    }
}

impl StableEffectType for Cast {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        let Some(e) = sim.get_entity(owner) else {
            return;
        };
        let (at, team, ad, alive) = (point(&e), e.team(), e.stat().attack, e.is_alive());
        let key = entity_key(sim, owner);
        let mut state = take(key);
        let Some(slot) = self.slot() else {
            self.impact(sim, &mut state, owner, team, ad, input);
            save(key, state);
            return;
        };
        let now = sim.tick();
        let current = form(sim, owner);
        let timed_duplicate = state.last_cast[slot]
            .is_some_and(|last| now.saturating_sub(last) < if slot == 0 { 8 } else { 25 });
        if !alive || timed_duplicate || granger::blocked(sim, owner, matches!(self, Self::Switch)) {
            save(key, state);
            return;
        }
        let aim = direction(sim, at, input);
        state.last_cast[slot] = Some(now);
        trace(
            sim,
            owner,
            format_args!("cast {self:?} form={current:?} at={at:?}"),
        );
        if visible_art(sim) {
            state.body.release(sim, owner, current, *self, aim);
        }
        match *self {
            Self::Basic => {
                let id = input.target_id;
                if input.kind == InputTargetKindV1::Target.code() && enemy(sim, id, team) {
                    let foe = sim.get_entity(id).unwrap();
                    let to = point(&foe);
                    let distance = distance(at, to);
                    // Host basic range includes target radius. Keep a modest jungle boundary allowance.
                    if distance <= current.basic_range() as f64 + foe.radius() as f64
                        && sim.is_visible(team, id)
                        && crate::path_is_clear(&granger::ground(sim), at, to)
                    {
                        voice(sim, owner, "basic", "mlbb_gusion_sfx_attack", 4230);
                        if current == Form::Human {
                            let muzzle =
                                aim.map_or(at, |dir| add(at, dir, (distance * 0.45).min(18_000.)));
                            if projectile(sim, owner, team, "basic", muzzle, to, Some(id)) {
                                state.basic = Some((entity_key_ro(sim, id), now + 28, ad));
                            }
                        } else {
                            damage(sim, owner, id, current, ad, true, true);
                            view(sim, owner, "mlbb_roger_claw", position(to));
                        }
                    }
                }
            }
            Self::Skill => {
                if let Some(aim) = aim {
                    if current == Form::Human {
                        sim.entity_remove_buff(owner, POUNCE_CLOCK);
                        state.open_bonus.clear();
                        state.open_fire = Some(OpenFire {
                            direction: aim,
                            bullet_at: now + 6,
                            hit: [false; 2],
                        });
                        open_shot(sim, owner, team, at, aim, "net");
                        voice(sim, owner, "skill", "mlbb_gusion_sfx_s1_throw", 4231);
                    } else {
                        start_pounce(sim, &mut state, owner, team, at, aim);
                    }
                }
            }
            Self::Skill2 => {
                if current == Form::Human {
                    let mut buff = BuffV1::timed(HUMAN_SPEED, 150);
                    buff.move_speed_mult = 20;
                    buff.attack_speed_mult = 20;
                    sim.add_buff(owner, &buff);
                    voice(sim, owner, "skill2", "mlbb_gusion_sfx_s1_recast", 4232);
                } else {
                    let mut buff = BuffV1::timed(HOWL, 240);
                    buff.attack_speed_mult = 25;
                    sim.add_buff(owner, &buff);
                    update_hunt(sim, owner, team, at);
                    view(sim, owner, "mlbb_roger_howl", InputTargetV1::target(owner));
                    voice(sim, owner, "wolf_skill2", "mlbb_gusion_sfx_ult", 4232);
                }
            }
            Self::Switch => {
                if let Some(aim) = aim {
                    start_transform(sim, &mut state, owner, at, aim, current);
                }
            }
            _ => unreachable!(),
        }
        save(key, state);
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (
            match self {
                Self::Basic => stat.attack,
                Self::Skill => {
                    open_fire_damage(stat.attack, false) + open_fire_damage(stat.attack, true)
                }
                Self::Switch => wolf_entry_damage(stat.attack),
                _ => 0,
            },
            0,
        )
    }
    fn may_adjust_range(&self) -> bool {
        *self == Self::Basic
    }
    fn range_adjust(&self, caster: &StableEntityView<'_>, _: &StableEntityView<'_>) -> u64 {
        if *self == Self::Basic && !caster.has_buff(WOLF) {
            HUMAN_RANGE - WOLF_RANGE
        } else {
            0
        }
    }
}

#[derive(Clone, Default)]
struct Passive {
    owner: Option<EntityKey>,
    refund_log: usize,
}

impl Passive {
    fn refund(&mut self, sim: &mut StableSim<'_>, player: usize, owner: usize) {
        let Some(e) = sim.get_entity(owner) else {
            return;
        };
        if !e.is_alive() || !has_buff(&e, POUNCE_CLOCK) {
            return;
        }
        let Some(clock) = e
            .cooldown(SkillSlotV1::Skill)
            .filter(|slot| slot.remaining > 0)
        else {
            return;
        };
        let Some(lane) = sim
            .get_player(player)
            .and_then(|p| p.lane())
            .map(|lane| lane.code())
        else {
            return;
        };
        let team = e.team();
        let end = sim.kill_log_count();
        let start = self.refund_log.min(end);
        self.refund_log = end;
        for entry in (start..end)
            .filter_map(|index| sim.kill_log_at(index))
            .collect::<Vec<_>>()
        {
            if entry.tick + 1 < sim.tick() || entry.killer_team != team {
                continue;
            }
            let credited = entry.killer_position == lane
                || entry.assist_positions[..(entry.assist_count as usize).min(4)].contains(&lane);
            if credited {
                let remaining = sim
                    .get_entity(owner)
                    .and_then(|e| e.cooldown(SkillSlotV1::Skill))
                    .map_or(0, |s| s.remaining)
                    .min(clock.remaining);
                let cut = remaining * 60 / 100;
                if cut > 0 && sim.entity_reduce_cooldown(owner, SkillSlotV1::Skill, cut) {
                    trace(
                        sim,
                        owner,
                        format_args!("pounce refund remaining={remaining} cut={cut}"),
                    );
                }
            }
        }
    }
}

impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }
    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _: usize, owner: usize) {
        if let Some(old) = self.owner.take() {
            take(old);
        }
        let key = entity_key(sim, owner);
        self.owner = Some(key);
        self.refund_log = sim.kill_log_count();
        for name in [WOLF, HUNT, HOWL, HUMAN_SPEED, GUARD, POUNCE_CLOCK] {
            sim.entity_remove_buff(owner, name);
        }
        let mut state = State::default();
        if let Some(e) = sim.get_entity(owner) {
            state.body.spawn(point(&e), e.team() == 1);
        }
        save(key, state);
    }
    fn on_damaged(
        &mut self,
        sim: &mut StableSim<'_>,
        _: usize,
        owner: usize,
        _: usize,
        damage: usize,
    ) {
        if damage > 0 {
            let key = entity_key_ro(sim, owner);
            if let Some(state) = STATES.lock().unwrap().get_mut(&key) {
                state.body.hurt(sim.tick());
            }
        }
    }
    fn on_dead(&mut self, sim: &mut StableSim<'_>, _: usize) {
        if let Some(key) = self.owner.take() {
            let mut state = take(key);
            let current = form(sim, key.entity_id);
            state.body.defeat(sim, key.entity_id, current);
            for name in [WOLF, HUMAN_SPEED, HOWL, HUNT, GUARD, POUNCE_CLOCK] {
                sim.entity_remove_buff(key.entity_id, name);
            }
        }
    }
    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, player: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let Some(e) = sim.get_entity(owner).filter(|_| !sim.is_end()) else {
            take(key);
            return;
        };
        if !e.is_alive() {
            // A dead update can precede on_dead, which needs the last facing.
            return;
        }
        let (at, team, ad, level) = (point(&e), e.team(), e.stat().attack, e.level());
        let now = sim.tick();
        let mut state = take(key);
        if state.last_update == Some(now) {
            save(key, state);
            return;
        }
        state.last_update = Some(now);
        if let Some(shot) = state.open_fire.filter(|shot| shot.bullet_at == now) {
            open_shot(sim, owner, team, at, shot.direction, "bullet");
        }
        if state
            .open_fire
            .is_some_and(|shot| now > shot.bullet_at + 30)
        {
            state.open_fire = None;
        }
        step_transform(sim, &mut state, owner, team, ad, level);
        step_pounce(sim, &mut state, owner, team, ad);
        let current = form(sim, owner);
        if now % 4 == 0 && current == Form::Wolf {
            update_hunt(sim, owner, team, at);
        }
        if visible_art(sim) {
            state.body.update(sim, owner, current);
        }
        save(key, state);
        if sim.kill_log_count() > self.refund_log {
            self.refund(sim, player, owner);
        }
    }
}

struct RogerAi;
impl StablePlayerAi for RogerAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_roger_form_ai".into()
    }
    fn priority(&self) -> i32 {
        100
    }
    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name.to_ascii_lowercase().contains("roger")
    }
    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player = ctx.player_id();
        let sim = ctx.sim()?;
        let own = sim.get_player(player)?.champion()?;
        let (owner, from, team) = (own.id(), point(&own), own.team());
        let current = form(&sim, owner);
        let snapshots = units(&sim);
        let me = snapshots.iter().find(|unit| unit.id == owner)?;
        let champ = snapshots
            .iter()
            .filter(|u| {
                u.champion
                    && u.alive
                    && u.targetable
                    && u.team != team
                    && sim.is_visible(team, u.id)
            })
            .filter(|unit| distance(from, unit.pos) <= 80_000.)
            .min_by(|a, b| {
                distance(from, a.pos)
                    .total_cmp(&distance(from, b.pos))
                    .then(a.id.cmp(&b.id))
            });
        let target = champ.map(|unit| (unit.id, unit.pos)).or_else(|| {
            let id = base
                .filter(|i| i.target.kind == InputTargetKindV1::Target.code())?
                .target
                .target_id;
            let foe = sim.get_entity(id)?;
            (enemy(&sim, id, team) && sim.is_visible(team, id)).then(|| (id, point(&foe)))
        });
        let Some((id, to)) = target else {
            return base;
        };
        let Some(aim) = towards(from, to) else {
            return base;
        };
        let gap = distance(from, to);
        let grid = granger::ground(&sim);
        let clear = crate::path_is_clear(&grid, from, to);
        let ready = |slot| {
            own.cooldown(slot)
                .is_some_and(|s| s.unlocked && s.remaining == 0 && s.charges > 0)
        };
        let safe = |p| !crate::is_unsafe_tower_route(&snapshots, me, p, 0.);
        let other_enemies = snapshots
            .iter()
            .filter(|u| {
                u.id != id
                    && u.champion
                    && u.alive
                    && u.team != team
                    && sim.is_visible(team, u.id)
                    && distance(to, u.pos) < 38_000.
            })
            .count();
        let low = me.hp * 100 < me.max_hp * 44;
        let wounded = champ.is_some_and(|foe| foe.hp * 100 <= foe.max_hp * 58);
        let monster = sim.get_entity(id).and_then(|e| e.kind()).is_some_and(|k| {
            matches!(
                k,
                EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen
            )
        });
        let aim_input = |kind, dir: Point| {
            InputV1::action(
                kind,
                InputTargetV1::dir((dir.0 * 100_000.) as i64, (dir.1 * 100_000.) as i64),
            )
        };
        let buff_input = || InputV1::action(InputKindV1::Skill2, InputTargetV1::NONE);
        let attack_input = || InputV1::action(InputKindV1::Attack, InputTargetV1::target(id));
        let can_attack = ready(SkillSlotV1::Attack) && gap <= current.basic_range() as f64 && clear;
        let back = (-aim.0, -aim.1);
        let back_at = legal(&grid, from, back, RETURN_RANGE);
        let forward = legal(&grid, from, aim, (gap - 11_000.).clamp(3_000., ENTRY_RANGE));
        let input = if current == Form::Human {
            if !low
                && ready(SkillSlotV1::Ult)
                && clear
                && gap <= ENTRY_RANGE + 15_000.
                && distance(forward, to) < 20_000.
                && safe(forward)
                && other_enemies == 0
                && (wounded || monster)
            {
                Some(aim_input(InputKindV1::Ult, aim))
            } else if ready(SkillSlotV1::Skill) && gap <= OPEN_FIRE_RANGE && clear && safe(from) {
                Some(aim_input(InputKindV1::Skill, aim))
            } else if ready(SkillSlotV1::Skill2) && gap < 66_000. && (low || clear) {
                Some(buff_input())
            } else if can_attack && safe(from) {
                Some(attack_input())
            } else {
                None
            }
        } else if ready(SkillSlotV1::Ult)
            && champ.is_some()
            && (low || other_enemies > 0 || gap > 54_000.)
            && safe(back_at)
            && distance(from, back_at) > 8_000.
        {
            Some(aim_input(InputKindV1::Ult, back))
        } else if !low && ready(SkillSlotV1::Skill2) && gap < 44_000. && safe(from) {
            Some(buff_input())
        } else if !low
            && ready(SkillSlotV1::Skill)
            && gap <= POUNCE_RANGE
            && clear
            && safe(forward)
            && other_enemies == 0
            && (wounded || gap > 25_000. || monster)
        {
            Some(aim_input(InputKindV1::Skill, aim))
        } else if can_attack && safe(from) {
            Some(attack_input())
        } else {
            None
        };
        if let Some(input) = input.filter(|input| ctx.is_valid_input(input)) {
            return Some(input);
        }
        base.filter(|input| {
            !matches!(
                InputKindV1::from_code(input.kind),
                Some(InputKindV1::Skill | InputKindV1::Skill2 | InputKindV1::Ult)
            )
        })
    }
}

pub(crate) fn register(module: &mut StableMod) {
    module.add_native_passive(format!("mlbb_heroes:{ID}_passive"), Passive::default());
    module.add_player_input_ai(RogerAi);
    for (name, cast) in [
        ("attack", Cast::Basic),
        ("skill", Cast::Skill),
        ("skill2", Cast::Skill2),
        ("ult", Cast::Switch),
        ("basic_impact", Cast::BasicImpact),
        ("net_impact", Cast::NetImpact),
        ("bullet_impact", Cast::BulletImpact),
    ] {
        module.scoped().add_native_effect(format!("mlbb_heroes:{ID}_{name}"), cast);
    }
}

#[cfg(test)]
mod tests;

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
