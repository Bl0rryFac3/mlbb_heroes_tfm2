use super::*;

type Point = (f64, f64);
const BOOM_RANGE: f64 = 78_000.;
const BOOM_SPEED: f64 = 4_200.;
const SMOOCH_RANGE: f64 = 72_000.;
const SMOOCH_RADIUS: f64 = 16_000.;
const CHASE_RANGE: f64 = 31_000.;
const CHASE_SPEED: f64 = 1_550.;
const MORPH_TICKS: usize = 60;
const MORPH: &str = "mlbb_nana_morph";
const BLITZ_RANGE: f64 = 83_000.;
const BLITZ_RADIUS: f64 = 21_000.;
const BLITZ_SLOW: &str = "mlbb_nana_blitz_slow";

#[derive(Clone, Copy)]
struct Enemy {
    id: usize,
    point: Point,
    radius: f64,
    hp: usize,
    champion: bool,
}

struct Boomerang {
    point: Point,
    turn: Point,
    back: bool,
    hits: BTreeSet<usize>,
    ap: usize,
    deadline: usize,
}

struct Smooch {
    position: Point,
    origin: Point,
    land: usize,
    deadline: usize,
    ap: usize,
    grid: Grid,
}

struct Blitz {
    centers: [Point; 3],
    first: usize,
    pulse: usize,
    last_hit: BTreeMap<usize, usize>,
    stunned: BTreeSet<usize>,
    ap: usize,
}

#[derive(Default)]
pub(super) struct Actions {
    boomerang: Option<Boomerang>,
    smooch: Option<Smooch>,
    blitz: Option<Blitz>,
    morphs: BTreeMap<usize, usize>,
    cue: Option<body::Cue>,
}

static ACTIONS: LazyLock<Mutex<HashMap<EntityKey, Actions>>> = LazyLock::new(Mutex::default);

pub(super) fn take_actions(key: EntityKey) -> Actions {
    ACTIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&key)
        .unwrap_or_default()
}

fn save_actions(key: EntityKey, actions: Actions) {
    if actions.boomerang.is_some()
        || actions.smooch.is_some()
        || actions.blitz.is_some()
        || !actions.morphs.is_empty()
        || actions.cue.is_some()
    {
        let mut active = ACTIONS.lock().unwrap_or_else(|e| e.into_inner());
        if active.len() >= 1024 {
            active.retain(|id, _| id.scope == key.scope);
        }
        active.insert(key, actions);
    }
}

pub(super) fn take_cue(sim: &StableSim<'_>, owner: usize) -> Option<body::Cue> {
    ACTIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_mut(&entity_key_ro(sim, owner))
        .and_then(|actions| actions.cue.take())
}

fn point(p: (u64, u64)) -> Point {
    (p.0 as f64, p.1 as f64)
}

fn world(p: Point) -> (u64, u64) {
    (world_u64(p.0), world_u64(p.1))
}

fn step(from: Point, to: Point, length: f64) -> Point {
    let span = distance(from, to);
    if span == 0. {
        return from;
    }
    let ratio = length.min(span) / span;
    (
        from.0 + (to.0 - from.0) * ratio,
        from.1 + (to.1 - from.1) * ratio,
    )
}

fn aim(sim: &StableSim<'_>, from: Point, input: InputTargetV1, range: f64) -> Option<Point> {
    let to = match InputTargetKindV1::from_code(input.kind)? {
        InputTargetKindV1::Target => point(sim.get_entity(input.target_id)?.pos()),
        InputTargetKindV1::Pos => point((input.x, input.y)),
        InputTargetKindV1::Dir => (from.0 + input.dir_x as f64, from.1 + input.dir_y as f64),
        _ => return None,
    };
    Some(step(from, to, range))
}

