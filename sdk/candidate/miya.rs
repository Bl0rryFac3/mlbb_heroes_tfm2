//! Miya uses stock ranged action selection and host-owned homing arrows.
//! Native hit effects resolve the damage and passive after projectile contact.
use crate::{audio, distance, entity_key, entity_key_ro, world_u64, EntityKey};
use mod_api_stable::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};

type Point = (f64, f64);
const RANGE: f64 = 74_000.;
const SPLIT_RANGE: f64 = 28_000.;
const ECLIPSE_RANGE: f64 = 86_000.;
const ECLIPSE_RADIUS: f64 = 18_000.;
const SHARD_RANGE: f64 = 32_000.;
const ARROW_SPEED: u64 = 9_000;
const ARROW_RECEIPT_TICKS: usize = 90;
const DAMAGE_RECEIPT_TICKS: usize = 1;
const SHADOW_RELEASE_TICKS: usize = 3;
const SHADOW_OFFSET: f64 = 28_000.;
const WINDOW: usize = 240;
const CONCEAL: &str = "mlbb_miya_conceal";
const ROOT: &str = "mlbb_miya_root";
const SLOW: &str = "mlbb_miya_shard_slow";
const MOON_ARROW: &str = "mlbb_miya_moon_arrow";

#[derive(Clone, Copy)]
enum Windup {
    MoonArrow,
    Eclipse(Point, usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArrowKind {
    Primary,
    Split,
    Shadow,
}

impl ArrowKind {
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Primary => (
                "mlbb_miya_primary_arrow",
                "mlbb_heroes:mlbb_miya_primary_hit",
            ),
            Self::Split => ("mlbb_miya_split_arrow", "mlbb_heroes:mlbb_miya_split_hit"),
            Self::Shadow => ("mlbb_miya_shadow_arrow", "mlbb_heroes:mlbb_miya_shadow_hit"),
        }
    }

    fn attack_type(self) -> AttackTypeV1 {
        match self {
            Self::Primary => AttackTypeV1::BaseAttack,
            Self::Split | Self::Shadow => AttackTypeV1::Skill,
        }
    }
}

struct Arrow {
    kind: ArrowKind,
    target: EntityKey,
    attack: usize,
    raw: usize,
    expiry: usize,
}

struct DamageImpact {
    tick: usize,
    target: EntityKey,
    arrow: Option<Arrow>,
}

impl DamageImpact {
    fn is_pending(&self, now: usize) -> bool {
        (self.tick..=self.tick.saturating_add(DAMAGE_RECEIPT_TICKS)).contains(&now)
    }
}

struct ShadowShot {
    release: usize,
    from: Point,
    target: EntityKey,
    attack: usize,
}

struct Eclipse {
    point: Point,
    release: usize,
    attack: usize,
    struck: bool,
    spent: [bool; 6],
    shard_hits: BTreeSet<usize>,
}

#[derive(Default)]
struct State {
    last_tick: Option<usize>,
    stacks: u8,
    blessing_until: usize,
    moon_arrow_until: usize,
    conceal_until: Option<usize>,
    reveal_at: Option<usize>,
    windup: Option<(usize, Windup)>,
    arrows: Vec<Arrow>,
    impacts: Vec<DamageImpact>,
    shadows: Vec<ShadowShot>,
    eclipse: Option<Eclipse>,
    roots: Vec<(EntityKey, usize)>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);

fn take(key: EntityKey) -> State {
    STATES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&key)
        .unwrap_or_default()
}

fn save(key: EntityKey, state: State) {
    if state.windup.is_some()
        || !state.arrows.is_empty()
        || !state.impacts.is_empty()
        || !state.shadows.is_empty()
        || state.eclipse.is_some()
        || !state.roots.is_empty()
        || state.stacks > 0
        || state.moon_arrow_until != 0
        || state.conceal_until.is_some()
        || state.reveal_at.is_some()
    {
        STATES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, state);
    }
}

fn position(entity: &StableEntity<'_, '_>) -> Point {
    let (x, y) = entity.pos();
    (x as f64, y as f64)
}

