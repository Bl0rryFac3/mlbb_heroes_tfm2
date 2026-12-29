//! Stock ranged action selection, deferred host projectile contacts and owner-scoped marks.
use crate::{audio, distance, entity_key, entity_key_ro, world_u64, EntityKey};
use mod_api_stable::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

type Point = (f64, f64);

const RANGE_BUFF: &str = "mlbb_layla_range";
const HASTE_BUFF: &str = "mlbb_layla_haste";
const RANGE_BONUS: u64 = 8_000;
const RANGE_TICKS: usize = 180;
const SHOT_TIMEOUT: usize = 90;
const MARK_TICKS: usize = 180;
const MARK_RADIUS: f64 = 18_000.;
const STUN_TICKS: u64 = 15;
const BOMB_RANGE: f64 = 96_000.;
const BEAM_RANGE: f64 = 125_000.;
const BEAM_HALF_WIDTH: f64 = 15_000.;
const BEAM_WINDUP: usize = 25;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Basic,
    Bomb,
    Orb,
    Splash,
    Burst,
    Beam,
}

impl Hit {
    fn asset(self) -> &'static str {
        match self {
            Self::Basic => "mlbb_layla_bolt",
            Self::Bomb => "mlbb_layla_slug",
            _ => "mlbb_layla_orb",
        }
    }

    fn hit_effect(self) -> &'static str {
        match self {
            Self::Basic => "mlbb_heroes:mlbb_layla_bolt_hit",
            Self::Bomb => "mlbb_heroes:mlbb_layla_slug_hit",
            _ => "mlbb_heroes:mlbb_layla_orb_hit",
        }
    }

    fn attack_type(self) -> AttackTypeV1 {
        if self == Self::Basic {
            AttackTypeV1::BaseAttack
        } else {
            AttackTypeV1::Skill
        }
    }

    fn damage(self, ad: usize) -> usize {
        match self {
            Self::Basic => ad,
            Self::Bomb => 72 + ad * 70 / 100,
            Self::Orb | Self::Splash => 58 + ad * 55 / 100,
            Self::Burst => 32 + ad * 30 / 100,
            Self::Beam => 130 + ad * 105 / 100,
        }
    }
}

#[derive(Clone, Copy)]
struct Payload {
    kind: Hit,
    origin: Point,
    ad: usize,
    raw: usize,
}

struct Flight {
    payload: Payload,
    target: Option<EntityKey>,
    until: usize,
}

struct Receipt {
    target: EntityKey,
    kind: EntityKindV1,
    payload: Payload,
    at: Point,
    tick: usize,
}

struct Mark {
    target: EntityKey,
    expires: usize,
}

struct Burst {
    origin: Point,
    at: Point,
    ad: usize,
}

struct Beam {
    origin: Point,
    direction: Point,
    ad: usize,
    release: usize,
}

struct Haste {
    end: usize,
    duration: usize,
}

#[derive(Default)]
struct State {
    shots: Vec<Flight>,
    receipts: Vec<Receipt>,
    marks: Vec<Mark>,
    bursts: Vec<Burst>,
    beam: Option<Beam>,
    haste: Option<Haste>,
    last_tick: Option<usize>,
}

static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Mutex::default);
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_LAYLA_TRACE").is_some());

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
    if !state.shots.is_empty()
        || !state.receipts.is_empty()
        || !state.marks.is_empty()
        || !state.bursts.is_empty()
        || state.beam.is_some()
        || state.haste.is_some()
    {
        STATES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, state);
    }
}

fn position(e: &StableEntity<'_, '_>) -> Point {
    let (x, y) = e.pos();
    (x as f64, y as f64)
}

fn structure(kind: EntityKindV1) -> bool {
    matches!(kind, EntityKindV1::Tower | EntityKindV1::Nexus)
}

fn markable(kind: EntityKindV1) -> bool {
    matches!(
        kind,
        EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle
    )
}

fn target(
    sim: &StableSim<'_>,
    team: usize,
    id: usize,
    structures: bool,
) -> Option<(EntityKindV1, Point)> {
    let e = sim.get_entity(id)?;
    let kind = e.kind()?;
    (e.is_alive()
        && e.team() != team
        && (structures || !structure(kind))
        && (e.is_targetable() || structure(kind)))
    .then(|| (kind, position(&e)))
}