fn enemies(sim: &StableSim<'_>, team: usize) -> Vec<Enemy> {
    let mut out = (0..sim.entity_count())
        .filter_map(|index| sim.entity_at(index))
        .filter(|e| {
            e.team() != team
                && e.is_alive()
                && e.is_targetable()
                && matches!(
                    e.kind(),
                    Some(
                        EntityKindV1::Champion
                            | EntityKindV1::Minion
                            | EntityKindV1::Jungle
                            | EntityKindV1::Summon
                    )
                )
        })
        .map(|e| Enemy {
            id: e.id(),
            point: point(e.pos()),
            radius: e.radius() as f64,
            hp: e.hp().0,
            champion: e.is_champion(),
        })
        .collect::<Vec<_>>();
    out.sort_by_key(|e| e.id);
    out
}

fn magic(sim: &mut StableSim<'_>, owner: usize, target: usize, raw: usize) {
    sim.checked_deal_damage_typed(owner, target, raw, DamageTypeV1::Ap, AttackTypeV1::Skill);
}

fn spell(base: usize, ratio: usize, ap: usize) -> usize {
    base + ap.saturating_mul(ratio) / 100
}

fn inside(point: Point, enemy: &Enemy, radius: f64) -> bool {
    distance(point, enemy.point) <= radius + enemy.radius.min(6_000.)
}

fn cue(sim: &mut StableSim<'_>, owner: usize, voice: &str, priority: bool) {
    if audio::voice_in_visible_match(sim) {
        if priority {
            audio::play_priority_voice(sim, owner, voice);
        } else {
            audio::play_voice(sim, owner, voice);
        }
    }
}

fn boom_factor(prior: usize) -> usize {
    100 - prior.min(3) * 10
}

impl Boomerang {
    fn advance(
        &mut self,
        sim: &mut StableSim<'_>,
        owner: usize,
        from: Point,
        foes: &[Enemy],
    ) -> bool {
        let now = sim.tick();
        if now >= self.deadline {
            return false;
        }
        let destination = if self.back { from } else { self.turn };
        let previous = self.point;
        self.point = step(previous, destination, BOOM_SPEED);
        if now % 2 == 0 {
            let frame = (now / 2) % 9;
            view(
                sim,
                owner,
                &format!("nana_boom_{frame}"),
                world(self.point),
                2,
            );
        }
        let mut hits = foes
            .iter()
            .filter(|t| {
                !self.hits.contains(&t.id)
                    && crate::segment_distance(t.point, previous, self.point)
                        <= 5_000. + t.radius.min(6_000.)
            })
            .collect::<Vec<_>>();
        hits.sort_by(|a, b| {
            distance(previous, a.point)
                .total_cmp(&distance(previous, b.point))
                .then(a.id.cmp(&b.id))
        });
        for target in hits {
            let damage = spell(112, 64, self.ap) * boom_factor(self.hits.len()) / 100;
            self.hits.insert(target.id);
            magic(sim, owner, target.id, damage);
            view(sim, owner, "nana_contact", world(target.point), 10);
            trace(
                sim,
                format_args!(
                    "boomerang hit owner={owner} target={} return={} damage={damage}",
                    target.id, self.back
                ),
            );
        }
        if self.point == destination {
            if self.back {
                trace(
                    sim,
                    format_args!("boomerang catch owner={owner} path={:?}", self.point),
                );
                return false;
            }
            self.back = true;
        }
        true
    }
}

fn disabled(entity: &StableEntity<'_, '_>, kind: CcKindV1) -> bool {
    (0..entity.cc_count())
        .filter_map(|i| entity.cc_at(i))
        .any(|cc| cc.tick > 0 && cc.kind == kind.code())
}

fn morph(
    sim: &mut StableSim<'_>,
    owner: usize,
    target: Enemy,
    tracked: &mut BTreeMap<usize, usize>,
) {
    let Some(victim) = sim
        .get_entity(target.id)
        .filter(|e| e.is_alive() && e.is_targetable())
    else {
        return;
    };
    if (0..victim.buff_count())
        .filter_map(|i| victim.buff_at(i))
        .any(|buff| buff.cc_immune)
    {
        return;
    }
    for kind in [CcKindV1::BlockAttack, CcKindV1::BlockSkill] {
        sim.checked_apply_cc(owner, target.id, &CcV1::of_kind(kind, MORPH_TICKS as u64));
    }
    sim.entity_remove_buff(target.id, MORPH);
    sim.add_buff(
        target.id,
        &BuffV1 {
            move_speed_mult: -40,
            magic_resistance_mult: -15,
            ..BuffV1::timed(MORPH, MORPH_TICKS)
        },
    );
    tracked.insert(target.id, sim.tick().saturating_add(MORPH_TICKS));
    trace(
        sim,
        format_args!("smooch morph owner={owner} target={}", target.id),
    );
}