fn input_point(p: Point) -> InputTargetV1 {
    InputTargetV1::pos(world_u64(p.0), world_u64(p.1))
}

fn view(sim: &mut StableSim<'_>, owner: usize, name: &str, at: Point) {
    if audio::voice_in_match_view(sim) {
        sim.play_view_effect(
            &format!("mlbb_miya_{name}"),
            owner,
            &input_point(at),
            0,
            0,
            0,
        );
    }
}

fn voice(sim: &mut StableSim<'_>, owner: usize, cue: &str, priority: bool) {
    if !audio::voice_in_match_view(sim) {
        return;
    }
    if priority {
        audio::play_priority_voice(sim, owner, cue);
    } else {
        audio::play_voice(sim, owner, cue);
    }
}

fn in_combat(kind: EntityKindV1) -> bool {
    matches!(
        kind,
        EntityKindV1::Champion
            | EntityKindV1::Minion
            | EntityKindV1::Jungle
            | EntityKindV1::Epic
            | EntityKindV1::Serpen
    )
}

fn ability_target(kind: EntityKindV1) -> bool {
    in_combat(kind) || kind == EntityKindV1::Summon
}

fn enemy(
    sim: &StableSim<'_>,
    team: usize,
    id: usize,
    visible: bool,
) -> Option<(EntityKindV1, Point)> {
    let entity = sim.get_entity(id)?;
    (entity.is_alive()
        && entity.is_targetable()
        && entity.team() != team
        && (!visible || sim.is_visible(team, id)))
    .then(|| (entity.kind(), position(&entity)))
    .and_then(|(kind, p)| kind.map(|kind| (kind, p)))
}

fn projectile_target(sim: &StableSim<'_>, team: usize, id: usize) -> Option<(EntityKindV1, Point)> {
    let entity = sim.get_entity(id)?;
    let kind = entity.kind()?;
    // The host chooses and filters projectile contacts. Its generic
    // targetability query is not the committed-action check for structures.
    (entity.is_alive() && entity.team() != team).then(|| (kind, position(&entity)))
}

fn valid_aim(sim: &StableSim<'_>, team: usize, target: EntityKey) -> Option<(EntityKindV1, Point)> {
    (entity_key_ro(sim, target.entity_id) == target)
        .then(|| projectile_target(sim, team, target.entity_id))
        .flatten()
}

fn eclipse_damage(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    target: usize,
    raw: usize,
) {
    // Eclipse shares the untyped damage hook with arrows. Record its packets
    // so an Eclipse hit cannot claim a primary arrow's receipt.
    entity_key(sim, target);
    state.impacts.push(DamageImpact {
        tick: sim.tick(),
        target: entity_key_ro(sim, target),
        arrow: None,
    });
    sim.checked_deal_damage(owner, target, raw, 0, AttackTypeV1::Skill);
}

fn stamp_buff(sim: &mut StableSim<'_>, id: usize, buff: &BuffV1) {
    sim.entity_remove_buff(id, buff.name());
    sim.add_buff(id, buff);
}

fn set_stacks(sim: &mut StableSim<'_>, state: &mut State, owner: usize, stacks: u8) {
    if state.stacks > 0 {
        sim.entity_remove_buff(owner, &format!("mlbb_miya_stacks_{}", state.stacks));
    }
    state.stacks = stacks;
    state.blessing_until = if stacks == 0 { 0 } else { sim.tick() + WINDOW };
    if stacks > 0 {
        let mut buff = BuffV1::timed(&format!("mlbb_miya_stacks_{stacks}"), WINDOW);
        buff.attack_speed_mult = i32::from(stacks) * 4;
        stamp_buff(sim, owner, &buff);
    }
}

fn exit_conceal(sim: &mut StableSim<'_>, state: &mut State, owner: usize, delay: usize) {
    if state.conceal_until.take().is_some() {
        sim.entity_remove_buff(owner, CONCEAL);
        set_stacks(sim, state, owner, 5);
        state.reveal_at = Some(sim.tick() + delay);
    }
}