fn targets(sim: &StableSim<'_>, team: usize) -> Vec<(usize, EntityKindV1, Point)> {
    (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i).map(|e| e.id()))
        .filter_map(|id| target(sim, team, id, false).map(|(kind, at)| (id, kind, at)))
        .collect()
}

fn range_bonus(level: usize, empowered: bool) -> u64 {
    let growth = [5, 9, 12]
        .into_iter()
        .filter(|&milestone| level >= milestone)
        .count();
    growth as u64 * 4_000 + u64::from(empowered) * RANGE_BONUS
}

fn scaled(raw: usize, span: f64, kind: EntityKindV1) -> usize {
    if structure(kind) {
        raw
    } else {
        let bonus = ((span - 20_000.) / 58_000.).clamp(0., 1.) * 0.12;
        raw + (raw as f64 * bonus).floor() as usize
    }
}

fn crit(seed: u64, chance: usize) -> bool {
    let mixed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    mixed % 100 < chance.min(100) as u64
}

fn shift(p: Point, d: Point, n: f64) -> Point {
    (p.0 + d.0 * n, p.1 + d.1 * n)
}

fn direction(from: Point, to: Point) -> Option<Point> {
    let span = distance(from, to);
    (span > 0.).then(|| ((to.0 - from.0) / span, (to.1 - from.1) / span))
}

fn aim(sim: &StableSim<'_>, from: Point, input: InputTargetV1) -> Option<Point> {
    match InputTargetKindV1::from_code(input.kind) {
        Some(InputTargetKindV1::Dir) => {
            direction((0., 0.), (input.dir_x as f64, input.dir_y as f64))
        }
        Some(InputTargetKindV1::Target) => sim
            .get_entity(input.target_id)
            .and_then(|e| direction(from, position(&e))),
        Some(InputTargetKindV1::Pos) => direction(from, (input.x as f64, input.y as f64)),
        _ => None,
    }
}

fn on_beam(origin: Point, dir: Point, at: Point) -> bool {
    let dx = at.0 - origin.0;
    let dy = at.1 - origin.1;
    let along = dx * dir.0 + dy * dir.1;
    (0. ..=BEAM_RANGE).contains(&along) && (dx * dir.1 - dy * dir.0).abs() <= BEAM_HALF_WIDTH
}

fn point_input(p: Point) -> InputTargetV1 {
    InputTargetV1::pos(world_u64(p.0), world_u64(p.1))
}