impl Smooch {
    fn advance(
        &mut self,
        sim: &mut StableSim<'_>,
        owner: usize,
        team: usize,
        foes: &[Enemy],
        tracked: &mut BTreeMap<usize, usize>,
    ) -> bool {
        let now = sim.tick();
        if now < self.land {
            if (self.land - now) % 3 == 0 {
                let t = 1. - (self.land - now) as f64 / 12.;
                let at = step(
                    self.origin,
                    self.position,
                    distance(self.origin, self.position) * t,
                );
                let rise = 13_000. * (std::f64::consts::PI * t).sin();
                let frame = (12 - (self.land - now)) * 8 / 9;
                view(
                    sim,
                    owner,
                    &format!("nana_toss_{frame}"),
                    world((at.0, at.1 - rise)),
                    3,
                );
            }
            return true;
        }
        if now == self.land {
            view(sim, owner, "nana_landing", world(self.position), 26);
            let mut caught = false;
            for target in foes
                .iter()
                .filter(|e| inside(self.position, e, SMOOCH_RADIUS))
            {
                magic(sim, owner, target.id, spell(100, 45, self.ap));
                if target.champion {
                    caught = true;
                    morph(sim, owner, *target, tracked);
                }
            }
            trace(
                sim,
                format_args!("smooch landing owner={owner} caught={caught}"),
            );
            return !caught && !self.grid.is_wall(self.position.0, self.position.1);
        }
        if now >= self.deadline {
            return false;
        }
        let target = foes
            .iter()
            .filter(|e| {
                e.champion
                    && sim.is_visible(team, e.id)
                    && inside(self.position, e, CHASE_RANGE)
                    && path_is_clear(&self.grid, self.position, e.point)
            })
            .min_by(|a, b| {
                distance(self.position, a.point)
                    .total_cmp(&distance(self.position, b.point))
                    .then(a.id.cmp(&b.id))
            });
        let mut tag = "nana_seed_idle";
        if let Some(target) = target {
            if inside(self.position, target, 5_000.) {
                view(sim, owner, "nana_contact", world(self.position), 12);
                morph(sim, owner, *target, tracked);
                trace(
                    sim,
                    format_args!("smooch chase contact owner={owner} target={}", target.id),
                );
                return false;
            }
            let from = self.position;
            self.position = step(from, target.point, CHASE_SPEED);
            tag = if self.position.0 < from.0 {
                "nana_seed_left"
            } else {
                "nana_seed_right"
            };
        }
        if now % 3 == 0 {
            let frame = (now / 3) % 9;
            view(
                sim,
                owner,
                &format!("{tag}_{frame}"),
                world(self.position),
                3,
            );
        }
        true
    }
}

impl Blitz {
    fn stun_after_hit(&mut self, target: usize) -> bool {
        let previous = self.last_hit.insert(target, self.pulse);
        previous.is_some_and(|last| last + 1 == self.pulse) && self.stunned.insert(target)
    }

