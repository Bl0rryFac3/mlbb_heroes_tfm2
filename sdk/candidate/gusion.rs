//! Gusion. Only host-selected, committed skills drive movement. No AI registration.
use crate::{
    domain::{self, DomainOps as _},
    duel_contacts::Scoped as _,
    granger, EntityKey,
};
use mod_api_stable::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};
const RUNE: &str = "mlbb_heroes_gusion_rune";
const S1_MARK: &str = "mlbb_heroes_gusion_s1_mark";
const S1_RECAST: &str = "mlbb_heroes_gusion_s1_recast";
const S2_RECAST: &str = "mlbb_heroes_gusion_s2_recast";
const S2_RESET_KEEP: &str = "mlbb_heroes_gusion_s2_reset_keep";
const ULT_RECAST: &str = "mlbb_heroes_gusion_ult_recast";
const MAX_RUNES: usize = 4;
const RUNE_DURATION: usize = 1200;
const S1_MARK_DURATION: usize = 300;
const S1_RECAST_DURATION: usize = 300;
const S2_RECAST_DURATION: usize = 240;
const ULT_RECAST_DURATION: usize = 150;
const S2_RANGE: f64 = 78_000.0;
const S2_SPREAD_DEGREES: [f64; 5] = [-22.0, -11.0, 0.0, 11.0, 22.0];
const PASSIVE_FX: &str = "mlbb_gusion_empowered_hit";
const TOWER_DASH_BUFFER: f64 = 18000.;
fn named_buff_count(sim: &StableSim<'_>, entity_id: usize, name: &str) -> usize {
    let Some(entity) = sim.get_entity(entity_id) else {
        return 0;
    };
    (0..entity.buff_count())
        .filter_map(|index| entity.buff_at(index))
        .filter(|buff| buff.name() == name)
        .count()
}

fn has_buff(sim: &StableSim<'_>, entity_id: usize, name: &str) -> bool {
    named_buff_count(sim, entity_id, name) > 0
}

fn gusion_base_stat(level: usize, stack: usize) -> StatV1 {
    let growth = level.saturating_sub(1).min(14);
    StatV1 {
        attack: 58 + 4 * growth,
        magic_power: 78 + 8 * growth,
        hp: 740 + 96 * growth,
        defence: 20 + 3 * growth,
        magic_resistance: 20 + 2 * growth,
        move_speed: 1180 + 5 * growth,
        hp_regen: 6,
        stack: stack.min(MAX_RUNES),
        crit_chance: 0,
    }
}

const PIPS: [&str; 4] = ["gus_pips1", "gus_pips2", "gus_pips3", "gus_pips4"];
fn set_rune_counter(sim: &mut StableSim<'_>, entity_id: usize, count: usize) {
    let level = sim
        .get_entity(entity_id)
        .map_or(1, |entity| entity.level().max(1));
    let _ = sim.entity_set_base_stat(entity_id, &gusion_base_stat(level, count));
    // One overhead image per actor, independent of the number of stack buffs.
    for m in PIPS {
        sim.entity_remove_buff(entity_id, m);
    }
    if count > 0 {
        sim.add_buff(
            entity_id,
            &BuffV1::timed(PIPS[count.min(4) - 1], RUNE_DURATION),
        );
    }
}

fn add_rune(sim: &mut StableSim<'_>, entity_id: usize) {
    let buff = BuffV1::timed(RUNE, RUNE_DURATION);
    let count = sim.entity_stack_buff(entity_id, &buff, MAX_RUNES, true);
    set_rune_counter(sim, entity_id, count);
}

pub(crate) struct GusionBasicAttack;

impl StableEffectType for GusionBasicAttack {
    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, caster_id: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        let target_id = input.target_id;
        let Some(caster) = sim.get_entity(caster_id) else {
            return;
        };
        let attack = caster.stat().attack;
        let magic_power = caster.stat().magic_power;
        let stacks = named_buff_count(sim, caster_id, RUNE).min(MAX_RUNES);
        let Some(target) = sim.get_entity(target_id) else {
            return;
        };
        if !target.is_alive() || !target.is_targetable() || target.team() == caster.team() {
            return;
        }
        let empowered = stacks != 0
            && !matches!(
                target.kind(),
                Some(EntityKindV1::Tower | EntityKindV1::Nexus)
            );
        let target_max_hp = target.hp().1;
        let bonus_magic = if empowered {
            rune_bonus(stacks, target_max_hp, magic_power).0
        } else {
            0
        };
        sim.checked_deal_damage(
            caster_id,
            target_id,
            attack,
            bonus_magic,
            AttackTypeV1::BaseAttack,
        );
        if empowered {
            let heal = rune_bonus(stacks, target_max_hp, magic_power).1;
            sim.checked_heal(caster_id, caster_id, heal);
            let _ = sim.entity_remove_buff(caster_id, RUNE);
            set_rune_counter(sim, caster_id, 0);
            let _ = sim.play_view_effect(PASSIVE_FX, caster_id, &input, 0, 0, 0);
        }
    }

    fn expected_damage(&self, stat: &StatV1) -> (usize, usize) {
        (stat.attack, 0)
    }
}

