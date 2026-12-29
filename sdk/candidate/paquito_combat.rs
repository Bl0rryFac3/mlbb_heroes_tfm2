use super::{trace, Skill};
use crate::granger;
use mod_api_stable::*;

type Point = (u64, u64);
type Direction = (f64, f64);
const MAP_EDGE: u64 = 960_000;
const PUNCH_REACH: f64 = 36_000.;
const JAB_TRAVEL: f64 = 45_000.;
const JAB_STEP: f64 = 5_000.;
const JAB_TIP: f64 = 13_000.;
const ELBOW_TRAVEL: f64 = 18_000.;
const ELBOW_REACH: f64 = 27_000.;
const FINISH_REACH: f64 = 35_000.;
const RECOIL: f64 = 14_000.;
const WIDTH: f64 = 12_000.;
const SHOVE: f64 = 15_000.;

pub(super) struct Cast {
    pub(super) skill: Skill,
    pub(super) enhanced: bool,
    start: usize,
    direction: Direction,
    hit: Vec<usize>,
    jab_stopped: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Foe {
    pub(super) id: usize,
    pub(super) at: Point,
    pub(super) kind: EntityKindV1,
    radius: f64,
}

impl Foe {
    fn jab_blocker(self) -> bool {
        matches!(
            self.kind,
            EntityKindV1::Champion | EntityKindV1::Jungle | EntityKindV1::Epic
        )
    }
}

pub(super) fn direction(from: Point, to: Point) -> Option<Direction> {
    normalized(to.0 as f64 - from.0 as f64, to.1 as f64 - from.1 as f64)
}

fn normalized(x: f64, y: f64) -> Option<Direction> {
    let length = x.hypot(y);
    (length > 0.0).then(|| (x / length, y / length))
}

fn aim_direction(sim: &StableSim<'_>, from: Point, aim: InputTargetV1) -> Option<Direction> {
    match InputTargetKindV1::from_code(aim.kind)? {
        InputTargetKindV1::Pos => direction(from, (aim.x, aim.y)),
        InputTargetKindV1::Target => direction(from, sim.get_entity(aim.target_id)?.pos()),
        InputTargetKindV1::Dir => normalized(aim.dir_x as f64, aim.dir_y as f64),
        InputTargetKindV1::None => None,
    }
}

fn ray(from: Point, dir: Direction, reach: f64) -> Point {
    (
        (from.0 as f64 + dir.0 * reach)
            .clamp(0.0, MAP_EDGE as f64)
            .round() as u64,
        (from.1 as f64 + dir.1 * reach)
            .clamp(0.0, MAP_EDGE as f64)
            .round() as u64,
    )
}

pub(super) fn distance(from: Point, to: Point) -> f64 {
    (from.0.abs_diff(to.0) as f64).hypot(from.1.abs_diff(to.1) as f64)
}

fn legal(grid: &crate::Grid, from: Point, dir: Direction, reach: f64) -> Point {
    let n = (reach / 1_000.).ceil() as usize;
    let mut last = from;
    for i in 1..=n {
        let next = ray(from, dir, reach * i as f64 / n as f64);
        if !crate::path_is_clear(
            grid,
            (last.0 as f64, last.1 as f64),
            (next.0 as f64, next.1 as f64),
        ) {
            break;
        }
        last = next;
    }
    last
}

pub(super) fn foes(sim: &StableSim<'_>, team: usize) -> Vec<Foe> {
    (0..sim.entity_count())
        .filter_map(|i| {
            let e = sim.entity_at(i)?;
            let kind = e.kind()?;
            let organic = matches!(
                kind,
                EntityKindV1::Champion
                    | EntityKindV1::Minion
                    | EntityKindV1::Jungle
                    | EntityKindV1::Epic
                    | EntityKindV1::Summon
            );
            (organic
                && e.team() != team
                && e.is_alive()
                && e.is_targetable()
                && sim.is_visible(team, e.id()))
            .then(|| Foe {
                id: e.id(),
                at: e.pos(),
                kind,
                radius: (e.radius() as f64).clamp(1_000., 12_000.),
            })
        })
        .collect()
}

fn along(from: Point, dir: Direction, foe: Foe) -> (f64, f64) {
    let x = foe.at.0 as f64 - from.0 as f64;
    let y = foe.at.1 as f64 - from.1 as f64;
    (x * dir.0 + y * dir.1, (x * dir.1 - y * dir.0).abs())
}

fn hit_line(grid: &crate::Grid, from: Point, dir: Direction, foe: Foe, reach: f64) -> bool {
    let (depth, side) = along(from, dir, foe);
    depth >= -foe.radius
        && depth <= reach + foe.radius
        && side <= WIDTH + foe.radius
        && clear(grid, from, foe.at)
}

fn clear(grid: &crate::Grid, from: Point, to: Point) -> bool {
    crate::path_is_clear(
        grid,
        (from.0 as f64, from.1 as f64),
        (to.0 as f64, to.1 as f64),
    )
}

fn first_jab_stop(from: Point, dir: Direction, max: f64, enemies: &[Foe]) -> Option<f64> {
    enemies
        .iter()
        .filter(|e| e.jab_blocker())
        .filter_map(|&e| {
            let (depth, side) = along(from, dir, e);
            if depth < -e.radius || side > 8_000. + e.radius {
                return None;
            }
            let stop = (depth - e.radius - 5_000.).max(0.);
            (stop <= max).then_some((stop, e.id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
        .map(|v| v.0)
}

pub(super) fn safe_landing(sim: &StableSim<'_>, team: usize, from: Point, to: Point) -> bool {
    (0..sim.tower_count()).all(|i| {
        sim.get_entity(sim.tower_id_at(i)).is_none_or(|tower| {
            !tower.is_alive()
                || tower.team() == team
                || distance(to, tower.pos()) > 92_000.
                || distance(to, tower.pos()) >= distance(from, tower.pos()) + 500.
        })
    })
}

pub(super) fn dash_destination(
    sim: &StableSim<'_>,
    team: usize,
    from: Point,
    dir: Direction,
) -> Point {
    let grid = granger::ground(sim);
    let max = distance(from, legal(&grid, from, dir, JAB_TRAVEL));
    let enemies = foes(sim, team);
    let travel = first_jab_stop(from, dir, max, &enemies).unwrap_or(max);
    ray(from, dir, travel)
}

pub(super) fn reaches(skill: Skill, gap: f64) -> bool {
    gap <= match skill {
        Skill::Punch => PUNCH_REACH,
        Skill::Jab => JAB_TRAVEL + JAB_TIP - 3_000.,
        Skill::Knockout => ELBOW_TRAVEL + ELBOW_REACH - 2_000.,
    }
}

fn visual(sim: &mut StableSim<'_>, owner: usize, tag: &str, at: InputTargetV1) {
    sim.play_view_effect(tag, owner, &at, 0, 0, 0);
}

fn directed_visual(
    sim: &mut StableSim<'_>,
    owner: usize,
    tag: &str,
    dir: Direction,
    target: InputTargetV1,
) {
    let side = if dir.0 < 0. { "left" } else { "right" };
    visual(sim, owner, &format!("mlbb_paquito_{tag}_{side}"), target);
}

pub(super) fn cue(sim: &mut StableSim<'_>, owner: usize, event: &str) {
    let (asset, voice, cue_id) = crate::paquito::sound_for(event);
    if voice {
        crate::audio::play_voice(sim, owner, asset);
    } else if crate::audio::voice_sim_is_audible(sim) {
        crate::audio::play_throttled_sfx(sim, owner, asset, cue_id, &InputTargetV1::target(owner));
    }
}

fn ad(attack: usize, base: usize, percent: usize) -> usize {
    base + attack.saturating_mul(percent) / 100
}

fn damage(sim: &mut StableSim<'_>, owner: usize, foe: Foe, amount: usize, enhanced: bool) {
    let extra = if enhanced && foe.kind == EntityKindV1::Minion {
        amount / 10
    } else {
        0
    };
    sim.checked_deal_damage_typed(
        owner,
        foe.id,
        amount + extra,
        DamageTypeV1::Ad,
        AttackTypeV1::Skill,
    );
}

pub(super) fn begin(
    sim: &mut StableSim<'_>,
    owner: usize,
    skill: Skill,
    enhanced: bool,
    aim: InputTargetV1,
) -> Option<Cast> {
    let from = sim.get_entity(owner)?.pos();
    let direction = aim_direction(sim, from, aim)?;
    Some(Cast {
        skill,
        enhanced,
        start: sim.tick(),
        direction,
        hit: Vec::new(),
        jab_stopped: false,
    })
}

pub(super) fn present(sim: &mut StableSim<'_>, owner: usize, cast: &Cast) {
    if cast.enhanced {
        let mut pose = CcV1::of_kind(CcKindV1::Animation, cast.skill.recovery() as u64);
        pose.set_name(match cast.skill {
            Skill::Punch => "skill_enhanced",
            Skill::Jab => "skill2",
            Skill::Knockout => "ult_enhanced",
        });
        sim.apply_cc(owner, &pose);
    }
    cue(
        sim,
        owner,
        match cast.skill {
            Skill::Punch => "mlbb_paquito_voice_skill",
            Skill::Jab => "mlbb_paquito_voice_skill2",
            Skill::Knockout => "mlbb_paquito_voice_ult",
        },
    );
}

pub(super) fn tick(sim: &mut StableSim<'_>, owner: usize, cast: &mut Cast) -> bool {
    let age = sim.tick().saturating_sub(cast.start);
    if age >= cast.skill.recovery() || crate::hanzo::blocked(sim, owner, cast.skill.moving()) {
        return false;
    }
    let Some((from, team, attack)) = sim.get_entity(owner).and_then(|e| {
        (e.is_alive() && e.is_targetable()).then(|| (e.pos(), e.team(), e.stat().attack))
    }) else {
        return false;
    };

    match cast.skill {
        Skill::Punch if age == 7 => {
            let grid = granger::ground(sim);
            let targets: Vec<_> = foes(sim, team)
                .into_iter()
                .filter(|&e| hit_line(&grid, from, cast.direction, e, PUNCH_REACH))
                .collect();
            if !targets.is_empty() {
                let shield = ad(attack, 75, 45);
                let amount = if cast.enhanced {
                    shield * 140 / 100
                } else {
                    shield
                };
                sim.entity_add_shield(owner, amount, 150);
                visual(
                    sim,
                    owner,
                    "mlbb_paquito_shield",
                    InputTargetV1::target(owner),
                );
                cue(sim, owner, "mlbb_paquito_effect_shield");
                let (base, ratio) = if cast.enhanced { (105, 80) } else { (70, 50) };
                trace(
                    sim,
                    owner,
                    format_args!("punch contacts={} shield={amount}", targets.len()),
                );
                for foe in targets {
                    damage(sim, owner, foe, ad(attack, base, ratio), cast.enhanced);
                    directed_visual(
                        sim,
                        owner,
                        "punch",
                        cast.direction,
                        InputTargetV1::target(foe.id),
                    );
                }
            }
            return false;
        }
        Skill::Jab if (3..=11).contains(&age) && !cast.jab_stopped => {
            let grid = granger::ground(sim);
            let foes = foes(sim, team);
            let max = distance(from, legal(&grid, from, cast.direction, JAB_STEP));
            let blockers: Vec<_> = foes
                .iter()
                .copied()
                .filter(|e| clear(&grid, from, e.at))
                .collect();
            let stop = first_jab_stop(from, cast.direction, max, &blockers);
            let length = stop.unwrap_or(max);
            let destination = ray(from, cast.direction, length);
            cast.jab_stopped = stop.is_some() || max < JAB_STEP - 30. || age == 11;
            if age == 3 {
                directed_visual(
                    sim,
                    owner,
                    if cast.enhanced { "jab_enhanced" } else { "jab" },
                    cast.direction,
                    InputTargetV1::target(owner),
                );
            }
            if destination != from {
                sim.entity_set_pos(owner, destination.0, destination.1);
            }
            let attack_reach = if cast.jab_stopped {
                length + JAB_TIP
            } else {
                length
            };
            let (base, ratio) = if cast.enhanced { (110, 110) } else { (75, 85) };
            for foe in foes {
                if !cast.hit.contains(&foe.id)
                    && hit_line(&grid, from, cast.direction, foe, attack_reach)
                {
                    cast.hit.push(foe.id);
                    damage(sim, owner, foe, ad(attack, base, ratio), cast.enhanced);
                    directed_visual(
                        sim,
                        owner,
                        "punch",
                        cast.direction,
                        InputTargetV1::target(foe.id),
                    );
                }
            }
            if cast.jab_stopped {
                trace(
                    sim,
                    owner,
                    format_args!(
                        "jab stopped={destination:?} blocker={} hits={:?}",
                        stop.is_some(),
                        cast.hit
                    ),
                );
                return false;
            }
        }
        Skill::Knockout if (2..=5).contains(&age) => {
            let grid = granger::ground(sim);
            let to = legal(&grid, from, cast.direction, ELBOW_TRAVEL / 4.);
            if to != from {
                sim.entity_set_pos(owner, to.0, to.1);
            }
            if age == 5 {
                for foe in foes(sim, team)
                    .into_iter()
                    .filter(|&e| hit_line(&grid, to, cast.direction, e, ELBOW_REACH))
                {
                    damage(sim, owner, foe, ad(attack, 45, 35), cast.enhanced);
                    trace(
                        sim,
                        owner,
                        format_args!("elbow target={} at={:?}", foe.id, foe.at),
                    );
                    directed_visual(
                        sim,
                        owner,
                        "elbow",
                        cast.direction,
                        InputTargetV1::target(foe.id),
                    );
                    shove(sim,owner, &grid, foe, cast.direction);
                }
            }
        }
        Skill::Knockout if age == 13 => {
            let grid = granger::ground(sim);
            cue(
                sim,
                owner,
                if cast.enhanced {
                    "mlbb_paquito_effect_uppercut"
                } else {
                    "mlbb_paquito_effect_haymaker"
                },
            );
            let (base, ratio, tag) = if cast.enhanced {
                (95, 80, "uppercut")
            } else {
                (75, 65, "haymaker")
            };
            for foe in foes(sim, team)
                .into_iter()
                .filter(|&e| hit_line(&grid, from, cast.direction, e, FINISH_REACH))
            {
                damage(sim, owner, foe, ad(attack, base, ratio), cast.enhanced);
                directed_visual(
                    sim,
                    owner,
                    tag,
                    cast.direction,
                    InputTargetV1::target(foe.id),
                );
                trace(
                    sim,
                    owner,
                    format_args!("{tag} target={} at={:?}", foe.id, foe.at),
                );
                if matches!(
                    foe.kind,
                    EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Summon
                ) && !immune(sim, foe.id)
                {
                    if cast.enhanced {
                        sim.checked_apply_cc(owner, foe.id, &CcV1::of_kind(CcKindV1::Airborne, 24));
                    } else {
                        let mut slow = BuffV1::timed("mlbb_paquito_haymaker_slow", 45);
                        slow.move_speed_mult = -40;
                        sim.entity_remove_buff(foe.id, slow.name());
                        sim.add_buff(foe.id, &slow);
                    }
                }
            }
        }
        Skill::Knockout if (15..=21).contains(&age) => {
            let reverse = (-cast.direction.0, -cast.direction.1);
            let to = legal(&granger::ground(sim), from, reverse, RECOIL / 7.);
            if to != from {
                sim.entity_set_pos(owner, to.0, to.1);
            }
            if age == 21 {
                trace(sim, owner, format_args!("recoil landed={to:?}"));
                return false;
            }
        }
        _ => {}
    }
    true
}

fn immune(sim: &StableSim<'_>, target: usize) -> bool {
    sim.get_entity(target).is_none_or(|e| {
        !e.is_alive()
            || (0..e.buff_count())
                .filter_map(|i| e.buff_at(i))
                .any(|b| b.cc_immune)
    })
}

fn shove(sim: &mut StableSim<'_>, owner:usize,grid: &crate::Grid, foe: Foe, dir: Direction) {
    if !matches!(
        foe.kind,
        EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Summon
    ) || immune(sim, foe.id)
    {
        return;
    }
    let allowed = distance(foe.at, legal(grid, foe.at, dir, SHOVE));
    if allowed < 1_000. {
        return;
    }
    let mut cc = CcV1::of_kind(CcKindV1::ForceMove, 5);
    cc.dx = (dir.0 * 1_000_000.) as i64;
    cc.dy = (dir.1 * 1_000_000.) as i64;
    cc.speed = (allowed / 5.) as u64;
    sim.checked_apply_cc(owner, foe.id, &cc);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enemy(id: usize, at: Point, kind: EntityKindV1) -> Foe {
        Foe {
            id,
            at,
            kind,
            radius: 5_000.,
        }
    }

    #[test]
    fn jab_ignores_lane_minion_as_blocker_and_stops_on_first_hero_or_camp() {
        let point = (400_000, 500_000);
        let targets = [
            enemy(8, (414_000, 500_000), EntityKindV1::Minion),
            enemy(4, (425_000, 500_000), EntityKindV1::Jungle),
            enemy(5, (430_000, 500_000), EntityKindV1::Champion),
        ];
        assert_eq!(
            first_jab_stop(point, (1., 0.), JAB_TRAVEL, &targets),
            Some(15_000.)
        );
        assert_eq!(first_jab_stop(point, (-1., 0.), JAB_TRAVEL, &targets), None);
        assert_eq!(first_jab_stop(point, (1., 0.), 10_000., &targets), None);
    }

    #[test]
    fn cast_budget_matches_reference_values() {
        assert_eq!(
            ad(100, 75, 85)
                + ad(100, 70, 50)
                + ad(100, 45, 35)
                + ad(100, 75, 65)
                + ad(100, 110, 110),
            720
        );
        assert_eq!(ad(100, 75, 45) * 140 / 100, 168);
    }
}

use crate::domain::DomainOps as _;
