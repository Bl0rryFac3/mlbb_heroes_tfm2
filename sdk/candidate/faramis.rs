//! Faramis. All clocks use simulation ticks. No self-directed walking orders.
use crate::{
    domain::{self, DomainOps as _},
    duel_contacts::Scoped as _,
    EntityKey,
};
use mod_api_stable::*;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{LazyLock, Mutex},
};
type Pos = (u64, u64);
fn point(s: &StableSim, id: usize) -> Option<Pos> {
    s.get_entity(id).filter(|e| e.is_alive()).map(|e| e.pos())
}
fn dist(a: Pos, b: Pos) -> f64 {
    (a.0 as f64 - b.0 as f64).hypot(a.1 as f64 - b.1 as f64)
}
fn lerp(a: Pos, b: Pos, q: f64) -> Pos {
    (
        (a.0 as f64 + (b.0 as f64 - a.0 as f64) * q) as u64,
        (a.1 as f64 + (b.1 as f64 - a.1 as f64) * q) as u64,
    )
}
fn show(s: &StableSim) -> bool {
    !matches!(
        s.sim_origin()
            .and_then(|x| SimOriginKindV1::from_code(x.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    )
}
fn fx(s: &mut StableSim, id: usize, p: Pos, name: &str) {
    if show(s) {
        s.play_view_effect(
            &format!("far_{name}"),
            id,
            &InputTargetV1::pos(p.0, p.1),
            0,
            0,
            0,
        );
    }
}
fn trace(s: &StableSim, id: usize, event: std::fmt::Arguments) {
    static LOG: LazyLock<bool> = LazyLock::new(|| std::env::var_os("FARAMIS_TRACE").is_some());
    if *LOG {
        crate::wlog(format!(
            "FAR {} t={} id={id} {event}",
            crate::sim_head(s, id).replace("fanny#", "faramis#"),
            s.tick()
        ));
    }
}
fn amount(l: usize, ap: usize, max: usize) -> usize {
    85 + 4 * l + max * 8 / 100 + ap * 35 / 100
}
// The shield and the save have separate lifetimes. A shield is a native
// timed layer without a removal handle. Only this caster owns the floor.
// The host applies it before reporting the next entity update, including
// when an otherwise lethal packet and its follow-up arrive together.
const RECOVER: &str = "far_specter_recovery";
const RESCUE_TICKS: usize = 78;
const SUPPRESSED: &str = "mlbb_franco_ult_grip";

struct Specter {
    key: EntityKey,
    hp: usize,
}
fn present(e: &StableEntity<'_, '_>, name: &str) -> bool {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .any(|b| b.name() == name)
}
fn other_save(e: &StableEntity<'_, '_>, ours: &str) -> bool {
    (0..e.buff_count())
        .filter_map(|i| e.buff_at(i))
        .any(|b| b.undying && b.name() != ours)
}
fn recover(s: &mut StableSim, caster: usize, to: usize, previous: usize) {
    let Some(e) = s.get_entity(to).filter(|e| e.is_alive() && e.hp().0 > 0) else {
        return;
    };
    let (hp, max) = e.hp();
    let p = e.pos();
    // ABI 13 can clear CC only as a group. Preserve displacement,
    // suppression and unknown statuses instead of breaking their owners.
    let clear = !present(&e, SUPPRESSED)
        && (0..e.cc_count())
            .filter_map(|i| e.cc_at(i))
            .filter(|cc| cc.tick > 0)
            .all(|cc| {
                !matches!(
                    CcKindV1::from_code(cc.kind),
                    None | Some(CcKindV1::ForceMove | CcKindV1::Animation)
                )
            });
    if clear && e.cc_count() > 0 {
        s.entity_clear_cc(to);
    }
    // Refund only damage spilling through the shield on this update.
    // Do not heal to the amount at cast time, roll back healing, or
    // write HP to a dead entity. No heal event or support multiplier.
    if hp < previous.min(max) {
        s.entity_set_hp(to, previous.min(max));
    }
    // Short recovery. Protect already committed hits without banishing
    // the unit or taking over its body, inventory or personal cooldown.
    for kind in [CcKindV1::BlockAttack, CcKindV1::BlockSkill, CcKindV1::Bind] {
        s.apply_cc(to, &CcV1::of_kind(kind, RESCUE_TICKS as u64));
    }
    s.add_buff(
        to,
        &BuffV1 {
            undying: true,
            damaged_reduce: 100,
            ..BuffV1::timed(RECOVER, RESCUE_TICKS)
        },
    );
    fx(s, caster, p, "break");
    sound(s, caster, p, "mlbb_alice_rise", 4);
    trace(
        s,
        caster,
        format_args!(
            "recover to={to} hp={hp} before={previous} current={:?} until={}",
            s.get_entity(to).map(|e| e.hp().0),
            s.tick() + RESCUE_TICKS
        ),
    );
}
struct Recovery {
    key: EntityKey,
    hp: usize,
    end: usize,
}
impl Recovery {
    // TFM2 applies a small minimum even at 100 damage reduction. The
    // observed 8,000 AP follow-up could still remove 79 HP. Keep the HP
    // snapshot only while our own timed recovery marker is live.
    fn tick(&mut self, s: &mut StableSim, caster: usize, to: usize) -> bool {
        if s.tick() >= self.end
            || crate::entity_key_ro(s, to) != self.key
            || !domain::allow(s, caster, to, "realm")
        {
            return false;
        }
        let Some(e) = s.get_entity(to).filter(|e| {
            e.is_alive() && e.hp().0 > 0 && present(e, RECOVER) && !other_save(e, RECOVER)
        }) else {
            return false;
        };
        let (hp, max) = e.hp();
        self.hp = self.hp.max(hp).min(max);
        if hp < self.hp {
            s.entity_set_hp(to, self.hp);
            trace(
                s,
                caster,
                format_args!("recovery_guard to={to} hp={hp} saved={}", self.hp),
            );
        }
        true
    }
}
struct Realm {
    end: usize,
    l: usize,
    ap: usize,
    seen: BTreeSet<usize>,
    protected: BTreeMap<usize, Specter>,
    recovery: BTreeMap<usize, Recovery>,
    floor: String,
}
impl Realm {
    fn new(now: usize, l: usize, ap: usize) -> Self {
        Self {
            end: now + 360,
            l,
            ap,
            seen: BTreeSet::new(),
            protected: BTreeMap::new(),
            recovery: BTreeMap::new(),
            floor: String::new(),
        }
    }
    fn close(&mut self, s: &mut StableSim) {
        for (to, state) in std::mem::take(&mut self.protected) {
            if crate::entity_key_ro(s, to) == state.key {
                s.entity_remove_buff(to, &self.floor);
            }
        }
    }
    fn update(&mut self, s: &mut StableSim, id: usize) -> bool {
        let now = s.tick();
        self.recovery.retain(|&to, r| r.tick(s, id, to));
        let Some(c) = s.get_entity(id).filter(|c| now < self.end && c.is_alive()) else {
            self.close(s);
            return !self.recovery.is_empty();
        };
        if self.floor.is_empty() {
            self.floor = format!("far_specter_{id}");
        }
        let (team, p) = (c.team(), c.pos());
        if show(s) && now % 3 == 0 {
            fx(s, id, p, &format!("edge{}", now / 5 % 9));
        }
        let floor = &self.floor;
        self.protected.retain(|&to, state| {
            if crate::entity_key_ro(s, to) != state.key {
                return false;
            }
            let Some(e) = s.get_entity(to) else {
                return false;
            };
            if !present(&e, floor) {
                return false;
            }
            if !e.is_alive()
                || e.hp().0 == 0
                || e.team() != team
                || !e.is_targetable()
                || !domain::allow(s, id, to, "realm")
                || dist(e.pos(), p) > 65000.
                || other_save(&e, floor)
            {
                s.entity_remove_buff(to, floor);
                trace(s, id, format_args!("disarm to={to}"));
                return false;
            }
            let hp = e.hp().0;
            if e.shield() == 0 || (hp == 1 && hp < state.hp) {
                s.entity_remove_buff(to, floor);
                recover(s, id, to, state.hp);
                self.recovery.insert(
                    to,
                    Recovery {
                        key: state.key,
                        hp: state.hp.max(hp),
                        end: now + RESCUE_TICKS,
                    },
                );
                return false;
            }
            state.hp = hp;
            if show(s) && now % 3 == 0 {
                fx(s, id, e.pos(), &format!("guard{}", now / 4 % 9));
            }
            true
        });
        let candidates: Vec<_> = (0..s.entity_count())
            .filter_map(|i| s.entity_at(i))
            .filter(|e| {
                e.is_alive()
                    && e.is_champion()
                    && e.team() == team
                    && e.is_targetable()
                    && !self.seen.contains(&e.id())
                    && dist(e.pos(), p) <= 65000.
                    && domain::allow(s, id, e.id(), "realm")
            })
            .map(|e| {
                (
                    e.id(),
                    e.hp(),
                    e.shield(),
                    !other_save(&e, "") && !present(&e, SUPPRESSED),
                )
            })
            .collect();
        for (to, (current, max), before, arm) in candidates {
            let hp = amount(self.l, self.ap, max);
            let left = self.end - now;
            if !s.entity_add_shield(to, hp, left) {
                continue;
            }
            self.seen.insert(to);
            // Never replace an active Molina's Gift, Eternal Evil, or
            // another caster's guard. The normal speed and shield still apply.
            if arm && current > 0 {
                s.add_buff(
                    to,
                    &BuffV1 {
                        undying: true,
                        ..BuffV1::timed(floor, left)
                    },
                );
                self.protected.insert(
                    to,
                    Specter {
                        key: crate::entity_key(s, to),
                        hp: current,
                    },
                );
            }
            s.entity_stack_buff(
                to,
                &BuffV1 {
                    move_speed_mult: 30,
                    ..BuffV1::timed("far_haste", 60.min(left))
                },
                1,
                true,
            );
            trace(
                s,
                id,
                format_args!(
                    "grant to={to} hp={hp} old={before} shield={} left={left} armed={arm}",
                    s.get_entity(to).map_or(0, |e| e.shield())
                ),
            );
        }
        true
    }
}

include!("faramis_runtime.rs");
#[cfg(test)]
#[path = "faramis_tests.rs"]
mod tests;

fn sound(s: &mut StableSim, id: usize, p: Pos, event: &str, slot: usize) {
    if show(s) {
        crate::audio::play_throttled_sfx(s, id, event, 5200 + slot, &InputTargetV1::pos(p.0, p.1));
    }
}
fn organic(e: &StableEntity) -> bool {
    match e.kind() {
        Some(EntityKindV1::Summon) => e.hp().1 > 10,
        Some(
            EntityKindV1::Jungle
            | EntityKindV1::Epic
            | EntityKindV1::Serpen
            | EntityKindV1::Champion
            | EntityKindV1::Minion,
        ) => true,
        _ => false,
    }
}
fn enemy(s: &StableSim, id: usize, team: usize, e: &StableEntity) -> bool {
    e.team() != team
        && e.is_alive()
        && e.is_targetable()
        && organic(e)
        && domain::allow(s, id, e.id(), "far_damage")
}
fn souls_allowed(k: Option<EntityKindV1>) -> bool {
    matches!(k, Some(EntityKindV1::Champion | EntityKindV1::Summon))
}
const STACK: &str = "far_souls";
const RETURN: &str = "far_return";
struct DropPoint {
    pos: Pos,
    at: usize,
    pickup: Option<usize>,
}
#[derive(Default)]
struct Souls {
    count: usize,
    points: Vec<DropPoint>,
    last: BTreeMap<usize, usize>,
    near: BTreeSet<usize>,
    dead: BTreeMap<usize, usize>,
    pending: Vec<(EntityKey, Pos, usize, usize, Receipt)>,
}
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
type Receipt = Arc<AtomicUsize>;
type Outgoing = (EntityKey, usize, Receipt);
static PACKET: LazyLock<Mutex<HashMap<EntityKey, Vec<Outgoing>>>> = LazyLock::new(Default::default);
fn hit(s: &mut StableSim, id: usize, to: usize, d: usize, souls: &mut Souls, kind: &str) {
    let Some(c) = s.get_entity(id) else { return };
    let Some(e) = s.get_entity(to).filter(|e| enemy(s, id, c.team(), e)) else {
        return;
    };
    let (p, h, sh, ok) = (e.pos(), e.hp().0, e.shield(), souls_allowed(e.kind()));
    let key = crate::entity_key_ro(s, id);
    let target = crate::entity_key_ro(s, to);
    let signal = Receipt::default();
    if ok {
        let mut guard = PACKET.lock().unwrap();
        let list = guard.entry(key).or_default();
        list.retain(|x| x.1 + 1 >= s.tick());
        list.push((target, s.tick(), signal.clone()));
    }
    s.checked_deal_damage_typed(id, to, d, DamageTypeV1::Ap, AttackTypeV1::Skill);
    let receipt = signal.load(Ordering::Relaxed).checked_sub(1);
    let after = s.get_entity(to).map_or(0, |e| e.hp().0);
    trace(
        s,
        id,
        format_args!("{kind} target={to} raw={d} hp={h}->{after} shield={sh} receipt={receipt:?}"),
    );
    if ok && receipt.unwrap_or(d.saturating_sub(sh)) > 0 {
        if after < h {
            souls.drop_at(s, id, to, p, false);
        } else {
            souls.pending.push((target, p, h, s.tick(), signal));
        }
    }
}
fn heal(ap: usize) -> usize {
    24 + ap / 5
}
fn bonus(n: usize) -> i32 {
    (n / 2).min(15) as i32
}
fn chance(seed: u64, id: usize, t: usize) -> bool {
    let mut a = seed ^ (id as u64).wrapping_mul(2654435761) ^ (t as u64).rotate_left(17);
    a = (a ^ (a >> 16)).wrapping_mul(0x9e3779b97f4a7c15);
    (a ^ (a >> 32)) % 5 == 0
}
impl Souls {
    // The engine follows the owner for Animated status artwork. Leave the AP buff independent.
    fn display(s: &mut StableSim, id: usize, old: usize, new: usize) {
        if old == new || !show(s) { return; }
        if old != 0 { s.entity_remove_buff(id, &format!("far_count{old}")); }
        if new != 0 { s.add_buff(id, &BuffV1::named(&format!("far_count{new}"))); }
    }

    fn drop_at(&mut self, s: &StableSim, id: usize, to: usize, pos: Pos, death: bool) {
        let now = s.tick();
        if death {
            if self
                .dead
                .insert(to, now)
                .is_some_and(|v| now.saturating_sub(v) < 4)
                || self
                    .last
                    .get(&to)
                    .is_some_and(|&t| now.saturating_sub(t) <= 1)
            {
                return;
            }
        } else {
            if self.last.get(&to).is_some_and(|&t| t + 240 > now)
                || self.dead.get(&to).is_some_and(|&t| t + 1 >= now)
            {
                return;
            }
            self.last.insert(to, now);
        }
        self.points.push(DropPoint {
            pos,
            at: now,
            pickup: None,
        });
        trace(
            s,
            id,
            format_args!("fragment target={to} death={death} p={pos:?}"),
        );
    }
    fn update(&mut self, s: &mut StableSim, id: usize, shadow: bool) {
        let now = s.tick();
        let Some(c) = s.get_entity(id) else { return };
        let (here, team) = (c.pos(), c.team());
        let old_count = self.count;
        for (key, p, h, t, receipt) in std::mem::take(&mut self.pending) {
            if now == t {
                self.pending.push((key, p, h, t, receipt));
                continue;
            }
            let witness = receipt.load(Ordering::Relaxed);
            trace(
                s,
                id,
                format_args!(
                    "settle victim={} witness={} before={h} after={:?}",
                    key.entity_id,
                    witness,
                    s.get_entity(key.entity_id).map(|v| v.hp().0)
                ),
            );
            if now == t + 1
                && witness > 1
                && crate::entity_key_ro(s, key.entity_id) == key
                && s.get_entity(key.entity_id).is_some_and(|e| e.hp().0 < h)
            {
                self.drop_at(s, id, key.entity_id, p, false);
            }
        }
        // Only an observed transition to death counts. Fog/despawns are not kills.
        if now % 4 == 0 {
            let mut next = BTreeSet::new();
            for i in 0..s.entity_count() {
                let Some(e) = s.entity_at(i) else { continue };
                if e.team() == team
                    || dist(here, e.pos()) > 65000.
                    || !matches!(
                        e.kind(),
                        Some(EntityKindV1::Champion | EntityKindV1::Minion | EntityKindV1::Jungle)
                    )
                    || !domain::allow(s, id, e.id(), "soul")
                {
                    continue;
                }
                if e.is_alive() {
                    if e.is_targetable() && s.is_visible(team, e.id()) {
                        next.insert(e.id());
                    }
                } else if self.near.contains(&e.id())
                    && (e.is_champion() || chance(s.seed(), e.id(), now))
                {
                    self.drop_at(s, id, e.id(), e.pos(), true);
                }
            }
            self.near = next;
            self.last.retain(|_, t| *t + 240 > now);
            self.dead.retain(|_, t| *t + 8 > now);
        }
        self.points.retain_mut(|x| {
            let age = now.saturating_sub(x.at);
            if let Some(t) = x.pickup {
                if now >= t + 9 {
                    return false;
                }
                if show(s) {
                    fx(
                        s,
                        id,
                        lerp(x.pos, here, (now - t) as f64 / 9.),
                        &format!("absorb{}", (now - t).min(7)),
                    )
                }
                return true;
            }
            if age >= 240 {
                return false;
            }
            if show(s) && age % 3 == 0 {
                fx(s, id, x.pos, &format!("soul{}", age / 5 % 9));
            }
            if age >= 6 && dist(here, x.pos) <= if shadow { 38000. } else { 18000. } {
                let Some(c) = s.get_entity(id) else {
                    return false;
                };
                let n = heal(c.stat().magic_power);
                s.checked_heal(id, id, n);
                if self.count < 40 {
                    self.count += 1;
                    s.entity_remove_buff(id, STACK);
                    s.add_buff(
                        id,
                        &BuffV1 {
                            magic_power: self.count as i32,
                            ..BuffV1::named(STACK)
                        },
                    );
                }
                x.pickup = Some(now);
                sound(s, id, here, "mlbb_alice_gleam", 1);
                trace(
                    s,
                    id,
                    format_args!("pickup n={} heal={n} shadow={shadow}", self.count),
                );
            }
            true
        });
        Self::display(s, id, old_count, self.count);
    }
}

const SHADE: &str = "far_shadow";
fn shade_damage(l: usize, ap: usize) -> usize {
    65 + 5 * l + ap * 40 / 100
}
fn bucket(p: Pos, q: Pos, n: usize) -> usize {
    let a = (q.1 as f64 - p.1 as f64).atan2(q.0 as f64 - p.0 as f64);
    ((a.rem_euclid(std::f64::consts::TAU) * n as f64 / std::f64::consts::TAU).round() as usize) % n
}
fn safe(g: &crate::Grid, p: Pos) -> bool {
    let (x, y) = (p.0 as f64, p.1 as f64);
    !g.solid(x, y)
        && [(0., 2600.), (0., -2600.), (2600., 0.), (-2600., 0.)]
            .iter()
            .all(|(dx, dy)| !g.solid(x + dx, y + dy))
}
struct Stamp {
    start: usize,
    d: usize,
    marks: BTreeSet<usize>,
    grid: crate::Grid,
    last: Pos,
    inside: bool,
    unlocked: bool,
}
fn start_stamp(s: &mut StableSim, id: usize, l: usize, ap: usize, p: Pos) -> Stamp {
    s.add_buff(
        id,
        &BuffV1 {
            ignore_wall: true,
            move_speed_mult: 35,
            defence: 12,
            magic_resistance: 12,
            ..BuffV1::timed(SHADE, 181)
        },
    );
    fx(s, id, p, "shift");
    trace(s, id, format_args!("entry p={p:?}"));
    Stamp {
        start: s.tick(),
        d: shade_damage(l, ap),
        marks: BTreeSet::new(),
        grid: crate::fanny_flight::grid(s, None, &crate::units(s)),
        last: p,
        inside: false,
        unlocked: false,
    }
}
impl Stamp {
    fn update(&mut self, s: &mut StableSim, id: usize, souls: &mut Souls) -> bool {
        let t = s.tick();
        let Some(c) = s.get_entity(id) else {
            return false;
        };
        let (p, team) = (c.pos(), c.team());
        if safe(&self.grid, p) {
            self.last = p;
        }
        let wall = self.grid.is_wall(p.0 as f64, p.1 as f64);
        if wall != self.inside {
            trace(
                s,
                id,
                format_args!("inside={wall} p={p:?} safe={:?}", self.last),
            );
            self.inside = wall;
        }
        if t >= self.start + 180
            || !(0..c.buff_count()).any(|i| c.buff_at(i).is_some_and(|b| b.name() == SHADE))
        {
            return false;
        }

        let targets: Vec<_> = (0..s.entity_count())
            .filter_map(|i| s.entity_at(i))
            .filter(|e| e.is_champion() && dist(p, e.pos()) <= 16000. && enemy(s, id, team, e))
            .map(|e| e.id())
            .collect();
        for to in targets {
            if self.marks.insert(to) {
                hit(s, id, to, self.d, souls, "mark");
            }
        }
        self.marks.retain(|&to| {
            s.get_entity(to)
                .is_some_and(|e| enemy(s, id, team, &e) && dist(p, e.pos()) <= 90000.)
        });
        // No need to expose an empty recast to the stock AI.
        if t >= self.start + 12 && !self.unlocked && !self.marks.is_empty() {
            self.unlocked = s.entity_reduce_cooldown(id, SkillSlotV1::Skill, usize::MAX);
        }
        if show(s) && t % 3 == 0 {
            for to in self.marks.iter().copied() {
                if let Some(q) = point(s, to) {
                    fx(s, id, q, &format!("mark{}", t / 4 % 9));
                    let a = bucket(p, q, 32) % 16;
                    let n = (dist(p, q) / 16000.).ceil() as usize;
                    for k in 0..n {
                        fx(
                            s,
                            id,
                            lerp(p, q, (k as f64 + 0.5) / n as f64),
                            &format!("thread{a}_{}", t / 3 % 3),
                        );
                    }
                }
            }
        }
        true
    }
    fn finish(self, s: &mut StableSim, id: usize, souls: &mut Souls) {
        let Some(mut p) = point(s, id) else { return };
        if !safe(&self.grid, p) && safe(&self.grid, self.last) && dist(self.last, p) <= 265000. {
            if s.entity_set_pos(id, self.last.0, self.last.1) {
                p = self.last;
            }
        }
        s.entity_remove_buff(id, SHADE);
        trace(
            s,
            id,
            format_args!(
                "pull age={} count={} p={p:?}",
                s.tick() - self.start,
                self.marks.len()
            ),
        );
        fx(s, id, p, "shift");
        for to in self.marks {
            let Some(e) = s.get_entity(to).filter(|e| {
                e.is_alive() && e.is_targetable() && domain::allow(s, id, to, "stampede")
            }) else {
                continue;
            };
            let q = e.pos();
            let d = dist(q, p);
            if d > 90000. {
                continue;
            }
            let immune = (0..e.buff_count())
                .filter_map(|i| e.buff_at(i))
                .any(|b| b.cc_immune);
            if !immune && d > 5000. {
                let length = (d - 5000.).min(32000.);
                let n = (1..=12)
                    .take_while(|i| safe(&self.grid, lerp(q, p, length * (*i as f64) / 12. / d)))
                    .count();
                if n > 0 {
                    s.checked_entity_pull(id, to, (length / 12.) as usize, n);
                }
            }
            hit(s, id, to, self.d, souls, "tug");
            fx(s, id, q, "impact");
            sound(s, id, q, "mlbb_alice_bind", 2);
        }
    }
}
fn reconcile(s: &mut StableSim, id: usize, deadline: usize) {
    if let Some(cd) = s
        .get_entity(id)
        .and_then(|c| c.cooldown(SkillSlotV1::Skill))
    {
        let remaining = deadline.saturating_sub(s.tick());
        if cd.remaining > remaining {
            s.entity_reduce_cooldown(id, SkillSlotV1::Skill, cd.remaining - remaining);
        }
    }
}

fn direct(l: usize, a: usize) -> usize {
    110 + 8 * l + a * 75 / 100
}
fn echo(l: usize, a: usize) -> usize {
    50 + 4 * l + a * 35 / 100
}
fn inside(p: Pos, q: Pos, dir: f64) -> bool {
    let d = dist(p, q);
    d <= 65000.
        && (d < 100.
            || ((q.0 as f64 - p.0 as f64) * dir.cos() + (q.1 as f64 - p.1 as f64) * dir.sin())
                >= 0.766044443118978 * d)
}
fn angle(p: Pos, q: Pos) -> f64 {
    (q.1 as f64 - p.1 as f64).atan2(q.0 as f64 - p.0 as f64)
}
struct Echo {
    victim: usize,
    start: Pos,
    at: usize,
    end: usize,
    raw: usize,
}
struct Fan {
    pos: Pos,
    dir: f64,
    at: usize,
    l: usize,
    ap: usize,
}
fn scaled(d: usize, champion: bool) -> usize {
    if champion {
        d
    } else {
        d * 7 / 10
    }
}
impl Fan {
    fn commit(&self, s: &mut StableSim, id: usize, so: &mut Souls, shots: &mut Vec<Echo>) {
        let Some(c) = s.get_entity(id) else { return };
        let team = c.team();
        let mut incoming = BTreeMap::<usize, usize>::new();
        let mut targets: Vec<_> = (0..s.entity_count())
            .filter_map(|i| s.entity_at(i))
            .filter(|e| dist(self.pos, e.pos()) <= 100000. && enemy(s, id, team, e))
            .map(|e| (e.id(), e.pos(), e.is_champion()))
            .collect();
        targets.sort_by_key(|t| t.0);
        for &(to, p, champion) in &targets {
            if !inside(self.pos, p, self.dir) {
                continue;
            }
            hit(
                s,
                id,
                to,
                scaled(direct(self.l, self.ap), champion),
                so,
                "fan",
            );
            let mut choices: Vec<_> = targets
                .iter()
                .filter(|&&(v, q, _)| {
                    v != to && dist(p, q) <= 35000. && incoming.get(&v).copied().unwrap_or(0) < 2
                })
                .collect();
            choices.sort_by_key(|&&(v, q, _)| (dist(p, q) as usize, v));
            for (i, &(victim, _, hero)) in choices
                .into_iter()
                .take(if champion { 2 } else { 1 })
                .enumerate()
            {
                *incoming.entry(victim).or_default() += 1;
                let now = s.tick();
                shots.push(Echo {
                    victim,
                    start: p,
                    at: now + i * 6,
                    end: now + 6 + i * 6,
                    raw: scaled(echo(self.l, self.ap), hero),
                });
            }
        }
    }
}
impl Echo {
    fn update(&mut self, s: &mut StableSim, id: usize, so: &mut Souls) -> bool {
        let t = s.tick();
        if t < self.at {
            return true;
        }
        let Some(team) = s.get_entity(id).map(|e| e.team()) else {
            return false;
        };
        let Some(q) = s
            .get_entity(self.victim)
            .filter(|e| enemy(s, id, team, e))
            .map(|e| e.pos())
        else {
            return false;
        };
        if t >= self.end {
            hit(s, id, self.victim, self.raw, so, "echo");
            sound(s, id, q, "mlbb_alice_contact", 3);
            fx(s, id, q, "impact");
            return false;
        }
        if show(s) {
            fx(
                s,
                id,
                lerp(self.start, q, (t - self.at) as f64 / 6.),
                &format!("echo{}_{}", bucket(self.start, q, 16), t - self.at),
            );
        }
        true
    }
}

fn threatens(hp: usize, max: usize, near: usize) -> bool {
    near > 0 && hp * 100 <= max * if near >= 2 { 83 } else { 64 }
}
#[derive(Clone, Copy)]
struct Support;
impl StablePlayerAi for Support {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(*self)
    }
    fn id(&self) -> String {
        "mlbb_heroes_faramis".into()
    }
    fn priority(&self) -> i32 {
        110
    }
    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name.to_ascii_lowercase().contains("faramis")
    }
    fn think(&mut self, ctx: &mut StableAiContext, base: Option<InputV1>) -> Option<InputV1> {
        if base.is_some_and(|i| i.kind == InputKindV1::Return.code()) {
            return base;
        }
        let player = ctx.player_id();
        let mut turns = vec![];
        {
            let s = ctx.sim()?;
            let c = s.get_player(player)?.champion()?;
            let id = c.id();
            let p = c.pos();
            let team = c.team();
            let now = s.tick();
            if !c.is_alive() || crate::granger::blocked(&s, id, false) {
                return base;
            }
            let (deadline, shade, realm, locked) = {
                let g = states();
                let a = g.get(&crate::entity_key_ro(&s, id))?;
                (
                    a.ready,
                    a.stamp
                        .as_ref()
                        .map(|x| (now.saturating_sub(x.start), x.marks.len())),
                    a.realm.as_ref().is_some_and(|r| now < r.end),
                    a.lock > now,
                )
            };
            if locked {
                return base;
            }
            let ready = |slot| {
                c.cooldown(slot)
                    .is_some_and(|v| v.unlocked && v.charges > 0 && v.remaining == 0)
            };
            let (hp, m) = c.hp();
            let danger = hp * 100 < m * 35;
            let mut enemies = vec![];
            let mut allies = vec![];
            for i in 0..s.champion_count() {
                let Some(e) = s.get_entity(s.champion_id_at(i)) else {
                    continue;
                };
                if !e.is_alive()
                    || !e.is_targetable()
                    || !domain::allow(&s, id, e.id(), "protection")
                {
                    continue;
                }
                if e.team() == team && dist(p, e.pos()) <= 65000. {
                    allies.push((e.pos(), e.hp(), e.id()));
                } else if e.team() != team && s.is_visible(team, e.id()) {
                    enemies.push((dist(p, e.pos()), e.id(), e.pos()));
                }
            }
            enemies.sort_by_key(|x| (x.0 as usize, x.1));
            let need = allies.iter().any(|&(q, (h, max), _)| {
                threatens(
                    h,
                    max,
                    enemies
                        .iter()
                        .filter(|(_, _, v)| dist(q, *v) <= 86000.)
                        .count(),
                )
            });
            let vulnerable = allies.iter().any(|&(q, (h, max), other)| {
                other != id && dist(q, p) < 27000. && h * 100 < max * 40
            });
            let act = |kind| InputV1::action(kind, InputTargetV1::NONE);
            if !realm && need && ready(SkillSlotV1::Ult) {
                turns.push(act(InputKindV1::Ult));
            }
            if let Some(&(d, to, q)) = enemies.first() {
                let retreat = danger
                    || base.is_some_and(|i| {
                        i.kind == InputKindV1::Move.code()
                            && hp * 2 < m
                            && dist((i.x, i.y), q) > d + 10000.
                    });
                // Short approach only while Stampede is active. Stop as soon as contact is made.
                if shade.is_some_and(|(age, n)| n == 0 && age < 105)
                    && !retreat
                    && !vulnerable
                    && hp * 100 > m * 46
                    && d > 15000.
                    && d < 68000.
                {
                    let protected = realm
                        && allies.iter().any(|&(pos, (v, max), unit)| {
                            unit != id && v * 100 < max * 70 && dist(q, pos) > 61000.
                        });
                    let guarded = (0..s.entity_count())
                        .filter_map(|i| s.entity_at(i))
                        .any(|u| {
                            u.is_tower()
                                && u.team() != team
                                && u.is_alive()
                                && dist(q, u.pos()) < 75000.
                        });
                    if !protected && !guarded {
                        turns.push(InputV1::move_to(q.0, q.1));
                    }
                }
                if ready(SkillSlotV1::Skill) {
                    if let Some((age, marked)) = shade {
                        if age >= 12
                            && ((marked > 0
                                && !vulnerable
                                && !retreat
                                && (age >= 62 || marked >= 2 || d >= 54000.))
                                || marked > 0 && age >= 166 && !retreat && !vulnerable)
                        {
                            turns.push(act(InputKindV1::Skill));
                        }
                    } else if now >= deadline
                        && ((retreat && d <= 95000.)
                            || (!realm && d <= 50000. && !vulnerable)
                            || d < 17000.)
                    {
                        turns.push(act(InputKindV1::Skill));
                    }
                }
                if ready(SkillSlotV1::Skill2) && d <= 65000. && !retreat {
                    let best = enemies
                        .iter()
                        .filter(|x| x.0 <= 65000.)
                        .max_by_key(|(_, _, a)| {
                            enemies
                                .iter()
                                .filter(|(_, _, b)| inside(p, *b, angle(p, *a)))
                                .count()
                        })
                        .unwrap()
                        .2;
                    turns.push(InputV1::action(
                        InputKindV1::Skill2,
                        InputTargetV1::pos(best.0, best.1),
                    ));
                }
                if base.is_some_and(|i| {
                    i.kind == InputKindV1::Skill.code() && (now < deadline || realm)
                        || i.kind == InputKindV1::Ult.code() && !need
                }) && !retreat
                    && d <= 60000.
                {
                    turns.push(InputV1::action(
                        InputKindV1::Attack,
                        InputTargetV1::target(to),
                    ));
                }
            }
        }
        turns.into_iter().find(|v| ctx.is_valid_input(v)).or(base)
    }
}
pub fn register(m: &mut StableMod) {
    for (name, v) in [
        ("attack", Cast::Basic),
        ("skill", Cast::Stampede),
        ("skill2", Cast::Fan),
        ("ult", Cast::Realm),
    ] {
        m.scoped()
            .add_native_effect(format!("mlbb_heroes:faramis_{name}"), v);
    }
    m.add_native_passive("mlbb_heroes:faramis_passive", Passive::default());
    m.add_player_input_ai(Support);
}