fn rune_bonus(count: usize, max_hp: usize, ap: usize) -> (usize, usize) {
    let n = count.min(MAX_RUNES);
    (
        max_hp.saturating_mul(3 * n) / 100,
        n.saturating_mul(50 + ap / 4),
    )
}
#[test]
fn rune_formula_one_through_four() {
    for n in 0..=4 {
        assert_eq!(rune_bonus(n, 1000, 78), (n * 30, n * 69));
    }
    assert_eq!(rune_bonus(5, 825, 80), (99, 280));
}
#[test]
fn no_gusion_controller() {
    let code = include_str!("gusion.rs");
    for forbidden in [
        concat!("add_player", "_input_ai"),
        concat!("Input", "V1::"),
        concat!("GusionCombo", "Ai"),
    ] {
        assert!(!code.contains(forbidden));
    }
}
fn point_for_input(
    sim: &StableSim<'_>,
    caster_id: usize,
    input: InputTargetV1,
) -> Option<(f64, f64)> {
    match input.kind {
        kind if kind == InputTargetKindV1::Target.code() => {
            sim.get_entity(input.target_id).map(|entity| {
                let (x, y) = entity.pos();
                (x as f64, y as f64)
            })
        }
        kind if kind == InputTargetKindV1::Pos.code() => Some((input.x as f64, input.y as f64)),
        kind if kind == InputTargetKindV1::Dir.code() => {
            let (x, y) = sim.get_entity(caster_id)?.pos();
            let (dx, dy) = unit(input.dir_x as f64, input.dir_y as f64);
            Some((x as f64 + dx * S2_RANGE, y as f64 + dy * S2_RANGE))
        }
        _ => None,
    }
}

fn unit(dx: f64, dy: f64) -> (f64, f64) {
    let length = dx.hypot(dy);
    if !length.is_finite() || length < 1.0 {
        (1.0, 0.0)
    } else {
        (dx / length, dy / length)
    }
}

fn gusion_s1_dash_destination(start: (f64, f64), target: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = unit(target.0 - start.0, target.1 - start.1);
    (
        target.0 + dx * TOWER_DASH_BUFFER,
        target.1 + dy * TOWER_DASH_BUFFER,
    )
}

/// Return target-danger and full-route danger separately at commitment.
fn gusion_s1_dash_safety(
    all: &[crate::UnitSnap],
    caster: &crate::UnitSnap,
    target: &crate::UnitSnap,
) -> (bool, bool, (f64, f64)) {
    let destination = gusion_s1_dash_destination(caster.pos, target.pos);
    let target_unsafe =
        crate::is_unsafe_under_enemy_tower_with_margin(all, caster, target, TOWER_DASH_BUFFER);
    let route_unsafe = crate::is_unsafe_tower_route(all, caster, destination, TOWER_DASH_BUFFER);
    (target_unsafe, route_unsafe, destination)
}

fn pos_u64(value: f64) -> u64 {
    value.round().clamp(0.0, u64::MAX as f64) as u64
}

#[cfg(test)]
mod tower_safety_tests {
    use super::TOWER_DASH_BUFFER;
    use crate::{is_unsafe_tower_route, is_unsafe_under_enemy_tower_with_margin, UnitSnap};

    fn unit(
        id: usize,
        pos: (f64, f64),
        team: usize,
        tower: bool,
        hp: usize,
        max_hp: usize,
    ) -> UnitSnap {
        UnitSnap {
            id,
            pos,
            team,
            alive: true,
            targetable: true,
            champion: !tower,
            tower,
            monster: false,
            radius: 10_000.0,
            hp,
            max_hp,
            stack: 0,
        }
    }

    #[test]
    fn s1_recast_preflight_rejects_a_route_through_tower_danger_before_cast() {
        use super::gusion_s1_dash_safety;

        let caster = unit(1, (-100_000.0, 0.0), 0, false, 1_000, 1_000);
        let tower = unit(2, (0.0, 0.0), 1, true, 1, 1);
        let target = unit(3, (100_000.0, 0.0), 1, false, 1_000, 1_000);
        let all = vec![caster.clone(), tower, target.clone()];
        let (target_unsafe, route_unsafe, destination) =
            gusion_s1_dash_safety(&all, &caster, &target);

        assert!(!target_unsafe, "target itself is outside tower danger");
        assert!(route_unsafe, "full dash crosses the tower's danger zone");
        assert_eq!(destination, (118_000.0, 0.0));
    }

    #[test]
    fn s1_recast_preflight_allows_a_clear_route_and_projects_behind_target() {
        use super::gusion_s1_dash_safety;

        let caster = unit(1, (150_000.0, 100_000.0), 0, false, 1_000, 1_000);
        let tower = unit(2, (0.0, 0.0), 1, true, 1, 1);
        let target = unit(3, (150_000.0, 200_000.0), 1, false, 1_000, 1_000);
        let all = vec![caster.clone(), tower, target.clone()];
        let (target_unsafe, route_unsafe, destination) =
            gusion_s1_dash_safety(&all, &caster, &target);

        assert!(!target_unsafe);
        assert!(!route_unsafe);
        assert_eq!(destination, (150_000.0, 218_000.0));
    }

