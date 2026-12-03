use super::*;
use crate::{distance, granger};

const RANGE: f64 = 64_000.;
const STEP: f64 = 6_400.;
const MUZZLE: f64 = 9_000.;
const WIDTH: f64 = 2_600.;
const WAVES: usize = 3;
const SPACING: usize = 11;

struct Card {
    at: Point,
    dir: Point,
    remaining: f64,
    angle: i32,
    first_step: bool,
}

struct Volley {
    dir: Point,
    next: usize,
    waves: usize,
    damage: usize,
    flying: Vec<Card>,
    per_target: HashMap<EntityKey, usize>,
}

#[derive(Default)]
pub(super) struct Cards(Option<Volley>);

impl Cards {
    pub(super) fn active(&self) -> bool {
        self.0.is_some()
    }
}

pub(super) fn raw(ap: usize) -> usize {
    38 + ap * 20 / 100
}

fn rotate(dir: Point, degrees: f64) -> Point {
    let (s, c) = degrees.to_radians().sin_cos();
    (dir.0 * c - dir.1 * s, dir.0 * s + dir.1 * c)
}

fn angle(dir: Point) -> i32 {
    ((dir.1.atan2(dir.0).to_degrees() / 10.).round() as i32).rem_euclid(36)
}

pub(super) fn cast(sim: &mut StableSim<'_>, owner: usize, input: InputTargetV1) {
    let Some(actor) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
        return;
    };
    if granger::blocked(sim, owner, false) {
        return;
    }
    let Some(dir) = aim(sim, point(&actor), input) else {
        return;
    };
    let damage = raw(actor.stat().magic_power);
    let key = entity_key(sim, owner);
    let now = sim.tick();
    let mut guard = states();
    let cards = &mut guard.entry(key).or_default().cards;
    if cards.active() {
        return;
    }
    cards.0 = Some(Volley {
        dir,
        next: now,
        waves: 0,
        damage,
        flying: Vec::new(),
        per_target: HashMap::new(),
    });
    drop(guard);
    combat_voice(sim, owner, "skill", "mlbb_gusion_sfx_s2_throw", 4001, input);
}

fn entry(from: Point, dir: Point, reach: f64, target: Point, radius: f64) -> Option<f64> {
    let (dx, dy) = (target.0 - from.0, target.1 - from.1);
    let along = dx * dir.0 + dy * dir.1;
    let side = dx * dir.1 - dy * dir.0;
    if side.abs() > radius {
        return None;
    }
    let half = (radius * radius - side * side).sqrt();
    let first = (along - half).max(0.);
    (along + half >= 0. && first <= reach).then_some(first)
}