fn view(sim: &mut StableSim<'_>, owner: usize, effect: &str, p: Point) {
    if !matches!(
        sim.sim_origin()
            .and_then(|origin| SimOriginKindV1::from_code(origin.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    ) {
        sim.play_view_effect(effect, owner, &point_input(p), 0, 0, 0);
    }
}

fn elevated(p: Point) -> Point {
    (p.0, p.1 - 20_000.)
}

fn ray_view(sim: &mut StableSim<'_>, owner: usize, beam: &Beam, effect: &str) {
    let (dx, dy) = beam.direction;
    let bucket = ((dy.atan2(dx) * 24. / std::f64::consts::TAU).round() as i32).rem_euclid(24);
    let center = shift(elevated(beam.origin), beam.direction, BEAM_RANGE / 2.);
    view(sim, owner, &format!("mlbb_layla_{effect}_{bucket}"), center);
}

fn voice(sim: &mut StableSim<'_>, owner: usize, cue: &str) {
    if audio::voice_in_visible_match(sim) {
        // One request on committed release, with the roster's actor and global locks.
        if cue == "mlbb_layla_voice_basic" {
            audio::play_voice(sim, owner, cue);
        } else {
            audio::play_priority_voice(sim, owner, cue);
        }
    }
}

fn launch(sim: &mut StableSim<'_>, owner: usize, input: InputTargetV1, hit: Hit, seed: u64) {
    let Some(e) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
        return;
    };
    let (from, team, stat) = (position(&e), e.team(), e.stat());
    let directed = hit == Hit::Bomb;
    let (to, muzzle, id) = if directed {
        let Some(d) = aim(sim, from, input) else {
            return;
        };
        (shift(from, d, BOMB_RANGE), shift(from, d, 11_000.), None)
    } else {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let id = input.target_id;
        let Some((_, at)) = target(sim, team, id, hit == Hit::Basic) else {
            return;
        };
        let span = distance(from, at);
        let muzzle =
            direction(from, at).map_or(from, |d| shift(from, d, 11_000_f64.min(span / 2.)));
        (at, muzzle, Some(id))
    };
    let key = entity_key(sim, owner);
    let tracked = id.map(|id| {
        entity_key(sim, id);
        entity_key_ro(sim, id)
    });
    let now = sim.tick();
    let raw = hit.damage(stat.attack)
        * if directed && crit(seed, stat.crit_chance) {
            2
        } else {
            1
        };
    let mut state = take(key);
    state.shots.push(Flight {
        payload: Payload {
            kind: hit,
            origin: from,
            ad: stat.attack,
            raw,
        },
        target: tracked,
        until: now + if directed { 25 } else { SHOT_TIMEOUT },
    });
    save(key, state);
    let ok = sim.spawn_projectile(
        hit.asset(),
        hit.hit_effect(),
        &ProjectileSpawnV1 {
            caster_id: owner,
            team,
            x: world_u64(muzzle.0),
            y: world_u64(muzzle.1),
            radius: 5_000,
            speed: match hit {
                Hit::Basic => 8_000,
                Hit::Bomb => 6_000,
                _ => 4_800,
            },
            move_kind: if directed {
                ProjectileMoveKindV1::Linear
            } else {
                ProjectileMoveKindV1::Target
            }
            .code(),
            target_id: id.unwrap_or_default(),
            target_x: world_u64(to.0),
            target_y: world_u64(to.1),
            penetrate: false,
            attack_type: hit.attack_type().code(),
            casting_type: CastingTypeV1::Targeting.code(),
            casting_target: if hit == Hit::Basic {
                CastingTargetV1::Enemy
            } else {
                CastingTargetV1::EnemyWithoutTower
            }
            .code(),
        },
    );
    if ok {
        let cue = match hit {
            Hit::Basic => "basic",
            Hit::Bomb => "skill",
            _ => "skill2",
        };
        voice(sim, owner, &format!("mlbb_layla_voice_{cue}"));
        trace(|| {
            format!(
                "LAYLA release {hit:?} tick={now} caster={owner} target={id:?} range={:.0}",
                distance(from, to)
            )
        });
    } else {
        let mut state = take(key);
        if let Some(index) = state
            .shots
            .iter()
            .rposition(|f| f.target == tracked && f.payload.kind == hit)
        {
            state.shots.remove(index);
        }
        save(key, state);
    }
}

fn submit(
    sim: &mut StableSim<'_>,
    owner: usize,
    id: usize,
    kind: EntityKindV1,
    at: Point,
    payload: Payload,
) {
    let key = entity_key_ro(sim, owner);
    entity_key(sim, id);
    let identity = entity_key_ro(sim, id);
    {
        let mut state = take(key);
        state.receipts.push(Receipt {
            target: identity,
            kind,
            payload,
            at,
            tick: sim.tick(),
        });
        save(key, state);
    }
    let raw = scaled(payload.raw, distance(payload.origin, at), kind);
    trace(|| {
        format!("LAYLA contact {:?} tick={} caster={owner} target={id} kind={kind:?} range={:.0} raw={raw}",
        payload.kind, sim.tick(), distance(payload.origin, at))
    });
    sim.checked_deal_damage(owner, id, raw, 0, payload.kind.attack_type());
}

impl StableEffectType for Hit {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let Some(e) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
            return;
        };
        let team = e.team();
        let key = entity_key_ro(sim, owner);
        let mut state = take(key);
        let id = input.target_id;
        let identity = entity_key_ro(sim, id);
        let now = sim.tick();
        let receipt = state.shots.iter().position(|f| {
            f.payload.kind == *self && f.target.is_none_or(|t| t == identity) && now < f.until
        });
        let flight = receipt.map(|index| state.shots.remove(index));
        save(key, state);
        let Some((flight, (kind, at))) = flight.zip(target(sim, team, id, *self == Hit::Basic))
        else {
            return;
        };
        let effect = if *self == Hit::Bomb {
            "mlbb_layla_impact"
        } else {
            "mlbb_layla_spark"
        };
        view(sim, owner, effect, elevated(at));
        submit(sim, owner, id, kind, at, flight.payload);

        if *self == Hit::Orb {
            let splash = Payload {
                kind: Hit::Splash,
                ..flight.payload
            };
            for (other, kind, p) in targets(sim, team) {
                if other != id && distance(at, p) <= MARK_RADIUS {
                    submit(sim, owner, other, kind, p, splash);
                }
            }
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (self.damage(stat.attack), 0)
    }
}