    #[test]
    fn gusion_rejects_unsupported_targets_in_tower_range_and_dash_buffer() {
        let caster = unit(1, (150_000.0, 0.0), 0, false, 1_000, 1_000);
        let tower = unit(2, (0.0, 0.0), 1, true, 1, 1);
        let target = unit(3, (60_000.0, 0.0), 1, false, 1_000, 1_000);
        let all = vec![caster.clone(), tower, target.clone()];

        assert!(!is_unsafe_under_enemy_tower_with_margin(
            &all, &caster, &target, 0.0
        ));
        assert!(is_unsafe_under_enemy_tower_with_margin(
            &all,
            &caster,
            &target,
            TOWER_DASH_BUFFER
        ));
    }

    #[test]
    fn allied_minions_do_not_count_as_tower_tankers() {
        let caster = unit(1, (150_000.0, 0.0), 0, false, 1_000, 1_000);
        let tower = unit(2, (0.0, 0.0), 1, true, 1, 1);
        let target = unit(3, (30_000.0, 0.0), 1, false, 1_000, 1_000);
        let mut minion_a = unit(4, (10_000.0, 0.0), 0, false, 1_000, 1_000);
        let mut minion_b = unit(5, (20_000.0, 0.0), 0, false, 1_000, 1_000);
        minion_a.champion = false;
        minion_b.champion = false;
        let all = vec![caster.clone(), tower, target.clone(), minion_a, minion_b];
        assert!(is_unsafe_under_enemy_tower_with_margin(
            &all,
            &caster,
            &target,
            TOWER_DASH_BUFFER
        ));
    }