    fn advance(&mut self, sim: &mut StableSim<'_>, owner: usize, foes: &[Enemy]) -> bool {
        let due = self.first + self.pulse * 24;
        let now = sim.tick();
        if now < due {
            if due - now == 12 {
                view(
                    sim,
                    owner,
                    "nana_blitz_warning",
                    world(self.centers[self.pulse]),
                    12,
                );
            }
            return true;
        }
        let center = self.centers[self.pulse];
        view(sim, owner, "nana_blitz_paw", world(center), 25);
        trace(
            sim,
            format_args!(
                "blitz pulse owner={owner} pulse={} at={:?}",
                self.pulse + 1,
                center
            ),
        );
        for target in foes.iter().filter(|e| inside(center, e, BLITZ_RADIUS)) {
            magic(sim, owner, target.id, spell(76, 36, self.ap));
            if !target.champion || !sim.get_entity(target.id).is_some_and(|e| e.is_alive()) {
                continue;
            }
            sim.entity_remove_buff(target.id, BLITZ_SLOW);
            sim.add_buff(
                target.id,
                &BuffV1 {
                    move_speed_mult: -20,
                    ..BuffV1::timed(BLITZ_SLOW, 36)
                },
            );
            if self.stun_after_hit(target.id) {
                sim.checked_apply_cc(owner, target.id, &CcV1::stun(42));
                trace(
                    sim,
                    format_args!("blitz stun owner={owner} target={}", target.id),
                );
            }
        }
        self.pulse += 1;
        self.pulse < self.centers.len()
    }
}

pub(super) fn update_actions(sim: &mut StableSim<'_>, owner: usize) {
    let key = entity_key_ro(sim, owner);
    let mut actions = take_actions(key);
    if actions.boomerang.is_none()
        && actions.smooch.is_none()
        && actions.blitz.is_none()
        && actions.morphs.is_empty()
    {
        return;
    }
    let Some(actor) = sim.get_entity(owner) else {
        return;
    };
    let from = point(actor.pos());
    let team = actor.team();
    let targets = enemies(sim, team);
    if let Some(cast) = actions.boomerang.as_mut() {
        if !cast.advance(sim, owner, from, &targets) {
            actions.boomerang = None;
        }
    }
    if let Some(cast) = actions.smooch.as_mut() {
        if !cast.advance(sim, owner, team, &targets, &mut actions.morphs) {
            actions.smooch = None;
        }
    }
    if let Some(cast) = actions.blitz.as_mut() {
        if !cast.advance(sim, owner, &targets) {
            actions.blitz = None;
        }
    }
    let now = sim.tick();
    actions.morphs.retain(|&target, end| {
        let status = sim
            .get_entity(target)
            .filter(|e| e.is_alive() && has_buff(e, MORPH))
            .map(|e| {
                (
                    e.pos(),
                    disabled(&e, CcKindV1::BlockAttack) && disabled(&e, CcKindV1::BlockSkill),
                )
            });
        let Some((at, controlled)) = status else {
            return false;
        };
        if !controlled || now >= *end {
            sim.entity_remove_buff(target, MORPH);
            return false;
        }
        if now % 3 == 0 {
            let frame = now / 3 % 9;
            view(sim, owner, &format!("nana_morph_{frame}"), at, 3);
        }
        true
    });
    save_actions(key, actions);
}

fn basic(sim: &mut StableSim<'_>, owner: usize, input: InputTargetV1, from: Point, team: usize) {
    let id = input.target_id;
    let Some(enemy) = sim
        .get_entity(id)
        .filter(|e| e.is_alive() && e.is_targetable() && e.team() != team)
    else {
        return;
    };
    let at = point(enemy.pos());
    let muzzle = world(step(from, at, 5_000.));
    if sim.spawn_projectile(
        "nana_basic_projectile",
        "mlbb_heroes:mlbb_nana_basic_hit",
        &ProjectileSpawnV1 {
            caster_id: owner,
            team,
            x: muzzle.0,
            y: muzzle.1,
            radius: 5_000,
            speed: 7_000,
            target_id: id,
            attack_type: AttackTypeV1::BaseAttack.code(),
            ..ProjectileSpawnV1::default()
        },
    ) {
        sound(sim, owner, "mlbb_nana_sfx_basic", 3701);
        trace(
            sim,
            format_args!(
                "basic release owner={owner} target={id} range={:.0}",
                distance(from, at)
            ),
        );
    }
}

#[derive(Clone, Copy)]
enum Action {
    Basic,
    BasicHit,
    Boomerang,
    Smooch,
    Blitz,
}