#[derive(Clone, Copy)]
enum Cast {
    Shot(Hit),
    Beam,
}

impl StableEffectType for Cast {
    fn apply(&self, sim: &mut StableSim<'_>, seed: u64, owner: usize, input: InputTargetV1) {
        match self {
            Self::Shot(hit) => launch(sim, owner, input, *hit, seed),
            Self::Beam => {
                let Some(e) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
                    return;
                };
                let from = position(&e);
                let Some(direction) = aim(sim, from, input) else {
                    return;
                };
                let beam = Beam {
                    origin: from,
                    direction,
                    ad: e.stat().attack,
                    release: sim.tick() + BEAM_WINDUP,
                };
                let key = entity_key(sim, owner);
                let mut state = take(key);
                ray_view(sim, owner, &beam, "aim");
                state.beam = Some(beam);
                save(key, state);
            }
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (
            match self {
                Self::Shot(hit) => *hit,
                Self::Beam => Hit::Beam,
            }
            .damage(stat.attack),
            0,
        )
    }

    fn may_adjust_range(&self) -> bool {
        matches!(self, Self::Shot(Hit::Basic | Hit::Orb))
    }

    fn range_adjust(&self, caster: &StableEntityView<'_>, _: &StableEntityView<'_>) -> u64 {
        if self.may_adjust_range() {
            range_bonus(caster.level(), caster.has_buff(RANGE_BUFF))
        } else {
            0
        }
    }
}