    #[test]
    fn tower_dive_is_allowed_with_allied_tankers_or_a_safe_execute() {
        let caster = unit(1, (150_000.0, 0.0), 0, false, 1_000, 1_000);
        let tower = unit(2, (0.0, 0.0), 1, true, 1, 1);
        let target = unit(3, (30_000.0, 0.0), 1, false, 1_000, 1_000);
        let ally_a = unit(4, (10_000.0, 0.0), 0, false, 1_000, 1_000);
        let ally_b = unit(5, (20_000.0, 0.0), 0, false, 1_000, 1_000);
        let supported = vec![
            caster.clone(),
            tower.clone(),
            target.clone(),
            ally_a,
            ally_b,
        ];

        assert!(!is_unsafe_under_enemy_tower_with_margin(
            &supported,
            &caster,
            &target,
            TOWER_DASH_BUFFER
        ));
        assert!(!is_unsafe_tower_route(
            &supported,
            &caster,
            target.pos,
            TOWER_DASH_BUFFER
        ));

        let execute = unit(6, target.pos, 1, false, 250, 1_000);
        let unsupported = vec![caster.clone(), tower, execute.clone()];
        assert!(!is_unsafe_under_enemy_tower_with_margin(
            &unsupported,
            &caster,
            &execute,
            TOWER_DASH_BUFFER
        ));
    }
}
// State is keyed like the roster's other native effects. Never hold the lock
// over a host call (damage can re-enter the mod).
type P = (f64, f64);
#[derive(Default)]
struct Kit {
    spike: Option<Blade>,
    mark: Option<Mark>,
    dash: Option<Dash>,
    fans: Vec<Fan>,
    armed: bool,
}
#[derive(Clone, Copy)]
struct Mark {
    target: usize,
    until: usize,
}
#[derive(Clone, Copy)]
struct Dash {
    to: P,
    target: Option<usize>,
    started: usize,
    ticks: usize,
    from: P,
    ap: usize,
}
#[derive(Clone, Copy)]
struct Blade {
    at: P,
    end: P,
    dir: P,
    parked: bool,
    done: bool,
}
struct Fan {
    blades: [Blade; 5],
    sent: usize,
    back: Option<usize>,
    until: usize,
    returned: [Vec<usize>; 5],
}
static KITS: LazyLock<Mutex<HashMap<EntityKey, Kit>>> = LazyLock::new(Default::default);
fn pop(k: EntityKey) -> Kit {
    KITS.lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&k)
        .unwrap_or_default()
}
fn put(k: EntityKey, v: Kit) {
    if v.spike.is_some() || v.dash.is_some() || v.mark.is_some() || !v.fans.is_empty() {
        KITS.lock().unwrap_or_else(|p| p.into_inner()).insert(k, v);
    }
}
fn pos(p: P) -> InputTargetV1 {
    InputTargetV1::pos(pos_u64(p.0), pos_u64(p.1))
}
fn at(s: &StableSim, id: usize) -> Option<P> {
    s.get_entity(id).filter(|e| e.is_alive()).map(|e| {
        let p = e.pos();
        (p.0 as f64, p.1 as f64)
    })
}
fn distance(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn along(a: P, d: P, n: f64) -> P {
    (a.0 + d.0 * n, a.1 + d.1 * n)
}
fn before(a: P, b: P, t: f64) -> P {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}
fn organic(k: Option<EntityKindV1>) -> bool {
    !matches!(k, None | Some(EntityKindV1::Tower | EntityKindV1::Nexus))
}
fn valid(s: &StableSim, id: usize, v: usize) -> bool {
    s.get_entity(id).zip(s.get_entity(v)).is_some_and(|(a, b)| {
        a.is_alive()
            && b.is_alive()
            && a.team() != b.team()
            && b.is_targetable()
            && organic(b.kind())
    }) && domain::allow(s, id, v, "Gusion contact")
}
fn fx(s: &mut StableSim, id: usize, tag: &str, p: P) {
    if visual(s) {
        s.play_view_effect(tag, id, &pos(p), 0, 0, 0);
    }
}
fn visual(s: &StableSim) -> bool {
    !matches!(
        s.sim_origin()
            .and_then(|o| SimOriginKindV1::from_code(o.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    )
}
fn signal(s: &mut StableSim, id: usize, name: &str, t: usize) {
    s.entity_remove_buff(id, name);
    s.add_buff(id, &BuffV1::timed(name, t));
}
// ABI 13 only exposes cooldown subtraction. The temporary zero for a recast
// must never grant a new first cast if the player lets that window lapse.
const S1_CD: &str = "gus_spike_deadline";
const S2_CD: &str = "gus_fan_deadline";
const R_CD: &str = "gus_incandescence_deadline";
fn open_window(s: &mut StableSim, id: usize, slot: SkillSlotV1, name: &str, base: usize) -> bool {
    let left = s
        .get_entity(id)
        .and_then(|e| e.cooldown(slot))
        .map(|cd| {
            if cd.remaining > 0 {
                cd.remaining
            } else {
                cd.cooltime
            }
        })
        .filter(|&t| t > 0)
        .unwrap_or(base);
    if !s.entity_reduce_cooldown(id, slot, 9999) {
        return false;
    }
    signal(s, id, name, left);
    true
}
fn expired_request(s: &mut StableSim, id: usize, slot: SkillSlotV1, name: &str) -> bool {
    let Some(e) = s.get_entity(id) else {
        return true;
    };
    let Some(left) = (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .find(|b| b.name() == name && b.duration_tick > 0)
        .map(|b| b.duration_tick)
    else {
        return false;
    };
    if let Some(cd) = e.cooldown(slot) {
        let excess = cd.remaining.saturating_sub(left);
        if excess > 0 {
            s.entity_reduce_cooldown(id, slot, excess);
        }
    }
    true
}
fn unmark(s: &mut StableSim, id: usize, k: &mut Kit) {
    s.entity_remove_buff(id, S1_RECAST);
    if let Some(m) = k.mark.take() {
        let key = format!("gus_owner_{id}");
        s.entity_remove_buff(m.target, &key);
        if let Some(e) = s.get_entity(m.target) {
            if !(0..e.buff_count()).any(|i| {
                e.buff_at(i)
                    .is_some_and(|b| b.name().starts_with("gus_owner_"))
            }) {
                s.entity_remove_buff(m.target, S1_MARK);
            }
        }
    }
}
fn owns(s: &StableSim, id: usize, m: Mark) -> bool {
    s.tick() < m.until
        && valid(s, id, m.target)
        && has_buff(s, m.target, &format!("gus_owner_{id}"))
        && has_buff(s, m.target, S1_MARK)
        && has_buff(s, id, S1_RECAST)
}
fn mark_hit(s: &mut StableSim, id: usize, k: &mut Kit, v: usize, ap: usize) {
    if !valid(s, id, v) {
        return;
    }
    s.checked_deal_damage(id, v, 0, 200 + ap / 2, AttackTypeV1::Skill);
    if !valid(s, id, v) {
        return;
    }
    unmark(s, id, k);
    signal(s, v, S1_MARK, S1_MARK_DURATION);
    signal(s, v, &format!("gus_owner_{id}"), S1_MARK_DURATION);
    signal(s, id, S1_RECAST, S1_RECAST_DURATION);
    k.mark = Some(Mark {
        target: v,
        until: s.tick() + S1_MARK_DURATION,
    });
    open_window(s, id, SkillSlotV1::Skill, S1_CD, 450);
}
const DASH_SIGNAL: &str = "gus_dash_confirm";
fn commit(s: &mut StableSim, id: usize, k: &mut Kit, requested: Option<P>, second: bool) -> bool {
    let Some(from) = at(s, id) else { return false };
    // Only the native second Incandescence cast may redirect its first rush.
    if granger::blocked(s, id, true) || k.dash.is_some_and(|d| !second || d.target.is_some()) {
        return false;
    }
    let all = crate::units(s);
    let Some(a) = all.iter().find(|a| a.id == id) else {
        return false;
    };
    let (wanted, target, speed) = if let Some(aim) = requested {
        let len = distance(from, aim).min(if second { 45000. } else { 90000. });
        let to = along(from, unit(aim.0 - from.0, aim.1 - from.1), len);
        if crate::is_unsafe_tower_route(&all, a, to, 0.) {
            return false;
        }
        (to, None, if second { 8200. } else { 7600. })
    } else {
        let Some(m) = k.mark.filter(|m| owns(s, id, *m)) else {
            return false;
        };
        let Some(b) = all.iter().find(|b| b.id == m.target) else {
            return false;
        };
        if distance(from, b.pos) > 113000. || !crate::is_unit_visible(s, a.team, b) {
            return false;
        }
        let (threat, unsafe_route, to) = gusion_s1_dash_safety(&all, a, b);
        if threat || unsafe_route {
            return false;
        }
        (to, Some(b.id), 15500.)
    };
    let len = distance(from, wanted);
    let grid = granger::ground(s);
    let d = unit(wanted.0 - from.0, wanted.1 - from.1);
    let q = granger::legal_step(&grid, (pos_u64(from.0), pos_u64(from.1)), d, len);
    let to = (q.0 as f64, q.1 as f64);
    if distance(from, to) < 500. || target.is_some() && distance(to, wanted) > 1000. {
        return false;
    }
    let ticks = (distance(from, to) / speed).ceil().max(2.) as usize;
    k.dash = Some(Dash {
        from,
        to,
        target,
        started: s.tick(),
        ticks,
        ap: s.get_entity(id).unwrap().stat().magic_power,
    });
    if target.is_some() {
        signal(s, id, DASH_SIGNAL, ticks + 1);
        crate::audio::play_throttled_sfx(
            s,
            id,
            "mlbb_gusion_sfx_s1_recast",
            7,
            &InputTargetV1::target(id),
        );
    }
    true
}
fn move_step(s: &mut StableSim, id: usize, k: &mut Kit) {
    let Some(d) = k.dash.take() else { return };
    let age = s.tick().saturating_sub(d.started);
    if age == 0 {
        k.dash = Some(d);
        return;
    }
    let t = (age.min(d.ticks) as f64) / (d.ticks as f64);
    let p = before(d.from, d.to, t);
    if granger::blocked(s, id, true)
        || at(s, id).is_none_or(|a| distance(a, p) > 24000.)
        || d.target.is_some_and(|v| !valid(s, id, v))
        || !s.entity_set_pos(id, pos_u64(p.0), pos_u64(p.1))
    {
        s.entity_remove_buff(id, DASH_SIGNAL);
        return;
    }
    if age == 1 && d.target.is_some() && visual(s) {
        let a = ((d.to.1 - d.from.1).atan2(d.to.0 - d.from.0) * 8. / std::f64::consts::PI).round()
            as i32;
        fx(
            s,
            id,
            &format!("gus_trail_{}", a.rem_euclid(16)),
            before(d.from, d.to, 0.27),
        );
    }
    if age < d.ticks {
        k.dash = Some(d);
        return;
    }
    if let Some(v) = d.target {
        if let Some(t) = at(s, v).filter(|t| distance(*t, p) <= 31500.) {
            s.checked_deal_damage(id, v, 0, 200 + d.ap, AttackTypeV1::Skill);
            fx(s, id, PASSIVE_FX, t);
        }
    } else {
        fx(s, id, "mlbb_gusion_ult_arrival", p)
    }
}
#[test]
fn continuous_steps() {
    for (a, b) in [
        ((150000., 230000.), (45000., 260000.)),
        ((80000., 20000.), (132000., 20000.)),
    ] {
        let mut p = a;
        for t in 1..=8 {
            let q = before(a, b, t as f64 / 8.);
            assert!(distance(q, p) < 15501.);
            p = q
        }
        assert_eq!(p, b)
    }
}
// Swept contacts use the same coordinates that feed the view. Keep the first
// collision as the blade's rest point. A return tracks the current caster.
#[derive(Clone, Copy)]
struct Victim {
    id: usize,
    p: P,
    r: f64,
}
fn targets(s: &StableSim, id: usize, center: P) -> Vec<Victim> {
    let Some(me) = s.get_entity(id) else {
        return vec![];
    };
    (0..s.entity_count())
        .filter_map(|i| {
            let e = s.entity_at(i)?;
            if e.team() == me.team() || !e.is_alive() || !e.is_targetable() || !organic(e.kind()) {
                return None;
            }
            let (x, y) = e.pos();
            let p = (x as f64, y as f64);
            if distance(center, p) > 360000. || !domain::allow(s, id, e.id(), "Gusion blade") {
                return None;
            }
            Some(Victim {
                id: e.id(),
                p,
                r: e.radius() as f64,
            })
        })
        .collect()
}
fn contact(a: P, b: P, v: Victim, width: f64) -> Option<f64> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (x, y) = (a.0 - v.p.0, a.1 - v.p.1);
    let c = x * x + y * y - (width + v.r).powi(2);
    if c <= 0.01 {
        return Some(0.);
    }
    let sq = dx * dx + dy * dy;
    let dot = x * dx + y * dy;
    if sq < 0.01 || dot >= 0. {
        return None;
    }
    let disc = dot * dot - sq * c;
    if disc < 0. {
        return None;
    }
    let f = (-dot - disc.sqrt()) / sq;
    (f <= 1.).then_some(f.max(0.))
}
impl Blade {
    fn new(from: P, dir: P, range: f64) -> Self {
        Self {
            at: from,
            end: along(from, dir, range),
            dir,
            parked: false,
            done: false,
        }
    }
    fn step(&mut self, vs: &[Victim], home: Option<P>, spike: bool) -> Option<usize> {
        if self.done || self.parked && home.is_none() {
            return None;
        }
        let to = home.unwrap_or(self.end);
        let speed = if spike {
            9200.
        } else if home.is_some() {
            5500.
        } else {
            2300.
        };
        let remain = distance(self.at, to);
        if remain >= 1. {
            self.dir = unit(to.0 - self.at.0, to.1 - self.at.1);
        }
        let next = if remain <= speed {
            to
        } else {
            along(self.at, self.dir, speed)
        };
        let width = if spike { 7000. } else { 6500. };
        let hit = vs
            .iter()
            .filter_map(|v| contact(self.at, next, *v, width).map(|f| (f, v.id)))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        self.at = hit.map_or(next, |(f, _)| before(self.at, next, f));
        if hit.is_some() || remain <= speed {
            if home.is_some() || spike {
                self.done = true
            } else {
                self.parked = true
            }
        }
        hit.map(|a| a.1)
    }
}
impl Fan {
    fn throw(from: P, dir: P, sent: usize) -> Self {
        let blades = S2_SPREAD_DEGREES.map(|a| {
            let (s, c) = a.to_radians().sin_cos();
            Blade::new(
                from,
                (dir.0 * c - dir.1 * s, dir.1 * c + dir.0 * s),
                S2_RANGE,
            )
        });
        Self {
            blades,
            sent,
            back: None,
            until: sent + S2_RECAST_DURATION,
            returned: Default::default(),
        }
    }
    fn settled(&self, now: usize) -> bool {
        self.back.is_none() && now >= self.sent + 12 && self.blades.iter().all(|b| b.parked)
    }
}
fn ready(fans: &[Fan], now: usize) -> bool {
    !fans.is_empty() && fans.iter().all(|f| f.settled(now))
}
fn recall(k: &mut Kit, now: usize) -> usize {
    if !k.armed || !ready(&k.fans, now) {
        return 0;
    }
    k.armed = false;
    for f in &mut k.fans {
        f.back = Some(now);
    }
    k.fans.len() * 5
}
fn draw(s: &mut StableSim, id: usize, b: Blade, spike: bool, park: bool) {
    if !visual(s) {
        return;
    }
    let angle =
        ((b.dir.1.atan2(b.dir.0) * 8. / std::f64::consts::PI).round() as i32).rem_euclid(16);
    let kind = if park {
        "rest"
    } else if spike {
        "spike"
    } else {
        "blade"
    };
    fx(s, id, &format!("gus_{kind}_{angle}"), b.at);
}
fn tick_blades(s: &mut StableSim, id: usize, k: &mut Kit, p: P, ap: usize) {
    let now = s.tick();
    k.fans.retain(|f| {
        if let Some(t) = f.back {
            now < t + 75 && f.blades.iter().any(|b| !b.done)
        } else {
            now < f.until
        }
    });
    if k.spike.is_none() && k.fans.is_empty() {
        return;
    }
    let moving = k.spike.is_some()
        || k.fans
            .iter()
            .any(|f| f.back.is_some() || f.blades.iter().any(|b| !b.parked));
    let vs = if moving {
        targets(s, id, p)
    } else {
        Vec::new()
    };
    if let Some(mut b) = k.spike.take() {
        let hit = b.step(&vs, None, true);
        draw(s, id, b, true, false);
        if let Some(v) = hit {
            mark_hit(s, id, k, v, ap);
        }
        if !b.done {
            k.spike = Some(b)
        }
    }
    for f in &mut k.fans {
        let back = f.back.is_some();
        for (index, b) in f.blades.iter_mut().enumerate() {
            if b.done {
                continue;
            }
            if !back && b.parked {
                if (now - f.sent) % 6 == 0 {
                    draw(s, id, *b, false, true);
                }
                continue;
            }
            if back {
                let from = b.at;
                b.step(&[], Some(p), false);
                draw(s, id, *b, false, false);
                for &v in &vs {
                    if f.returned[index].contains(&v.id)
                        || contact(from, b.at, v, 6500.).is_none()
                        || !valid(s, id, v.id)
                    {
                        continue;
                    }
                    f.returned[index].push(v.id);
                    s.checked_deal_damage(id, v.id, 0, 65 + ap * 40 / 100, AttackTypeV1::Skill);
                }
                continue;
            }
            let hit = b.step(&vs, None, false);
            draw(s, id, *b, false, b.parked);
            if let Some(v) = hit.filter(|v| valid(s, id, *v)) {
                s.checked_deal_damage(id, v, 0, 65 + ap * 40 / 100, AttackTypeV1::Skill);
                if valid(s, id, v) {
                    let mut slow = BuffV1::timed("mlbb_gusion_blade_slow", 120);
                    slow.move_speed_mult = -6;
                    s.entity_stack_buff(v, &slow, 5, true);
                }
            }
        }
    }
    if !k.armed && ready(&k.fans, now) && has_buff(s, id, S2_RECAST) {
        k.armed = open_window(s, id, SkillSlotV1::Skill2, S2_CD, 600);
    }
}
#[cfg(test)]
mod flight_tests {
    use super::*;
    #[test]
    fn no_early_unlock_or_duplicate() {
        let mut k = Kit::default();
        assert_eq!(recall(&mut k, 0), 0);
        for sent in [0, 26] {
            k.fans.push(Fan::throw((100000., 200000.), (1., 0.), sent));
        }
        for t in 1..=60 {
            for f in &mut k.fans {
                if t > f.sent {
                    for b in &mut f.blades {
                        b.step(&[], None, false);
                    }
                }
            }
            assert_eq!(ready(&k.fans, t), t == 60);
        }
        k.armed = true;
        assert_eq!(recall(&mut k, 60), 10);
        assert_eq!(recall(&mut k, 61), 0);
    }
    #[test]
    fn first_collision_and_moving_home() {
        let mut b = Blade::new((0., 0.), (1., 0.), 78000.);
        let v = Victim {
            id: 3,
            p: (20000., 0.),
            r: 1000.,
        };
        for _ in 0..5 {
            assert_eq!(b.step(&[v], None, false), None);
        }
        assert_eq!(
            b.step(
                &[
                    Victim {
                        id: 7,
                        p: (30000., 0.),
                        r: 2000.
                    },
                    v
                ],
                None,
                false
            ),
            Some(3)
        );
        assert!(b.parked);
        assert_eq!(b.at, (12500., 0.));
        let old = b.at;
        b.step(&[], Some((0., 30000.)), false);
        assert!((distance(old, b.at) - 5500.).abs() < 0.01);
        for _ in 0..15 {
            b.step(&[], Some((-10000., 34000.)), false);
        }
        assert!(b.done);
        assert_eq!(b.at, (-10000., 34000.));
    }
    #[test]
    fn fan_mirrors_and_cannot_rehit() {
        for x in [-1., 1.] {
            let mut f = Fan::throw((0., 0.), (x, 0.), 1);
            let v = Victim {
                id: 2,
                p: (16000. * x, 0.),
                r: 10000.,
            };
            let mut n = 0;
            for t in 1..=12 {
                for b in &mut f.blades {
                    n += b.step(&[v], None, false).is_some() as usize;
                }
                assert!(!f.settled(t));
            }
            assert_eq!(n, 5);
            assert!(f.settled(13));
            for b in &mut f.blades {
                assert_eq!(b.step(&[v], Some((0., 0.)), false), Some(2));
                assert_eq!(b.step(&[v], Some((0., 0.)), false), None);
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Skill {
    S1Throw,
    S1Recast,
    S2Throw,
    S2Recall,
    UltStart,
    UltSecond,
}
impl StableEffectType for Skill {
    fn apply(&self, s: &mut StableSim, _seed: u64, id: usize, input: InputTargetV1) {
        match self {
            Self::S1Throw if expired_request(s, id, SkillSlotV1::Skill, S1_CD) => return,
            Self::S2Throw if expired_request(s, id, SkillSlotV1::Skill2, S2_CD) => return,
            Self::UltStart if expired_request(s, id, SkillSlotV1::Ult, R_CD) => return,
            Self::S1Recast => {
                s.entity_remove_buff(id, S1_CD);
            }
            Self::S2Recall => {
                s.entity_remove_buff(id, S2_CD);
            }
            Self::UltSecond => {
                s.entity_remove_buff(id, R_CD);
            }
            _ => {}
        }
        let Some(from) = at(s, id) else { return };
        let key = crate::entity_key(s, id);
        let mut k = pop(key);
        let now = s.tick();
        let ok = match self {
            Self::S1Throw | Self::S2Throw => {
                if let Some(aim) = point_for_input(s, id, input) {
                    let (sound, cue, line) = if matches!(self, Self::S1Throw) {
                        ("mlbb_gusion_sfx_s1_throw", 6, "mlbb_gusion_voice_skill1")
                    } else {
                        ("mlbb_gusion_sfx_s2_throw", 8, "mlbb_gusion_voice_skill2")
                    };
                    crate::audio::play_throttled_sfx(s, id, sound, cue, &InputTargetV1::target(id));
                    crate::audio::play_voice(s, id, line);
                    let d = unit(aim.0 - from.0, aim.1 - from.1);
                    if matches!(self, Self::S1Throw) {
                        unmark(s, id, &mut k);
                        k.spike = Some(Blade::new(from, d, 95000.));
                    } else {
                        if has_buff(s, id, S2_RESET_KEEP) {
                            k.fans.retain(|f| f.back.is_none() && now < f.until);
                            k.fans.truncate(1);
                            // The reset preserves the first volley through the new recall window.
                            if let Some(first) = k.fans.first_mut() {
                                first.until = now + S2_RECAST_DURATION;
                            }
                        } else {
                            k.fans.clear();
                        }
                        s.entity_remove_buff(id, S2_RESET_KEEP);
                        k.fans.push(Fan::throw(from, d, now));
                        k.armed = false;
                        signal(s, id, S2_RECAST, S2_RECAST_DURATION);
                    }
                    true
                } else {
                    false
                }
            }
            Self::S1Recast => {
                let ok = commit(s, id, &mut k, None, false);
                unmark(s, id, &mut k);
                ok
            }
            Self::S2Recall => {
                let n = recall(&mut k, now);
                if n > 0 {
                    s.entity_remove_buff(id, S2_RECAST);
                }
                n > 0
            }
            Self::UltStart | Self::UltSecond => {
                let second = matches!(self, Self::UltSecond);
                let ok = point_for_input(s, id, input)
                    .is_some_and(|aim| commit(s, id, &mut k, Some(aim), second));
                if second {
                    s.entity_remove_buff(id, ULT_RECAST);
                }
                if ok && !second {
                    signal(s, id, ULT_RECAST, ULT_RECAST_DURATION);
                    if has_buff(s, id, S2_RECAST) && k.fans.iter().any(|f| f.back.is_none()) {
                        signal(s, id, S2_RESET_KEEP, ULT_RECAST_DURATION);
                    }
                    k.armed = false;
                    s.entity_remove_buff(id, S2_RECAST);
                    unmark(s, id, &mut k);
                    // Invalidate the old mark and its pending flight together on reset.
                    k.spike = None;
                    s.entity_remove_buff(id, S1_CD);
                    s.entity_remove_buff(id, S2_CD);
                    open_window(s, id, SkillSlotV1::Ult, R_CD, 1440);
                    for slot in [SkillSlotV1::Skill, SkillSlotV1::Skill2] {
                        s.entity_reduce_cooldown(id, slot, 9999);
                    }
                }
                if ok {
                    let (sound, cue) = if second {
                        ("mlbb_gusion_sfx_ult_recast", 11)
                    } else {
                        ("mlbb_gusion_sfx_ult", 10)
                    };
                    crate::audio::play_throttled_sfx(s, id, sound, cue, &InputTargetV1::target(id));
                    if !second {
                        crate::audio::play_priority_voice(s, id, "mlbb_gusion_voice_ult");
                    }
                }
                ok
            }
        };
        if ok {
            add_rune(s, id);
        }
        put(key, k);
    }
    fn expected_damage(&self, x: &StatV1) -> (usize, usize) {
        (
            0,
            match self {
                Self::S1Throw => 200 + x.magic_power / 2,
                Self::S1Recast => 200 + x.magic_power,
                Self::S2Throw | Self::S2Recall => 5 * (65 + x.magic_power * 40 / 100),
                _ => 0,
            },
        )
    }
    fn expected_move_distance(&self) -> Option<(usize, u64)> {
        match self {
            Self::UltStart => Some((12, 90000)),
            Self::UltSecond => Some((6, 45000)),
            Self::S1Recast => Some((7, 95000)),
            _ => None,
        }
    }
    fn expected_rush_effect(&self) -> bool {
        self.expected_move_distance().is_some()
    }
}
#[derive(Default)]
pub(crate) struct GusionPassive {
    key: Option<EntityKey>,
}
impl Drop for GusionPassive {
    fn drop(&mut self) {
        if let Some(k) = self.key {
            pop(k);
        }
    }
}
impl StablePassive for GusionPassive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::<Self>::default()
    }
    fn on_spawn(&mut self, s: &mut StableSim, _: usize, id: usize) {
        if let Some(key) = self.key.take() {
            pop(key);
        }
        let key = crate::entity_key(s, id);
        pop(key);
        self.key = Some(key);
        for name in [
            RUNE,
            S1_RECAST,
            S2_RECAST,
            S2_RESET_KEEP,
            ULT_RECAST,
            DASH_SIGNAL,
            S1_CD,
            S2_CD,
            R_CD,
        ] {
            s.entity_remove_buff(id, name);
        }
        set_rune_counter(s, id, 0);
    }
    fn on_dead(&mut self, s: &mut StableSim, _: usize) {
        if let Some(key) = self.key.take() {
            unmark(s, key.entity_id, &mut pop(key));
        }
    }
    fn on_update(&mut self, s: &mut StableSim, _: u64, _: usize, id: usize) {
        let Some(me) = s.get_entity(id) else { return };
        if !me.is_alive() {
            return;
        }
        let ap = me.stat().magic_power;
        let count = me.stat().stack;
        if count > 0 && !has_buff(s, id, RUNE) {
            set_rune_counter(s, id, 0);
        }
        let key = crate::entity_key(s, id);
        if self.key != Some(key) {
            if let Some(old) = self.key.replace(key) {
                pop(old);
            }
        }
        let mut k = pop(key);
        if !k.fans.is_empty() && !has_buff(s, id, S2_RECAST) && !has_buff(s, id, S2_RESET_KEEP) {
            k.fans.retain(|f| f.back.is_some());
        }
        if k.mark.is_some_and(|m| !owns(s, id, m)) {
            unmark(s, id, &mut k);
        }
        move_step(s, id, &mut k);
        if let Some(p) = at(s, id) {
            tick_blades(s, id, &mut k, p, ap);
        }
        put(key, k);
    }
}
pub fn register(m: &mut StableMod) {
    m.scoped()
        .add_native_effect("mlbb_heroes:gusion_basic_attack", GusionBasicAttack);
    use Skill::*;
    for (name, op) in [
        ("s1_throw", S1Throw),
        ("s1_recast", S1Recast),
        ("s2_throw", S2Throw),
        ("s2_recall", S2Recall),
        ("ult_start", UltStart),
        ("ult_second", UltSecond),
    ] {
        m.scoped()
            .add_native_effect(format!("mlbb_heroes:gusion_{name}"), op);
    }
    m.add_native_passive("mlbb_heroes:gusion_passive", GusionPassive::default());
}
