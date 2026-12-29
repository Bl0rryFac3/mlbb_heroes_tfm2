//! Demonic Grip and Meteoric Sword run on the simulation tick clock.
use super::{warmonger, ID};
use crate::{audio, distance, entity_key_ro, fanny_flight, sun, units, world_u64, EntityKey, Grid};
use mod_api_stable::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};

type Point = (f64, f64);
const GRIP_RANGE: f64 = 68_000.;
const GRIP_SPEED: f64 = 8_000.;
const GRIP_COOLDOWN: usize = 9 * 60;
const GRIP_RECAST: usize = 2 * 60;
const DASH_RANGE: f64 = 42_000.;
const DASH_SPEED: f64 = 6_000.;
const TOWER_RADIUS: f64 = 54_000.;
const SWORD_RANGE: f64 = 58_000.;
const SWORD_COOLDOWN: usize = 10 * 60;
const SWORD_WINDUP: usize = 9;
const SPEED_BUFF: &str = "mlbb_argus_meteoric_speed";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Skill {
    Grip,
    Sword,
}

impl Skill {
    fn tag(self) -> &'static str {
        match self {
            Self::Grip => "skill",
            Self::Sword => "skill2",
        }
    }
}

enum Phase {
    GripWindup {
        aim: Point,
        due: usize,
    },
    Claw {
        at: Point,
        aim: Point,
        remaining: f64,
        attack: usize,
    },
    Move {
        to: Point,
        start: Point,
        slash: Option<usize>,
        ends: usize,
    },
    Sword {
        aim: Point,
        due: usize,
    },
}

#[derive(Default)]
struct State {
    phase: Option<Phase>,
    grid: Option<Grid>,
    ready_at: usize,
    recast_until: usize,
    sync_grip_at: Option<usize>,
    sword_hits: Option<(usize, BTreeSet<usize>)>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);

fn states() -> std::sync::MutexGuard<'static, HashMap<EntityKey, State>> {
    STATES.lock().unwrap_or_else(|poison| poison.into_inner())
}

pub(super) fn forget(key: EntityKey) -> usize {
    states().remove(&key).map_or(0, |s| s.ready_at)
}

pub(super) fn restore(key: EntityKey, ready_at: usize) {
    if ready_at != 0 {
        states().entry(key).or_default().ready_at = ready_at;
    }
}

pub(super) fn busy(key: EntityKey) -> bool {
    states()
        .get(&key)
        .is_some_and(|s| s.phase.is_some() || s.sword_hits.is_some())
}

fn geometry(sim: &StableSim<'_>) -> Grid {
    fanny_flight::grid(sim, None, &units(sim))
}

fn pos(sim: &StableSim<'_>, id: usize) -> Option<Point> {
    sim.get_entity(id).filter(|e| e.is_alive()).map(|e| {
        let (x, y) = e.pos();
        (x as f64, y as f64)
    })
}

fn along(from: Point, direction: Point, step: f64) -> Point {
    (from.0 + direction.0 * step, from.1 + direction.1 * step)
}

fn aim(from: Point, to: Point) -> Option<Point> {
    let n = distance(from, to);
    (n > 1.).then(|| ((to.0 - from.0) / n, (to.1 - from.1) / n))
}

fn cast_aim(sim: &StableSim<'_>, here: Point, input: InputTargetV1) -> Option<Point> {
    let to = match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Target => pos(sim, input.target_id)?,
        InputTargetKindV1::Pos => (input.x as f64, input.y as f64),
        InputTargetKindV1::Dir => (here.0 + input.dir_x as f64, here.1 + input.dir_y as f64),
        InputTargetKindV1::None => return None,
    };
    aim(here, to)
}

fn point(p: Point) -> InputTargetV1 {
    InputTargetV1::pos(world_u64(p.0), world_u64(p.1))
}