fn pop_mark(state: &mut State, hit: &Receipt, now: usize) -> bool {
    let has_mark = state
        .marks
        .iter()
        .any(|mark| mark.target == hit.target && now < mark.expires);
    if has_mark || (hit.payload.kind == Hit::Orb && markable(hit.kind)) {
        state.marks.retain(|mark| mark.target != hit.target);
        if hit.payload.kind == Hit::Orb && markable(hit.kind) {
            state.marks.push(Mark {
                target: hit.target,
                expires: now + MARK_TICKS,
            });
        }
    }
    has_mark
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
        let victim = entity_key_ro(sim, target);
        let now = sim.tick();
        let mut state = take(key);
        if let Some(index) = state
            .receipts
            .iter()
            .position(|r| r.target == victim && now <= r.tick + 1)
        {
            let hit = state.receipts.remove(index);
            trace(|| {
                format!(
                    "LAYLA resolved {:?} tick={now} caster={owner} target={target} damage={damage}",
                    hit.payload.kind
                )
            });
            if *damage > 0 && hit.payload.kind != Hit::Burst {
                if hit.payload.kind == Hit::Bomb {
                    let duration = if hit.kind == EntityKindV1::Champion {
                        144
                    } else {
                        72
                    };
                    sim.entity_remove_buff(owner, RANGE_BUFF);
                    sim.add_buff(owner, &BuffV1::timed(RANGE_BUFF, RANGE_TICKS));
                    state.haste = Some(Haste {
                        end: now + duration,
                        duration,
                    });
                    trace(|| {
                        format!(
                            "LAYLA range armed tick={now} caster={owner} duration={RANGE_TICKS}"
                        )
                    });
                }
                if pop_mark(&mut state, &hit, now) {
                    state.bursts.push(Burst {
                        origin: hit.payload.origin,
                        at: hit.at,
                        ad: hit.payload.ad,
                    });
                }
            }
        }
        save(key, state);
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _: u64, _: usize, owner: usize) {
        let key = entity_key_ro(sim, owner);
        let mut state = take(key);
        let Some(e) = sim
            .get_entity(owner)
            .filter(|e| e.is_alive() && !sim.is_end())
        else {
            return;
        };
        let team = e.team();
        let now = sim.tick();
        if state.last_tick == Some(now) {
            save(key, state);
            return;
        }
        state.last_tick = Some(now);
        state.shots.retain(|f| now < f.until);
        state.receipts.retain(|r| now <= r.tick + 1);
        state.marks.retain(|m| {
            now < m.expires
                && entity_key_ro(sim, m.target.entity_id) == m.target
                && target(sim, team, m.target.entity_id, false).is_some()
        });

        if let Some(haste) = &state.haste {
            if now < haste.end {
                let left = haste.end - now;
                if now % 6 == 0 || left + 1 == haste.duration {
                    let mut buff = BuffV1::timed(HASTE_BUFF, left.min(6));
                    buff.move_speed_mult = (35 * left / haste.duration) as i32;
                    sim.entity_remove_buff(owner, HASTE_BUFF);
                    sim.add_buff(owner, &buff);
                }
            } else {
                state.haste = None;
            }
        }

        if now % 3 == 0 {
            for mark in &state.marks {
                if let Some((_, p)) = target(sim, team, mark.target.entity_id, false) {
                    let index = ((MARK_TICKS - (mark.expires - now)) / 3).min(8);
                    view(
                        sim,
                        owner,
                        &format!("mlbb_layla_mark_{index}"),
                        (p.0, p.1 - 40_000.),
                    );
                }
            }
        }

        let beam = if crate::granger::blocked(sim, owner, false) {
            state.beam = None;
            None
        } else if state.beam.as_ref().is_some_and(|b| now >= b.release) {
            state.beam.take()
        } else {
            None
        };
        let bursts = std::mem::take(&mut state.bursts);
        save(key, state);
        if let Some(beam) = beam {
            ray_view(sim, owner, &beam, "beam");
            voice(sim, owner, "mlbb_layla_voice_ult");
            let shot = Payload {
                kind: Hit::Beam,
                origin: beam.origin,
                ad: beam.ad,
                raw: Hit::Beam.damage(beam.ad),
            };
            for (id, kind, at) in targets(sim, team) {
                if sim.is_visible(team, id) && on_beam(beam.origin, beam.direction, at) {
                    submit(sim, owner, id, kind, at, shot);
                }
            }
        }
        for burst in bursts {
            view(sim, owner, "mlbb_layla_burst", elevated(burst.at));
            let shot = Payload {
                kind: Hit::Burst,
                origin: burst.origin,
                ad: burst.ad,
                raw: Hit::Burst.damage(burst.ad),
            };
            for (id, kind, at) in targets(sim, team) {
                if distance(burst.at, at) <= MARK_RADIUS {
                    if kind == EntityKindV1::Champion {
                        sim.checked_apply_cc(owner, id, &CcV1::of_kind(CcKindV1::Stun, STUN_TICKS));
                    }
                    submit(sim, owner, id, kind, at, shot);
                }
            }
        }
    }
}

struct LaylaAi;

impl StablePlayerAi for LaylaAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_layla_beam".into()
    }
    fn priority(&self) -> i32 {
        100
    }
    fn matches(&self, input: &StableAiInit) -> bool {
        input.champion_name.to_ascii_lowercase().contains("layla")
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player_id = ctx.player_id();
        let candidate = (|| {
            let sim = ctx.sim()?;
            let caster = sim.get_player(player_id)?.champion()?;
            let ult = caster.cooldown(SkillSlotV1::Ult)?;
            if !ult.unlocked || ult.charges == 0 || ult.remaining != 0 {
                return None;
            }
            let from = position(&caster);
            let team = caster.team();
            let kill_threshold = Hit::Beam.damage(caster.stat().attack) * 60 / 100;
            let foes: Vec<_> = targets(&sim, team)
                .into_iter()
                .filter(|&(id, kind, at)| {
                    kind == EntityKindV1::Champion
                        && distance(from, at) <= BEAM_RANGE
                        && sim.is_visible(team, id)
                })
                .collect();
            foes.iter()
                .filter_map(|&(id, _, at)| {
                    let d = direction(from, at)?;
                    let count = foes.iter().filter(|(_, _, p)| on_beam(from, d, *p)).count();
                    let hp = sim.get_entity(id)?.hp().0;
                    (count >= 2 || hp <= kill_threshold).then_some((
                        count,
                        std::cmp::Reverse(hp),
                        std::cmp::Reverse(id),
                        d,
                    ))
                })
                .max_by_key(|&(count, hp, id, _)| (count, hp, id))
                .map(|(_, _, _, d)| {
                    InputV1::action(
                        InputKindV1::Ult,
                        InputTargetV1::dir(
                            (d.0 * 100_000.).round() as i64,
                            (d.1 * 100_000.).round() as i64,
                        ),
                    )
                })
        })();
        candidate
            .filter(|input| ctx.is_valid_input(input))
            .or(base.filter(|input| input.kind != InputKindV1::Ult.code()))
    }
}