impl StableEffectType for Action {
    fn apply(&self, sim: &mut StableSim<'_>, _: u64, owner: usize, input: InputTargetV1) {
        let Some(actor) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
            return;
        };
        let from = point(actor.pos());
        let team = actor.team();
        let ap = actor.stat().magic_power;
        let now = sim.tick();
        if matches!(self, Self::BasicHit) {
            let attack = actor.stat().attack;
            let target = input.target_id;
            if let Some(victim) = sim
                .get_entity(target)
                .filter(|e| e.team() != team && e.is_alive() && e.is_targetable())
            {
                let pos = victim.pos();
                sim.checked_deal_damage_typed(
                    owner,
                    target,
                    attack,
                    DamageTypeV1::Ad,
                    AttackTypeV1::BaseAttack,
                );
                view(sim, owner, "nana_contact", pos, 10);
                trace(
                    sim,
                    format_args!("basic contact owner={owner} target={target}"),
                );
            }
            return;
        }
        if has_buff(&actor, GIFT_ACTIVE) {
            return;
        }
        let key = entity_key(sim, owner);
        let mut actions = take_actions(key);
        let motion = match self {
            Self::Basic => body::Motion::Attack,
            Self::Boomerang => body::Motion::Skill,
            Self::Smooch => body::Motion::Skill2,
            Self::Blitz => body::Motion::Ult,
            Self::BasicHit => unreachable!(),
        };
        let left = aim(sim, from, input, BLITZ_RANGE)
            .filter(|to| (to.0 - from.0).abs() > 100.)
            .map(|to| to.0 < from.0);
        actions.cue = Some(body::Cue {
            motion,
            left,
            tick: now,
        });
        if matches!(self, Self::Basic) {
            save_actions(key, actions);
            basic(sim, owner, input, from, team);
            return;
        }
        match self {
            Self::Boomerang if actions.boomerang.is_none() => {
                if let Some(to) =
                    aim(sim, from, input, BOOM_RANGE).filter(|to| distance(from, *to) > 1.)
                {
                    let span = distance(from, to);
                    let turn = (
                        from.0 + (to.0 - from.0) * BOOM_RANGE / span,
                        from.1 + (to.1 - from.1) * BOOM_RANGE / span,
                    );
                    actions.boomerang = Some(Boomerang {
                        point: step(from, to, 5_000.),
                        turn: point(world(turn)),
                        back: false,
                        hits: BTreeSet::new(),
                        ap,
                        deadline: now + 75,
                    });
                    cue(sim, owner, "mlbb_nana_voice_skill", false);
                }
            }
            Self::Smooch if actions.smooch.is_none() => {
                if let Some(position) = aim(sim, from, input, SMOOCH_RANGE) {
                    let grid = crate::fanny_flight::grid(sim, None, &units(sim));
                    actions.smooch = Some(Smooch {
                        position,
                        origin: from,
                        land: now + 12,
                        deadline: now + 132,
                        ap,
                        grid,
                    });
                    view(sim, owner, "nana_smooch_warning", world(position), 12);
                    sound(sim, owner, "mlbb_nana_sfx_smooch", 3702);
                }
            }
            Self::Blitz if actions.blitz.is_none() => {
                if let Some(center) = aim(sim, from, input, BLITZ_RANGE) {
                    // Small offsets keep the three warning circles overlapping.
                    let close = step(center, from, 9_000.);
                    let far = (2. * center.0 - close.0, 2. * center.1 - close.1);
                    let centers = [close, center, point(world(far))];
                    actions.blitz = Some(Blitz {
                        centers,
                        first: now + 12,
                        pulse: 0,
                        last_hit: BTreeMap::new(),
                        stunned: BTreeSet::new(),
                        ap,
                    });
                    view(sim, owner, "nana_blitz_warning", world(close), 12);
                    cue(sim, owner, "mlbb_nana_voice_ult", true);
                }
            }
            _ => (),
        }
        save_actions(key, actions);
    }
}

#[derive(Clone, Copy)]
struct NanaAi;