fn cleanse(sim: &mut StableSim<'_>, owner: usize) {
    let Some(entity) = sim.get_entity(owner) else {
        return;
    };
    if (0..entity.buff_count())
        .filter_map(|i| entity.buff_at(i))
        .any(|buff| buff.name() == "mlbb_franco_ult_grip")
    {
        return;
    }

    // The stable host only exposes an all-CC clear. Keep forced displacement
    // and any unknown CC intact, including when paired with a removable effect.
    let mut removable = false;
    for cc in (0..entity.cc_count())
        .filter_map(|i| entity.cc_at(i))
        .filter(|cc| cc.tick > 0)
    {
        match CcKindV1::from_code(cc.kind) {
            Some(CcKindV1::Animation) => (),
            Some(
                CcKindV1::Airborne
                | CcKindV1::Stun
                | CcKindV1::Bind
                | CcKindV1::BlockAttack
                | CcKindV1::BlockSkill
                | CcKindV1::Fear
                | CcKindV1::Taunt
                | CcKindV1::Charm,
            ) => {
                removable = true;
            }
            _ => return,
        }
    }
    if removable {
        sim.entity_clear_cc(owner);
    }
}

fn fire_arrow(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    from: Point,
    target: usize,
    kind: ArrowKind,
    attack: usize,
    raw: usize,
) -> bool {
    let Some(team) = sim.get_entity(owner).map(|entity| entity.team()) else {
        return false;
    };
    let Some((_, to)) = projectile_target(sim, team, target) else {
        return false;
    };
    // Read back the identity marker because some host entities, including
    // structures, may decline stat buffs. A valid target can still be shot.
    entity_key(sim, target);
    let tracked = entity_key_ro(sim, target);
    let span = distance(from, to);
    let muzzle_fraction = (6_500. / span.max(1.)).min(0.5);
    let muzzle = (
        from.0 + (to.0 - from.0) * muzzle_fraction,
        from.1 + (to.1 - from.1) * muzzle_fraction,
    );
    let (name, effect) = kind.names();
    let speed = if kind == ArrowKind::Shadow {
        (span / 5.).clamp(6_000., 26_000.).round() as u64
    } else {
        ARROW_SPEED
    };
    if !sim.spawn_projectile(
        name,
        effect,
        &ProjectileSpawnV1 {
            caster_id: owner,
            team,
            x: world_u64(muzzle.0),
            y: world_u64(muzzle.1),
            radius: 6_000,
            speed,
            move_kind: ProjectileMoveKindV1::Target.code(),
            target_id: target,
            target_x: world_u64(to.0),
            target_y: world_u64(to.1),
            penetrate: false,
            attack_type: kind.attack_type().code(),
            casting_type: CastingTypeV1::Targeting.code(),
            casting_target: CastingTargetV1::Enemy.code(),
        },
    ) {
        return false;
    }
    state.arrows.push(Arrow {
        kind,
        target: tracked,
        attack,
        raw,
        expiry: sim.tick() + ARROW_RECEIPT_TICKS,
    });
    true
}