fn contact(
    sim: &StableSim<'_>,
    team: usize,
    from: Point,
    dir: Point,
    reach: f64,
) -> Option<(usize, f64)> {
    (0..sim.entity_count())
        .filter_map(|i| sim.entity_at(i))
        .filter(|e| enemy(e, team, false))
        .filter_map(|e| {
            entry(from, dir, reach, point(&e), WIDTH + e.radius() as f64).map(|at| (e.id(), at))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
}

fn hit_damage(hits: &mut usize, raw: usize) -> usize {
    *hits += 1;
    if *hits <= 3 {
        raw
    } else {
        raw / 2
    }
}

pub(super) fn update(
    sim: &mut StableSim<'_>,
    owner: usize,
    team: usize,
    cards: &mut Cards,
) -> Vec<(usize, usize)> {
    let Some(volley) = cards.0.as_mut() else {
        return Vec::new();
    };
    let now = sim.tick();
    if volley.waves < WAVES && granger::blocked(sim, owner, false) {
        volley.waves = WAVES;
    }
    if volley.waves < WAVES && now >= volley.next {
        if let Some(from) = sim.get_entity(owner).map(|e| point(&e)) {
            // Fixed aim, with each wave originating from Harley's current wand position.
            for offset in [-12., 0., 12.] {
                let dir = rotate(volley.dir, offset);
                volley.flying.push(Card {
                    at: from,
                    dir,
                    remaining: RANGE,
                    angle: angle(dir),
                    first_step: true,
                });
            }
            volley.waves += 1;
            volley.next = now + SPACING;
            if volley.waves > 1 {
                sound(
                    sim,
                    owner,
                    "mlbb_harley_sfx_card_wave",
                    4020 + volley.waves,
                    pos(from),
                );
            }
            trace(
                sim,
                owner,
                format_args!("wave={} direction={:?}", volley.waves, volley.dir),
            );
        }
    }
    let mut damage = Vec::new();
    volley.flying.retain_mut(|card| {
        let initial = if card.first_step { MUZZLE } else { 0. };
        card.first_step = false;
        let step = (STEP + initial).min(card.remaining);
        let hit = contact(sim, team, card.at, card.dir, step);
        let travel = hit.map_or(step, |(_, distance)| distance);
        if art_visible(sim) {
            let at = shift(card.at, card.dir, (initial.min(travel) + travel) * 0.5);
            view(
                sim,
                owner,
                &format!("mlbb_harley_card_{}", card.angle),
                (at.0, at.1 - 7_000.),
            );
        }
        if let Some((id, _)) = hit {
            let count = volley.per_target.entry(entity_key(sim, id)).or_default();
            let raw = hit_damage(count, volley.damage);
            let at = shift(card.at, card.dir, travel);
            view(sim, owner, "mlbb_harley_contact", (at.0, at.1 - 7_000.));
            sound(sim, owner, "mlbb_harley_sfx_card_contact", 4006, pos(at));
            trace(
                sim,
                owner,
                format_args!(
                    "card_contact target={id} index={count} direction={:?}",
                    card.dir
                ),
            );
            damage.push((id, raw));
            return false;
        }
        card.at = shift(card.at, card.dir, step);
        card.remaining -= step;
        card.remaining > 0.
    });
    if volley.waves == WAVES && volley.flying.is_empty() {
        cards.0 = None;
    }
    damage
}

fn ready(actor: &StableEntity<'_, '_>, slot: SkillSlotV1) -> bool {
    actor
        .cooldown(slot)
        .is_some_and(|cd| cd.unlocked && cd.remaining == 0 && cd.charges > 0)
}

#[derive(Clone, Copy)]
pub(super) struct HarleyAi;

impl StablePlayerAi for HarleyAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(*self)
    }

    fn id(&self) -> String {
        "mlbb_harley_positioning".into()
    }

    fn priority(&self) -> i32 {
        100
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name.to_ascii_lowercase().contains("harley")
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let player = ctx.player_id();
        let proposal = (|| {
            let sim = ctx.sim()?;
            let e = sim.get_player(player)?.champion()?;
            if !e.is_alive() || granger::blocked(&sim, e.id(), false) {
                return None;
            }
            let at = point(&e);
            let team = e.team();
            let (id, toward, reach) = (0..sim.champion_count())
                .filter_map(|i| sim.get_entity(sim.champion_id_at(i)))
                .filter(|enemy_actor| {
                    enemy(enemy_actor, team, false) && sim.is_visible(team, enemy_actor.id())
                })
                .map(|enemy_actor| {
                    (
                        enemy_actor.id(),
                        point(&enemy_actor),
                        distance(at, point(&enemy_actor)),
                    )
                })
                .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)))?;
            let key = entity_key_ro(&sim, e.id());
            let retreat =
                e.hp().0.saturating_mul(100) <= e.hp().1.saturating_mul(32) && reach < 58_000.;
            let blink = ready(&e, SkillSlotV1::Skill2) && !granger::blocked(&sim, e.id(), true);
            let escape = || {
                escape::ai_destination(&sim, key, team, at, toward, retreat)
                    .map(|dest| InputV1::action(InputKindV1::Skill2, pos(dest)))
            };
            if blink && retreat {
                if let Some(action) = escape() {
                    return Some(action);
                }
            }
            let (pending, marked) = states()
                .get(&key)
                .map_or((false, None), |s| s.shots.combo());
            if pending {
                return None;
            }
            let (id, toward, reach) = marked
                .and_then(|id| sim.get_entity(id))
                .filter(|target| enemy(target, team, false) && sim.is_visible(team, target.id()))
                .map_or((id, toward, reach), |target| {
                    (target.id(), point(&target), distance(at, point(&target)))
                });
            let aim = direction(at, toward)?;
            let lanes = |angle| {
                [-12., 0., 12.]
                    .into_iter()
                    .filter(|offset| {
                        contact(&sim, team, at, rotate(aim, angle + offset), RANGE)
                            .is_some_and(|(first, _)| first == id)
                    })
                    .count()
            };
            let cast_angle =
                [0., -6., 6., -12., 12., -18., 18.]
                    .into_iter()
                    .fold((0, 0.), |best, angle| {
                        let count = lanes(angle);
                        if count > best.0 {
                            (count, angle)
                        } else {
                            best
                        }
                    });
            let cards_ready = ready(&e, SkillSlotV1::Skill) && cast_angle.0 > 0;
            if marked.is_none()
                && ready(&e, SkillSlotV1::Ult)
                && reach <= shots::RANGE
                && cards_ready
            {
                return Some(InputV1::action(InputKindV1::Ult, InputTargetV1::target(id)));
            }
            if cards_ready && reach <= RANGE + 8_000. {
                let spread = rotate(aim, cast_angle.1);
                let input =
                    InputTargetV1::dir((spread.0 * 100_000.) as i64, (spread.1 * 100_000.) as i64);
                return Some(InputV1::action(InputKindV1::Skill, input));
            }
            if blink && (retreat || reach < 95_000.) {
                return escape();
            }
            None
        })();
        proposal
            .filter(|input| ctx.is_valid_input(input))
            .or_else(|| {
                let base = base?;
                if !matches!(
                    InputKindV1::from_code(base.kind),
                    Some(InputKindV1::Skill | InputKindV1::Skill2 | InputKindV1::Ult)
                ) {
                    return Some(base);
                }
                // Returning None leaves the stock skill input in place.
                // Keep the actor stationary while waiting on a suitable cast.
                let sim = ctx.sim()?;
                let (x, y) = sim.get_player(player)?.champion()?.pos();
                Some(InputV1::move_to(x, y))
            })
    }
}