pub(crate) fn register(module: &mut StableMod) {
    module.add_native_passive("mlbb_heroes:mlbb_layla_passive", Passive);
    module.add_player_input_ai(LaylaAi);
    for hit in [Hit::Basic, Hit::Bomb, Hit::Orb] {
        module.scoped().add_native_effect(hit.hit_effect(), hit);
    }
    for (slot, effect) in [
        ("attack", Cast::Shot(Hit::Basic)),
        ("skill", Cast::Shot(Hit::Bomb)),
        ("skill2", Cast::Shot(Hit::Orb)),
        ("ult", Cast::Beam),
    ] {
        module.scoped().add_native_effect(&format!("mlbb_heroes:mlbb_layla_{slot}"), effect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_milestones_and_hit_window_add_once() {
        let levels = [1, 4, 5, 8, 9, 11, 12, 15];
        assert_eq!(
            levels.map(|level| range_bonus(level, false)),
            [0, 0, 4_000, 4_000, 8_000, 8_000, 12_000, 12_000]
        );
        assert_eq!(
            levels.map(|level| range_bonus(level, true)),
            [8_000, 8_000, 12_000, 12_000, 16_000, 16_000, 20_000, 20_000]
        );
    }

    #[test]
    fn scaling_counts_long_range_units_and_excludes_structures() {
        assert_eq!(scaled(100, 20_000., EntityKindV1::Champion), 100);
        assert_eq!(scaled(100, 49_000., EntityKindV1::Minion), 106);
        assert_eq!(scaled(100, 78_000., EntityKindV1::Jungle), 112);
        assert_eq!(scaled(100, 150_000., EntityKindV1::Epic), 112);
        assert_eq!(scaled(100, 150_000., EntityKindV1::Tower), 100);
        assert_eq!(scaled(100, 150_000., EntityKindV1::Nexus), 100);
    }

    #[test]
    fn beam_rejects_width_end_and_behind_origin() {
        let f = |point| on_beam((5_000., 3_000.), (1., 0.), point);
        assert!(f((130_000., 18_000.)));
        assert!(!f((130_001., 18_000.)));
        assert!(!f((130_000., 18_001.)));
        assert!(!f((4_999., 3_000.)));
        assert!(on_beam((130_000., 3_000.), (-1., 0.), (5_000., 3_000.)));
    }

    #[test]
    fn crit_roll_has_stable_extremes() {
        assert!((0..100).all(|seed| !crit(seed, 0)));
        assert!((0..100).all(|seed| crit(seed, 100)));
    }

    #[test]
    fn mark_is_primary_only_and_recasts_consume_before_refreshing() {
        let identity = EntityKey {
            scope: crate::SimScope::default(),
            entity_id: 2,
            copy: 4,
        };
        let receipt = |kind| Receipt {
            target: identity,
            kind: EntityKindV1::Champion,
            payload: Payload {
                kind,
                origin: (0., 0.),
                ad: 100,
                raw: 100,
            },
            at: (40_000., 0.),
            tick: 50,
        };
        let mut s = State::default();
        assert!(!pop_mark(&mut s, &receipt(Hit::Splash), 50));
        assert!(!pop_mark(&mut s, &receipt(Hit::Orb), 51));
        assert!(pop_mark(&mut s, &receipt(Hit::Orb), 100));
        assert!(pop_mark(&mut s, &receipt(Hit::Basic), 105));
        assert!(!pop_mark(&mut s, &receipt(Hit::Basic), 105));
        pop_mark(&mut s, &receipt(Hit::Orb), 200);
        assert!(!pop_mark(&mut s, &receipt(Hit::Basic), 380));
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