fn choose_splits(
    sim: &StableSim<'_>,
    team: usize,
    from: Point,
    primary: usize,
    center: Point,
) -> Vec<usize> {
    let mut choices: Vec<_> = (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter_map(|entity| {
            let id = entity.id();
            if id == primary {
                return None;
            }
            let (kind, at) = enemy(sim, team, id, true)?;
            let separation = distance(center, at);
            (ability_target(kind) && separation <= SPLIT_RANGE && distance(from, at) <= RANGE)
                .then_some((separation, id))
        })
        .collect();
    choices.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    choices.dedup_by_key(|candidate| candidate.1);
    choices.into_iter().take(2).map(|(_, id)| id).collect()
}

fn launch_basic(sim: &mut StableSim<'_>, state: &mut State, owner: usize, target: usize) -> bool {
    let Some(entity) = sim.get_entity(owner) else {
        return false;
    };
    let (from, team, attack) = (position(&entity), entity.team(), entity.stat().attack);
    let Some((_, to)) = projectile_target(sim, team, target) else {
        return false;
    };
    // The host already validated selection and called the committed release.
    // Center distance and visibility here can differ from its cast validation.
    let empowered = sim.tick() < state.moon_arrow_until;
    let raw = attack + if empowered { 6 } else { 0 };
    if !fire_arrow(
        sim,
        state,
        owner,
        from,
        target,
        ArrowKind::Primary,
        attack,
        raw,
    ) {
        return false;
    }
    if empowered {
        for id in choose_splits(sim, team, from, target, to) {
            fire_arrow(
                sim,
                state,
                owner,
                from,
                id,
                ArrowKind::Split,
                attack,
                raw * 30 / 100,
            );
        }
    }
    true
}

fn moon_blessing(
    sim: &mut StableSim<'_>,
    state: &mut State,
    owner: usize,
    arrow: &Arrow,
    from: Point,
    impact: Point,
) {
    if state.stacks > 0 && sim.tick() >= state.blessing_until {
        set_stacks(sim, state, owner, 0);
    }
    let had_full_stacks = state.stacks == 5;
    set_stacks(sim, state, owner, (state.stacks + 1).min(5));
    if !had_full_stacks {
        return;
    }
    let facing = if impact.0 < from.0 { -1. } else { 1. };
    let staged = (from.0 - facing * SHADOW_OFFSET, from.1 + 3_000.);
    // Lane Test records view events with an unknown simulation origin. Leave
    // the voice gate on audio and let the host record the visual for replay.
    sim.play_view_effect(
        if facing < 0. {
            "mlbb_miya_echo_left"
        } else {
            "mlbb_miya_echo_right"
        },
        owner,
        &input_point(staged),
        0,
        0,
        0,
    );
    state.shadows.push(ShadowShot {
        release: sim.tick() + SHADOW_RELEASE_TICKS,
        from: staged,
        target: arrow.target,
        attack: arrow.attack,
    });
}

fn release_shadows(sim: &mut StableSim<'_>, state: &mut State, owner: usize, team: usize) {
    for shot in std::mem::take(&mut state.shadows) {
        if sim.tick() < shot.release {
            state.shadows.push(shot);
        } else if valid_aim(sim, team, shot.target).is_some() {
            fire_arrow(
                sim,
                state,
                owner,
                shot.from,
                shot.target.entity_id,
                ArrowKind::Shadow,
                shot.attack,
                14 + shot.attack * 15 / 100,
            );
        }
    }
}

impl StableEffectType for ArrowKind {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let Some(entity) = sim.get_entity(owner).filter(|entity| entity.is_alive()) else {
            return;
        };
        let team = entity.team();
        let key = entity_key_ro(sim, owner);
        let mut state = take(key);
        let now = sim.tick();
        let target = entity_key_ro(sim, input.target_id);
        if let Some(index) = state
            .arrows
            .iter()
            .position(|arrow| arrow.kind == *self && arrow.target == target && now < arrow.expiry)
        {
            let arrow = state.arrows.remove(index);
            if projectile_target(sim, team, input.target_id).is_some() {
                let raw = arrow.raw;
                state.impacts.push(DamageImpact {
                    tick: now,
                    target,
                    arrow: Some(arrow),
                });
                save(key, state);
                // TFM2 resolves this packet after the projectile callback.
                // The owner's damage hook confirms the result.
                sim.checked_deal_damage(owner, input.target_id, raw, 0, self.attack_type());
                return;
            }
        }
        save(key, state);
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        let raw = match self {
            Self::Primary => stat.attack,
            Self::Split => (stat.attack + 6) * 30 / 100,
            Self::Shadow => 14 + stat.attack * 15 / 100,
        };
        (raw, 0)
    }
}

fn enemies_in_area(
    sim: &StableSim<'_>,
    team: usize,
    center: Point,
    radius: f64,
) -> Vec<(usize, Point)> {
    (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i).map(|entity| entity.id()))
        .filter_map(|id| {
            let (kind, point) = enemy(sim, team, id, false)?;
            (ability_target(kind) && distance(center, point) <= radius).then_some((id, point))
        })
        .collect()
}

fn is_rooted(sim: &StableSim<'_>, id: usize) -> bool {
    sim.get_entity(id).is_some_and(|entity| {
        (0..entity.cc_count())
            .filter_map(|i| entity.cc_at(i))
            .any(|cc| cc.tick > 0 && cc.kind == CcKindV1::Bind.code())
    })
}