fn render(sim: &mut StableSim<'_>, owner: usize, view: &str, input: InputTargetV1) {
    // Unknown-origin lane tests build their visuals from the recorded sim.
    if !matches!(
        sim.sim_origin()
            .and_then(|o| SimOriginKindV1::from_code(o.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    ) {
        sim.play_view_effect(view, owner, &input, 0, 0, 0);
    }
}

fn octant(dir: Point) -> i32 {
    ((dir.1.atan2(dir.0) / std::f64::consts::FRAC_PI_4).round() as i32).rem_euclid(8)
}

fn enemy(sim: &StableSim<'_>, team: usize, e: &StableEntity<'_, '_>) -> bool {
    e.is_alive()
        && e.team() != team
        && e.is_targetable()
        && sim.is_visible(team, e.id())
        && e.kind()
            .is_some_and(|kind| !matches!(kind, EntityKindV1::Tower | EntityKindV1::Nexus))
}

/// Distance to the near edge of a unit hitbox along the projectile segment.
fn contact(start: Point, direction: Point, length: f64, center: Point, radius: f64) -> Option<f64> {
    let d = (center.0 - start.0, center.1 - start.1);
    let along = d.0 * direction.0 + d.1 * direction.1;
    let across = d.0 * direction.1 - d.1 * direction.0;
    let chord = radius * radius - across * across;
    if chord < 0. {
        return None;
    }
    let reach = chord.sqrt();
    let entry = (along - reach).max(0.);
    (along + reach >= 0. && entry <= length).then_some(entry)
}

fn contacts(
    sim: &StableSim<'_>,
    owner: usize,
    a: Point,
    b: Point,
    width: f64,
) -> Vec<(f64, usize)> {
    let Some((actor, dir)) = sim.get_entity(owner).zip(aim(a, b)) else {
        return Vec::new();
    };
    let len = distance(a, b);
    let mut hits: Vec<_> = (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|e| enemy(sim, actor.team(), e))
        .filter_map(|e| {
            let (x, y) = e.pos();
            contact(a, dir, len, (x as f64, y as f64), width + e.radius() as f64)
                .map(|at| (at, e.id()))
        })
        .collect();
    hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    hits
}

fn tower_safe(sim: &StableSim<'_>, owner: usize, from: Point, to: Point) -> bool {
    let Some(actor) = sim.get_entity(owner) else {
        return false;
    };
    (0..sim.tower_count())
        .filter_map(|i| sim.get_entity(sim.tower_id_at(i)))
        .filter(|tower| tower.is_alive() && tower.team() != actor.team())
        .all(|tower| {
            let (x, y) = tower.pos();
            let center = (x as f64, y as f64);
            let old_distance = distance(from, center);
            let clearance = TOWER_RADIUS.min(old_distance);
            crate::segment_distance(center, from, to) + 1. >= clearance
        })
}

fn safe_step(
    sim: &StableSim<'_>,
    owner: usize,
    grid: &Grid,
    from: Point,
    to: Point,
    max: f64,
) -> Point {
    let end = sun::approach(grid, from, to, max);
    let Some(dir) = aim(from, end) else {
        return from;
    };
    let len = distance(from, end);
    let samples = (len / 1_000.).ceil() as usize;
    let mut last = from;
    for i in 1..=samples {
        let next = along(from, dir, len * i as f64 / samples as f64);
        if !tower_safe(sim, owner, from, next) {
            break;
        }
        last = next;
    }
    last
}

fn blocked_movement(sim: &StableSim<'_>, owner: usize) -> bool {
    sun::blocked(sim, owner, true)
        || sim.get_entity(owner).is_some_and(|e| {
            (0..e.cc_count())
                .filter_map(|i| e.cc_at(i))
                .any(|cc| cc.tick > 0 && cc.kind == CcKindV1::BlockMoveSkill.code())
        })
}

fn hit(sim: &mut StableSim<'_>, owner: usize, target: usize, raw: usize) {
    sim.checked_deal_damage_typed(owner, target, raw, DamageTypeV1::Ad, AttackTypeV1::Skill);
}

fn unlock_recast(sim: &mut StableSim<'_>, owner: usize, state: &mut State) {
    let now = sim.tick();
    if now < state.ready_at && sim.entity_reduce_cooldown(owner, SkillSlotV1::Skill, usize::MAX) {
        state.recast_until = (now + GRIP_RECAST).min(state.ready_at);
        warmonger::trace(
            sim,
            owner,
            format_args!("grip_recast_open until={}", state.recast_until),
        );
    }
}

fn move_toward_grip(
    sim: &mut StableSim<'_>,
    owner: usize,
    state: &mut State,
    here: Point,
    to: Point,
) {
    let Some(grid) = state.grid.as_ref() else {
        return;
    };
    let end = safe_step(sim, owner, grid, here, to, DASH_RANGE);
    if distance(here, end) > 1_000. && !blocked_movement(sim, owner) {
        state.phase = Some(Phase::Move {
            to: end,
            start: here,
            slash: None,
            ends: sim.tick() + 10,
        });
    } else {
        unlock_recast(sim, owner, state);
    }
}

fn step_claw(
    sim: &mut StableSim<'_>,
    owner: usize,
    state: &mut State,
    at: Point,
    dir: Point,
    remaining: f64,
    attack: usize,
) {
    let Some(grid) = state.grid.as_ref() else {
        return;
    };
    let Some(here) = pos(sim, owner) else { return };
    let step = remaining.min(GRIP_SPEED);
    let end = sun::approach(grid, at, along(at, dir, step), step);
    let len = distance(at, end);
    if let Some((entry, target)) = contacts(sim, owner, at, end, 2_800.).first().copied() {
        let contact_at = along(at, dir, entry);
        render(
            sim,
            owner,
            &format!("mlbb_argus_claw_{}", octant(dir)),
            point(contact_at),
        );
        warmonger::trace(sim, owner, format_args!("grip_hit target={target}"));
        hit(sim, owner, target, 55 + attack * 45 / 100);
        if let Some(victim_at) = pos(sim, target) {
            let toward = aim(here, victim_at).unwrap_or(dir);
            let stand = along(here, toward, (distance(here, victim_at) - 14_000.).max(0.));
            if sim.get_entity(target).is_some_and(|e| {
                matches!(
                    e.kind(),
                    Some(EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle)
                )
            }) {
                sim.checked_apply_cc(owner, target, &CcV1::stun(16));
                sim.entity_remove_buff(target, "mlbb_argus_grip_slow");
                sim.add_buff(
                    target,
                    &BuffV1 {
                        move_speed_mult: -30,
                        ..BuffV1::timed("mlbb_argus_grip_slow", 42)
                    },
                );
                let pull = sun::approach(grid, victim_at, here, 14_000.);
                if distance(victim_at, pull) >= 13_500. && distance(victim_at, here) > 14_000. {
                    let pulled = sim.checked_entity_pull(owner, target, 2_000, 7);
                    warmonger::trace(
                        sim,
                        owner,
                        format_args!("grip_pull target={target} accepted={pulled}"),
                    );
                }
            }
            move_toward_grip(sim, owner, state, here, stand);
        } else {
            unlock_recast(sim, owner, state);
        }
    } else {
        render(
            sim,
            owner,
            &format!("mlbb_argus_claw_{}", octant(dir)),
            point(end),
        );
        if len + 500. < step || remaining - step < 1. {
            warmonger::trace(
                sim,
                owner,
                format_args!("grip_miss wall={}", len + 500. < step),
            );
            move_toward_grip(sim, owner, state, here, end);
        } else {
            state.phase = Some(Phase::Claw {
                at: end,
                aim: dir,
                remaining: remaining - step,
                attack,
            });
        }
    }
}

fn resolve_move(
    sim: &mut StableSim<'_>,
    owner: usize,
    state: &mut State,
    to: Point,
    start: Point,
    slash: Option<usize>,
    ends: usize,
) {
    let Some(here) = pos(sim, owner) else { return };
    if blocked_movement(sim, owner) {
        if slash.is_none() {
            unlock_recast(sim, owner, state);
        }
        return;
    }
    let grid = state.grid.as_ref().unwrap();
    let next = safe_step(sim, owner, grid, here, to, DASH_SPEED);
    let input = point(next);
    if distance(here, next) > 1. {
        sim.entity_set_pos(owner, input.x, input.y);
    }
    if distance(next, to) > 800. && distance(here, next) > 1_000. && sim.tick() < ends {
        state.phase = Some(Phase::Move {
            to,
            start,
            slash,
            ends,
        });
    } else if let Some(raw) = slash {
        let hits = contacts(sim, owner, start, next, 12_000.);
        warmonger::trace(
            sim,
            owner,
            format_args!("grip_recast_hit targets={}", hits.len()),
        );
        sun::animate(sim, owner, "grip_slash", 12);
        for (_, target) in hits {
            hit(sim, owner, target, raw);
        }
    } else {
        unlock_recast(sim, owner, state);
    }
}

fn release_sword(
    sim: &mut StableSim<'_>,
    owner: usize,
    state: &mut State,
    dir: Point,
) -> Vec<(usize, usize)> {
    let Some(actor) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
        return Vec::new();
    };
    let stat = actor.stat();
    let Some(here) = pos(sim, owner) else {
        return Vec::new();
    };
    let grid = state.grid.as_ref().unwrap();
    let end = sun::approach(grid, here, along(here, dir, SWORD_RANGE), SWORD_RANGE);
    let raw = (76 + stat.attack * 65 / 100) * (100 + stat.crit_chance.min(100) * 40 / 100) / 100;
    let all = contacts(sim, owner, here, end, 5_500.);
    let heroes = all
        .iter()
        .map(|&(_, id)| id)
        .filter(|&id| sim.get_entity(id).is_some_and(|e| e.is_champion()))
        .collect::<BTreeSet<_>>();
    warmonger::trace(
        sim,
        owner,
        format_args!(
            "meteor_release targets={} champions={}",
            all.len(),
            heroes.len()
        ),
    );
    for &target in &heroes {
        sim.checked_apply_cc(owner, target, &CcV1::stun(24));
    }
    if !heroes.is_empty() {
        state.sword_hits = Some((sim.tick() + 1, heroes));
    }
    if distance(here, end) > 4_000. {
        render(
            sim,
            owner,
            &format!("mlbb_argus_meteor_trail_{}", octant(dir)),
            point(along(here, dir, distance(here, end) / 2.)),
        );
    }
    all.into_iter().map(|(_, id)| (id, raw)).collect()
}

pub(super) fn receipt(
    sim: &mut StableSim<'_>,
    owner: usize,
    key: EntityKey,
    target: usize,
    damage: usize,
) {
    if damage == 0 {
        return;
    }
    let matched = {
        let mut all = states();
        let Some(state) = all.get_mut(&key) else {
            return;
        };
        if state
            .sword_hits
            .as_ref()
            .is_some_and(|(last, targets)| sim.tick() <= *last && targets.contains(&target))
        {
            state.sword_hits = None;
            true
        } else {
            false
        }
    };
    if matched {
        sim.entity_remove_buff(owner, SPEED_BUFF);
        sim.add_buff(
            owner,
            &BuffV1 {
                attack_speed_mult: 35,
                ..BuffV1::timed(SPEED_BUFF, 180)
            },
        );
        render(
            sim,
            owner,
            "mlbb_argus_meteor_mark",
            InputTargetV1::target(target),
        );
        warmonger::trace(
            sim,
            owner,
            format_args!("meteor_champion_confirmed target={target} speed=35"),
        );
    }
}

pub(super) fn update(sim: &mut StableSim<'_>, key: EntityKey, owner: usize) {
    let Some(mut state) = states().remove(&key) else {
        return;
    };
    let now = sim.tick();
    if state
        .sword_hits
        .as_ref()
        .is_some_and(|(last, _)| now > *last)
    {
        state.sword_hits = None;
    }
    if state.sync_grip_at.is_some_and(|tick| now >= tick) {
        if let Some(cd) = sim
            .get_entity(owner)
            .and_then(|e| e.cooldown(SkillSlotV1::Skill))
        {
            let remaining = state.ready_at.saturating_sub(now);
            if cd.remaining > remaining {
                sim.entity_reduce_cooldown(owner, SkillSlotV1::Skill, cd.remaining - remaining);
            }
        }
        state.sync_grip_at = None;
    }
    let mut sword_damage = Vec::new();
    match state.phase.take() {
        Some(Phase::GripWindup { .. } | Phase::Sword { .. }) if sun::blocked(sim, owner, false) => {
            ()
        }
        Some(Phase::GripWindup { aim, due }) if now >= due => {
            if let Some(actor) = sim.get_entity(owner).filter(|e| e.is_alive()) {
                let (x, y) = actor.pos();
                let attack = actor.stat().attack;
                state.phase = Some(Phase::Claw {
                    at: (x as f64, y as f64),
                    aim,
                    attack,
                    remaining: GRIP_RANGE,
                });
                warmonger::trace(sim, owner, format_args!("grip_release"));
            }
        }
        Some(Phase::Claw {
            at,
            aim,
            remaining,
            attack,
        }) => {
            step_claw(sim, owner, &mut state, at, aim, remaining, attack);
        }
        Some(Phase::Move {
            to,
            start,
            slash,
            ends,
        }) => {
            resolve_move(sim, owner, &mut state, to, start, slash, ends);
        }
        Some(Phase::Sword { aim, due }) if now >= due => {
            sword_damage = release_sword(sim, owner, &mut state, aim);
        }
        phase => state.phase = phase,
    }
    if state.ready_at > now || state.phase.is_some() || state.sword_hits.is_some() {
        states().insert(key, state);
    }
    for (target, raw) in sword_damage {
        hit(sim, owner, target, raw);
    }
}

fn grip_available(state: &State, now: usize) -> bool {
    now >= state.ready_at || now < state.recast_until
}

impl StableEffectType for Skill {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        let key = entity_key_ro(sim, owner);
        if sun::blocked(sim, owner, false) || warmonger::busy(key) || busy(key) {
            return;
        }
        let Some(here) = pos(sim, owner) else { return };
        let Some(dir) = cast_aim(sim, here, input) else {
            return;
        };
        let now = sim.tick();
        let mut state = states().remove(&key).unwrap_or_default();
        if state.grid.is_none() {
            state.grid = Some(geometry(sim));
        }
        let mut line = None;
        match self {
            Self::Grip if now < state.recast_until => {
                let grid = state.grid.as_ref().unwrap();
                let end = safe_step(
                    sim,
                    owner,
                    grid,
                    here,
                    along(here, dir, DASH_RANGE),
                    DASH_RANGE,
                );
                if !blocked_movement(sim, owner) && distance(here, end) >= 4_000. {
                    state.recast_until = 0;
                    state.sync_grip_at = Some(now + 1);
                    let attack = sim.get_entity(owner).unwrap().stat().attack;
                    state.phase = Some(Phase::Move {
                        to: end,
                        start: here,
                        slash: Some(52 + attack * 45 / 100),
                        ends: now + 8,
                    });
                    sun::animate(sim, owner, "grip_dash", 8);
                    warmonger::trace(
                        sim,
                        owner,
                        format_args!("grip_recast distance={:.0}", distance(here, end)),
                    );
                }
            }
            Self::Grip if grip_available(&state, now) => {
                let cooldown = sim
                    .get_entity(owner)
                    .and_then(|e| e.cooldown(SkillSlotV1::Skill))
                    .map_or(GRIP_COOLDOWN, |c| c.cooltime.max(1));
                state.ready_at = now + cooldown;
                state.recast_until = 0;
                state.phase = Some(Phase::GripWindup {
                    aim: dir,
                    due: now + 7,
                });
                warmonger::trace(
                    sim,
                    owner,
                    format_args!("grip_cast ready_at={}", state.ready_at),
                );
                line = Some("mlbb_argus_voice_skill");
            }
            Self::Grip => {
                // Reject direct input during the Lua-free cooldown even when
                // the stock icon still shows the refunded recast charge.
                state.sync_grip_at = Some(now + 1);
            }
            Self::Sword => {
                state.phase = Some(Phase::Sword {
                    aim: dir,
                    due: now + SWORD_WINDUP,
                });
                warmonger::trace(sim, owner, format_args!("meteor_cast"));
                line = Some("mlbb_argus_voice_skill2");
            }
        }
        states().insert(key, state);
        if let Some(cue) = line.filter(|_| audio::voice_in_match_view(sim)) {
            audio::play_voice(sim, owner, cue);
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        let ad = match self {
            Self::Grip => 55 + stat.attack * 45 / 100,
            Self::Sword => 76 + stat.attack * 65 / 100,
        };
        (ad, 0)
    }

    fn expected_cc_time(&self) -> Option<usize> {
        Some(match self {
            Self::Grip => 16,
            Self::Sword => 24,
        })
    }
}

impl StableAction for Skill {
    fn clone_box(&self) -> Box<dyn StableAction> {
        Box::new(*self)
    }
    fn action_name(&self) -> String {
        self.tag().into()
    }
    fn duration(&self) -> usize {
        if *self == Self::Grip {
            16
        } else {
            23
        }
    }
    fn cooltime(&self, _: &StatV1, _: usize) -> usize {
        if *self == Self::Grip {
            GRIP_COOLDOWN
        } else {
            SWORD_COOLDOWN
        }
    }
    fn casting_target(&self) -> CastingTargetV1 {
        CastingTargetV1::EnemyWithoutTower
    }
    fn description(&self) -> String {
        format!("#asset/base/text/champion?description.{ID}.{}", self.tag())
    }
    fn effect(&self) -> Option<StableEffectSpec> {
        Some(StableEffectSpec {
            range: if *self == Self::Grip {
                GRIP_RANGE as u64
            } else {
                SWORD_RANGE as u64
            },
            growth_range: 0,
            start_timing: 0,
            casting: CastingTypeV1::Direction,
            target: self.casting_target(),
            attack_type: AttackTypeV1::Skill,
            effect: Box::new(*self),
        })
    }
    fn can_activate(&self, sim: &StableSim<'_>, owner: usize) -> bool {
        let key = entity_key_ro(sim, owner);
        if busy(key) || warmonger::busy(key) || sun::blocked(sim, owner, false) {
            return false;
        }
        *self == Self::Sword
            || states()
                .get(&key)
                .is_none_or(|s| grip_available(s, sim.tick()))
    }
    fn target_constraint(&self, sim: &StableSim<'_>, owner: usize, target: usize) -> bool {
        let Some((here, at)) = pos(sim, owner).zip(pos(sim, target)) else {
            return false;
        };
        let Some(dir) = aim(here, at) else {
            return false;
        };
        let grid = geometry(sim);
        let recast = *self == Self::Grip
            && states()
                .get(&entity_key_ro(sim, owner))
                .is_some_and(|s| sim.tick() < s.recast_until);
        let range = if recast {
            DASH_RANGE
        } else if *self == Self::Grip {
            GRIP_RANGE
        } else {
            SWORD_RANGE
        };
        let end = along(here, dir, distance(here, at).min(range));
        let reachable = sun::approach(&grid, here, end, range);
        distance(reachable, at) <= if recast { 13_000. } else { 6_000. }
            && (!recast
                || (!blocked_movement(sim, owner) && tower_safe(sim, owner, here, reachable)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_edge_orders_first_contact_and_rejects_out_of_lane_hits() {
        let start = (0., 0.);
        assert_eq!(contact(start, (1., 0.), 60., (24., 0.), 4.), Some(20.));
        assert_eq!(contact(start, (1., 0.), 60., (26., 0.), 8.), Some(18.));
        assert_eq!(contact(start, (1., 0.), 60., (20., 9.), 8.), None);
        assert_eq!(contact(start, (1., 0.), 60., (-9., 0.), 8.), None);
        assert_eq!(contact(start, (1., 0.), 60., (68., 0.), 8.), Some(60.));
    }

    #[test]
    fn recast_window_ends_before_the_shared_cooldown() {
        let s = State {
            ready_at: 740,
            recast_until: 340,
            ..State::default()
        };
        assert!(grip_available(&s, 339));
        assert!(!grip_available(&s, 340));
        assert!(!grip_available(&s, 739));
        assert!(grip_available(&s, 740));
    }

    #[test]
    fn ground_path_clips_before_wall_and_preserves_travel_limit() {
        let grid = Grid::from_rows(&["...#...."; 4]);
        let start = (50_000., 50_000.);
        let end = sun::approach(&grid, start, (145_000., 50_000.), 80_000.);
        assert!(end.0 >= 90_000. && end.0 < 92_000.);
        let short = sun::approach(&grid, start, (145_000., 50_000.), 12_000.);
        assert_eq!(short, (62_000., 50_000.));
    }
}

use crate::domain::DomainOps as _;