impl StablePlayerAi for NanaAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(*self)
    }
    fn id(&self) -> String {
        "mlbb_nana_ai".into()
    }
    fn priority(&self) -> i32 {
        160
    }
    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name.eq_ignore_ascii_case("mlbb_nana")
            || init.champion_name.eq_ignore_ascii_case("nana")
    }
    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player = ctx.player_id();
        let proposal = {
            let sim = ctx.sim()?;
            let actor = sim.get_player(player)?.champion()?;
            let from = point(actor.pos());
            if has_buff(&actor, GIFT_ACTIVE) {
                let ally_tower = (0..sim.tower_count())
                    .filter_map(|i| sim.get_entity(sim.tower_id_at(i)))
                    .filter(|e| e.team() == actor.team() && e.is_alive())
                    .min_by_key(|e| sim.distance_sq(actor.id(), e.id()));
                let at = ally_tower.map(|tower| tower.pos())?;
                Some(InputV1::move_to(at.0, at.1))
            } else {
                let foes = enemies(&sim, actor.team());
                let ready = |slot| {
                    actor
                        .cooldown(slot)
                        .is_some_and(|cd| cd.unlocked && cd.remaining == 0 && cd.charges > 0)
                };
                let target = foes
                    .iter()
                    .filter(|e| {
                        e.champion
                            && sim.is_visible(actor.team(), e.id)
                            && distance(e.point, from) < BLITZ_RANGE
                    })
                    .min_by(|a, b| {
                        distance(from, a.point)
                            .total_cmp(&distance(from, b.point))
                            .then(a.id.cmp(&b.id))
                    })?;
                let combo = sim
                    .get_entity(target.id)
                    .is_some_and(|e| has_buff(&e, MORPH));
                let clustered = foes.iter().any(|e| {
                    e.champion && e.id != target.id && inside(target.point, e, BLITZ_RADIUS)
                });
                let range = distance(from, target.point);
                let action = if ready(SkillSlotV1::Ult) && (combo || clustered || target.hp < 260) {
                    InputKindV1::Ult
                } else if ready(SkillSlotV1::Skill2)
                    && range <= SMOOCH_RANGE
                    && (range <= 56_000. || clustered)
                {
                    InputKindV1::Skill2
                } else if ready(SkillSlotV1::Skill) && range <= BOOM_RANGE {
                    InputKindV1::Skill
                } else {
                    return base;
                };
                let to = world(target.point);
                Some(InputV1::action(action, InputTargetV1::pos(to.0, to.1)))
            }
        };
        proposal.filter(|input| ctx.is_valid_input(input)).or(base)
    }
}

pub(super) fn register(module: &mut StableMod) {
    for (slot, action) in [
        ("attack", Action::Basic),
        ("basic_hit", Action::BasicHit),
        ("skill", Action::Boomerang),
        ("skill2", Action::Smooch),
        ("ult", Action::Blitz),
    ] {
        module.scoped().add_native_effect(&format!("mlbb_heroes:mlbb_nana_{slot}"), action);
    }
    module.add_player_input_ai(NanaAi);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blitz_uses_adjacent_distinct_pulses_and_one_stun_per_target() {
        let mut blitz = Blitz {
            centers: [(0., 0.); 3],
            first: 24,
            pulse: 0,
            ap: 0,
            last_hit: BTreeMap::new(),
            stunned: BTreeSet::new(),
        };
        assert!(!blitz.stun_after_hit(5));
        assert!(!blitz.stun_after_hit(6));
        assert!(!blitz.stun_after_hit(5));
        blitz.pulse = 1;
        assert!(blitz.stun_after_hit(5));
        blitz.pulse = 2;
        assert!(!blitz.stun_after_hit(5));
        assert!(!blitz.stun_after_hit(6));
    }

    #[test]
    fn boomerang_reaches_new_positions_and_caps_target_falloff() {
        assert_eq!(step((0., 0.), (6., 8.), 5.), (3., 4.));
        assert_eq!(step((3., 4.), (0., 0.), 12.), (0., 0.));
        assert_eq!(
            (boom_factor(0), boom_factor(1), boom_factor(4)),
            (100, 90, 70)
        );
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