fn shift(point: Point, direction: Point, length: f64) -> Point {
    (
        point.0 + direction.0 * length,
        point.1 + direction.1 * length,
    )
}

fn update_eclipse(sim: &mut StableSim<'_>, state: &mut State, owner: usize, team: usize) {
    let Some(mut cast) = state.eclipse.take() else {
        return;
    };
    let now = sim.tick();
    let age = now.saturating_sub(cast.release);
    if age < 24 {
        // Renewable frame effects stop with the cast when its owner dies.
        view(sim, owner, "warning", cast.point);
        if age >= 16 {
            view(sim, owner, &format!("fall_{}", (age - 16) / 2), cast.point);
        }
    }
    if age >= 24 && !cast.struck {
        cast.struck = true;
        view(sim, owner, "impact", cast.point);
        for (id, _) in enemies_in_area(sim, team, cast.point, ECLIPSE_RADIUS) {
            // Control can still land against a shield or a zero-damage receipt.
            eclipse_damage(sim, state, owner, id, 85 + cast.attack * 45 / 100);
            if sim.get_entity(id).is_some_and(|entity| entity.is_alive()) {
                sim.checked_apply_cc(owner, id, &CcV1::of_kind(CcKindV1::Bind, 48));
                if is_rooted(sim, id) {
                    stamp_buff(sim, id, &BuffV1::timed(ROOT, 48));
                    state.roots.push((entity_key(sim, id), now + 48));
                }
            }
        }
    }
    if age < 25 {
        state.eclipse = Some(cast);
        return;
    }

    let step = age - 25;
    const TRAVEL: usize = 12;
    if step >= TRAVEL {
        return;
    }
    let start = SHARD_RANGE * step as f64 / TRAVEL as f64;
    let end = SHARD_RANGE * (step + 1) as f64 / TRAVEL as f64;
    let enemies = enemies_in_area(sim, team, cast.point, SHARD_RANGE + 2_500.);
    for i in 0..cast.spent.len() {
        if cast.spent[i] {
            continue;
        }
        let angle = i as f64 * std::f64::consts::TAU / 6.;
        let direction = (angle.cos(), angle.sin());
        let at = shift(cast.point, direction, end);
        let first = enemies
            .iter()
            .filter_map(|&(id, p)| {
                let (x, y) = (p.0 - cast.point.0, p.1 - cast.point.1);
                let along = x * direction.0 + y * direction.1;
                let cross = (x * direction.1 - y * direction.0).abs();
                (along >= ECLIPSE_RADIUS
                    && along >= start - 2_000.
                    && along <= end + 2_000.
                    && cross <= 2_500.)
                    .then_some((along, id, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        if let Some((_, id, point)) = first {
            cast.spent[i] = true;
            if cast.shard_hits.insert(id)
                && sim.get_entity(id).is_some_and(|entity| entity.is_alive())
            {
                eclipse_damage(sim, state, owner, id, 18 + cast.attack * 16 / 100);
                let mut slow = BuffV1::timed(SLOW, 72);
                slow.move_speed_mult = -25;
                if sim.get_entity(id).is_some_and(|entity| entity.is_alive()) {
                    stamp_buff(sim, id, &slow);
                }
                view(sim, owner, "spark", point);
            }
        } else {
            view(sim, owner, &format!("shard_{i}_{}", step % 5), at);
        }
    }
    if step + 1 < TRAVEL && cast.spent.iter().any(|spent| !spent) {
        state.eclipse = Some(cast);
    }
}

fn can_finish_windup(sim: &StableSim<'_>, owner: usize) -> bool {
    let Some(entity) = sim.get_entity(owner) else {
        return false;
    };
    (0..entity.cc_count())
        .filter_map(|i| entity.cc_at(i))
        .filter(|cc| cc.tick > 0)
        .all(|cc| match CcKindV1::from_code(cc.kind) {
            Some(
                CcKindV1::Stun
                | CcKindV1::Airborne
                | CcKindV1::ForceMove
                | CcKindV1::Fear
                | CcKindV1::Taunt
                | CcKindV1::Charm
                | CcKindV1::BlockSkill,
            ) => false,
            _ => true,
        })
}

fn tick_windup(sim: &mut StableSim<'_>, state: &mut State, owner: usize) {
    let Some((due, windup)) = state.windup else {
        return;
    };
    if !can_finish_windup(sim, owner) {
        state.windup = None;
        return;
    }
    let now = sim.tick();
    if now < due {
        return;
    }
    state.windup = None;
    match windup {
        Windup::MoonArrow => {
            state.moon_arrow_until = now + WINDOW;
            stamp_buff(sim, owner, &BuffV1::timed(MOON_ARROW, WINDOW));
            voice(sim, owner, "mlbb_miya_voice_skill", false);
        }
        Windup::Eclipse(point, attack) => {
            state.eclipse = Some(Eclipse {
                point,
                release: now,
                attack,
                struck: false,
                spent: [false; 6],
                shard_hits: BTreeSet::new(),
            });
            voice(sim, owner, "mlbb_miya_voice_skill2", false);
        }
    }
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

    fn on_attack(
        &mut self,
        sim: &mut StableSim<'_>,
        _: usize,
        owner: usize,
        target: usize,
        damage: &mut usize,
    ) {
        let key = entity_key_ro(sim, owner);
        let target_key = entity_key_ro(sim, target);
        let now = sim.tick();
        let mut state = take(key);
        if let Some(index) = state
            .impacts
            .iter()
            .position(|impact| impact.target == target_key && impact.is_pending(now))
        {
            let impact = state.impacts.remove(index);
            if let Some(arrow) = impact.arrow.filter(|_| *damage > 0) {
                if let Some(entity) = sim.get_entity(owner).filter(|entity| entity.is_alive()) {
                    let from = position(&entity);
                    if let Some((kind, at)) = projectile_target(sim, entity.team(), target) {
                        view(sim, owner, "spark", (at.0, at.1 - 21_000.));
                        if arrow.kind == ArrowKind::Primary
                            && (in_combat(kind) || kind == EntityKindV1::Tower)
                        {
                            moon_blessing(sim, &mut state, owner, &arrow, from, at);
                        }
                    }
                }
            }
        }
        save(key, state);
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, player: usize) {
        if let Some(id) = sim
            .player_at(player)
            .and_then(|p| p.champion())
            .map(|e| e.id())
        {
            clear_state(sim, id);
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let Some(entity) = sim
            .get_entity(owner)
            .filter(|e| e.is_alive() && !sim.is_end())
        else {
            clear_state(sim, owner);
            return;
        };
        let (from, team) = (position(&entity), entity.team());
        let mut state = take(key);
        let now = sim.tick();
        if state.last_tick == Some(now) {
            save(key, state);
            return;
        }
        state.last_tick = Some(now);
        if state.stacks > 0 && now >= state.blessing_until {
            set_stacks(sim, &mut state, owner, 0);
        }
        if now >= state.moon_arrow_until {
            state.moon_arrow_until = 0;
        }
        if let Some(until) = state.conceal_until {
            if now >= until {
                exit_conceal(sim, &mut state, owner, 0);
            } else if !sim.entity_set_invisible(owner, (until - now).min(2)) {
                exit_conceal(sim, &mut state, owner, 2);
            }
        }
        if state.reveal_at.is_some_and(|at| now >= at) {
            state.reveal_at = None;
            view(sim, owner, "reveal", (from.0, from.1 - 20_000.));
        }
        tick_windup(sim, &mut state, owner);
        state.arrows.retain(|arrow| now < arrow.expiry);
        state.impacts.retain(|impact| impact.is_pending(now));
        release_shadows(sim, &mut state, owner, team);
        update_eclipse(sim, &mut state, owner, team);
        state.roots.retain(|&(target, until)| {
            let id = target.entity_id;
            if entity_key_ro(sim, id) != target || now >= until {
                return false;
            }
            if is_rooted(sim, id) {
                return true;
            }
            sim.entity_remove_buff(id, ROOT);
            false
        });
        if sim
            .get_entity(owner)
            .is_some_and(|entity| entity.is_alive())
        {
            save(key, state);
        }
    }
}

fn clear_state(sim: &mut StableSim<'_>, owner: usize) {
    let state = take(entity_key_ro(sim, owner));
    if state.stacks > 0 {
        sim.entity_remove_buff(owner, &format!("mlbb_miya_stacks_{}", state.stacks));
    }
    sim.entity_remove_buff(owner, MOON_ARROW);
    sim.entity_remove_buff(owner, CONCEAL);
}

#[derive(Clone, Copy)]
enum Action {
    Basic,
    MoonArrow,
    Eclipse,
    HiddenMoonlight,
}

impl StableEffectType for Action {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        let Some(entity) = sim.get_entity(owner).filter(|entity| entity.is_alive()) else {
            return;
        };
        let (from, team, attack) = (position(&entity), entity.team(), entity.stat().attack);
        let now = sim.tick();
        let windup = match self {
            Self::Basic if input.kind == InputTargetKindV1::Target.code() => {
                // The host calls this effect at the committed release, after
                // the stock six-tick windup and its cancellation checks.
                let key = entity_key(sim, owner);
                let mut state = take(key);
                if launch_basic(sim, &mut state, owner, input.target_id) {
                    exit_conceal(sim, &mut state, owner, 2);
                    voice(sim, owner, "mlbb_miya_voice_basic", false);
                }
                save(key, state);
                return;
            }
            Self::MoonArrow => Some((now + 1, Windup::MoonArrow)),
            Self::Eclipse => {
                let result = match InputTargetKindV1::from_code(input.kind) {
                    Some(InputTargetKindV1::Pos) => Some((input.x as f64, input.y as f64)),
                    Some(InputTargetKindV1::Target) => {
                        enemy(sim, team, input.target_id, true).map(|(_, p)| p)
                    }
                    _ => None,
                };
                let Some(point) = result.filter(|&p| distance(from, p) <= ECLIPSE_RANGE) else {
                    return;
                };
                Some((now + 8, Windup::Eclipse(point, attack)))
            }
            Self::HiddenMoonlight => None,
            _ => return,
        };
        if windup.is_some() && !can_finish_windup(sim, owner) {
            return;
        }
        let key = entity_key(sim, owner);
        let mut state = take(key);
        state.windup = windup;
        if matches!(self, Self::HiddenMoonlight) {
            cleanse(sim, owner);
            let mut haste = BuffV1::timed(CONCEAL, 90);
            haste.move_speed_mult = 35;
            stamp_buff(sim, owner, &haste);
            state.reveal_at = None;
            state.conceal_until = Some(now + 90);
            if !sim.entity_set_invisible(owner, 2) {
                // Preserve the approved haste-and-stack fallback when the host
                // cannot supply an invisibility lease.
                state.conceal_until = None;
                set_stacks(sim, &mut state, owner, 5);
            }
            voice(sim, owner, "mlbb_miya_voice_ult", true);
        } else {
            exit_conceal(sim, &mut state, owner, 2);
        }
        save(key, state);
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (
            match self {
                Self::Basic => stat.attack,
                Self::Eclipse => 85 + stat.attack * 45 / 100,
                Self::MoonArrow | Self::HiddenMoonlight => 0,
            },
            0,
        )
    }
}

pub(crate) fn register(module: &mut StableMod) {
    module.add_native_passive("mlbb_heroes:mlbb_miya_passive", Passive);
    for arrow in [ArrowKind::Primary, ArrowKind::Split, ArrowKind::Shadow] {
        module.scoped().add_native_effect(arrow.names().1, arrow);
    }
    for (slot, action) in [
        ("attack", Action::Basic),
        ("skill", Action::MoonArrow),
        ("skill2", Action::Eclipse),
        ("ult", Action::HiddenMoonlight),
    ] {
        module.scoped().add_native_effect(&format!("mlbb_heroes:mlbb_miya_{slot}"), action);
    }
}

#[cfg(test)]
#[path = "miya_tests.rs"]
mod tests;

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
