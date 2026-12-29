//! Benedetta — ABI 13. The stock controller retains its movement and targeting.
mod blade;
use crate::{
    domain::{self, DomainOps as _},
    duel_contacts::Scoped as _,
    EntityKey,
};
use blade::*;
use mod_api_stable::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};
const GUARD_NAME: &str = "bene_guard_48";
const LOCK: &str = "mlbb_franco_ult_grip";
const WIDTH: f64 = 8500.;
fn trace(s: &StableSim, id: usize, m: std::fmt::Arguments) {
    static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("BENE_TRACE").is_some());
    if *TRACE {
        crate::wlog(format!(
            "BENE {} t={} id={id} {m}",
            crate::sim_head(s, id).replace("fanny#", "bene#"),
            s.tick()
        ));
    }
}
fn fx(s: &mut StableSim, id: usize, p: Pos, tag: &str) {
    if !matches!(
        s.sim_origin()
            .and_then(|r| SimOriginKindV1::from_code(r.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    ) {
        s.play_view_effect(
            &format!("bene_{tag}"),
            id,
            &InputTargetV1::pos(p.0, p.1),
            0,
            0,
            0,
        );
    }
}
fn sound(s: &mut StableSim, id: usize, key: &str, cue: usize) {
    crate::audio::play_throttled_sfx(s, id, key, 5300 + cue, &InputTargetV1::target(id));
}
fn line(s: &mut StableSim, id: usize, slot: &str) {
    let name = format!("mlbb_benedetta_voice_{slot}");
    if slot == "ult" {
        crate::audio::play_priority_voice(s, id, &name);
    } else {
        crate::audio::play_voice(s, id, &name);
    }
}
fn point(s: &StableSim, id: usize) -> Option<Pos> {
    s.get_entity(id).filter(|e| e.is_alive()).map(|e| e.pos())
}
fn aim(s: &StableSim, p: Pos, x: InputTargetV1) -> Option<Axis> {
    match InputTargetKindV1::from_code(x.kind)? {
        InputTargetKindV1::Target => dir(p, point(s, x.target_id)?),
        InputTargetKindV1::Pos => dir(p, (x.x, x.y)),
        InputTargetKindV1::Dir => {
            let a = x.dir_x as f64;
            let b = x.dir_y as f64;
            let z = a.hypot(b);
            (z > 0.).then(|| (a / z, b / z))
        }
        _ => None,
    }
}
fn clear(g: &crate::Grid, a: Pos, b: Pos) -> bool {
    crate::path_is_clear(g, (a.0 as f64, a.1 as f64), (b.0 as f64, b.1 as f64))
}
fn legal(s: &StableSim, p: Pos, d: Axis, length: usize) -> Pos {
    let g = crate::granger::ground(s);
    let mut last = p;
    for i in (1000..=length).step_by(1000) {
        let q = ray(p, d, i as f64);
        if !clear(&g, last, q) {
            break;
        }
        last = q;
    }
    last
}
fn safe(s: &StableSim, team: usize, p: Pos, q: Pos) -> bool {
    (0..s.tower_count()).all(|i| {
        s.get_entity(s.tower_id_at(i)).is_none_or(|e| {
            !e.is_alive()
                || e.team() == team
                || gap(q, e.pos()) > 92000.
                || gap(q, e.pos()) > gap(p, e.pos()) + 500.
        })
    })
}
fn organic(k: EntityKindV1) -> bool {
    matches!(
        k,
        EntityKindV1::Champion
            | EntityKindV1::Jungle
            | EntityKindV1::Minion
            | EntityKindV1::Epic
            | EntityKindV1::Summon
    )
}
fn targets(s: &StableSim, id: usize, p: Pos, max: f64, visible: bool) -> Vec<(usize, Pos, f64)> {
    let Some(c) = s.get_entity(id) else {
        return vec![];
    };
    let team = c.team();
    (0..s.entity_count())
        .filter_map(|i| {
            let e = s.entity_at(i)?;
            if e.team() == team
                || !e.is_alive()
                || !e.is_targetable()
                || !organic(e.kind()?)
                || gap(p, e.pos()) > max
            {
                return None;
            }
            if visible && !s.is_visible(team, e.id())
                || !domain::allow(s, id, e.id(), "bene_contact")
            {
                return None;
            }
            Some((e.id(), e.pos(), (e.radius() as f64).clamp(1000., 12000.)))
        })
        .collect()
}
fn immune(s: &StableSim, v: usize) -> bool {
    s.get_entity(v).is_none_or(|e| {
        (0..e.buff_count())
            .filter_map(|i| e.buff_at(i))
            .any(|b| b.cc_immune)
    })
}
fn slow(s: &mut StableSim, id: usize, v: usize, name: &str, n: i32, t: usize) {
    if immune(s, v) || !domain::allow(s, id, v, "bene_slow") {
        return;
    }
    s.entity_remove_buff(v, name);
    s.add_buff(
        v,
        &BuffV1 {
            move_speed_mult: -n,
            ..BuffV1::timed(name, t)
        },
    );
}
// State lives on a single champion in one simulation copy. Never hold the lock
// while calling into the host. Damage and animation callbacks can re-enter.
#[derive(Default)]
struct State {
    meter: Intent,
    body: Body,
    motion: Option<Motion>,
    field: Option<Field>,
    receipts: Vec<Receipt>,
    credited: Vec<(usize, u8)>,
    exit: Option<(usize, Pos)>,
    retreat_until: usize,
    last_damage: usize,
    last_commit: Option<usize>,
    ready_glow: bool,
}
static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
fn states() -> MutexGuard<'static, HashMap<EntityKey, State>> {
    STATES.lock().unwrap_or_else(|e| e.into_inner())
}
#[derive(Default)]
struct Passive {
    key: Option<EntityKey>,
}
impl Drop for Passive {
    fn drop(&mut self) {
        if let Some(k) = self.key.take() {
            forget(k);
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Basic,
    Slash,
    Fan,
    Guard,
    Ult,
}
struct Motion {
    action: Action,
    start: usize,
    from: Pos,
    to: Pos,
    d: Axis,
    prev: Pos,
    seen: Vec<usize>,
    shadow: Vec<usize>,
    guard: Guard,
    escape: bool,
}
impl Motion {
    fn new(action: Action, start: usize, p: Pos, d: Axis, to: Pos) -> Self {
        Self {
            action,
            start,
            from: p,
            to,
            d,
            prev: p,
            seen: vec![],
            shadow: vec![],
            guard: Guard {
                start,
                ..Default::default()
            },
            escape: false,
        }
    }
}
// First contact belongs to a single field and champion, including late entrants.
// Commit only when the host accepts the existing packet. Never create another hit.
fn first_bonus<T: PartialEq>(struck: &[T], target: &T, ad: usize) -> usize {
    if struck.contains(target) { 0 } else { ad * 40 / 100 }
}
#[test]
fn field_per_champion() {
    let mut first = vec![];
    for (target,extra) in [(1,45),(1,0),(2,45),(1,0),(2,0)] {
        let amount=first_bonus(&first,&target,114);
        assert_eq!(amount,extra);
        if amount>0 { first.push(target); }
    }
    assert_eq!(first_bonus(&[],&1,114),45);
    assert_eq!(first_bonus(&[2],&1,164),65);
}
struct Field {
    struck: Vec<EntityKey>,
    start: usize,
    from: Pos,
    to: Pos,
    ad: usize,
    level: usize,
}
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
// Mirrors Faramis's outgoing-damage callback. Re-entrant callbacks must never
// lock the state being updated by the swing. Zero means no callback received.
type Signal = Arc<AtomicUsize>;
type Pending = (EntityKey, usize, Signal);
static OUT: LazyLock<Mutex<HashMap<EntityKey, Vec<Pending>>>> = LazyLock::new(Default::default);
fn forget(k: EntityKey) {
    states().remove(&k);
    OUT.lock().unwrap().remove(&k);
}
fn qualifies(hit: Hit, loss: usize, receipt: Option<usize>, shield: usize) -> bool {
    // A completely absorbed hit is not a grant, even if a teammate hits too.
    hit != Hit::Slash && loss > 0 && receipt.map_or(shield == 0, |d| d > 0)
}
struct Receipt {
    stamp: usize,
    signal: Signal,
    when: usize,
    part: u8,
    target: EntityKey,
    hp: usize,
    shield: usize,
    kind: Hit,
}
fn deal(
    s: &mut StableSim,
    id: usize,
    a: &mut State,
    v: usize,
    h: Hit,
    part: (usize, u8),
    snapshot: Option<(usize, usize)>,
) {
    let Some(c) = s.get_entity(id) else { return };
    let Some(e) = s
        .get_entity(v)
        .filter(|e| e.is_alive() && e.is_targetable())
    else {
        return;
    };
    if c.team() == e.team() || !domain::allow(s, id, v, "bene_strike") {
        return;
    }
    let hero = e.is_champion();
    let kind = e.kind();
    let valid = kind.is_some_and(organic);
    if h != Hit::Basic && !valid {
        return;
    }
    let (l, ad) = snapshot.unwrap_or((c.level(), c.stat().attack));
    let target = crate::entity_key_ro(s, v);
    let extra = if hero && h == Hit::Field {
        a.field.as_ref().map_or(0, |f| first_bonus(&f.struck, &target, ad))
    } else { 0 };
    let amount = damage(h, l, ad, !hero) + extra;
    let ty = if matches!(h, Hit::Basic | Hit::Slash) {
        AttackTypeV1::BaseAttack
    } else {
        AttackTypeV1::Skill
    };
    let hp = e.hp().0;
    let shield = e.shield();
    let eligible = valid && h != Hit::Slash;
    let signal = Signal::default();
    if eligible {
        let t = s.tick();
        let key = crate::entity_key_ro(s, id);
        let mut g = OUT.lock().unwrap();
        let pending = g.entry(key).or_default();
        pending.retain(|e| e.1 + 1 >= t);
        pending.push((target, t, signal.clone()));
    }
    if s.checked_deal_damage_typed(id, v, amount, DamageTypeV1::Ad, ty) {
        if extra > 0 {
            if let Some(f) = a.field.as_mut() { f.struck.push(target); }
            trace(s,id,format_args!("opener={extra} victim={v}"));
        }
        trace(s,id,format_args!("hit={h:?} victim={v} kind={kind:?} raw={amount} hp={hp} shield={shield} lvl={l} ad={ad}"));
        if eligible {
            a.receipts.push(Receipt {
                target,
                when: s.tick(),
                hp,
                shield,
                stamp: part.0,
                part: part.1,
                signal,
                kind: h,
            })
        }
    }
}
impl State {
    fn receipts(&mut self, s: &StableSim, id: usize) {
        let t = s.tick();
        self.credited.retain(|x| t <= x.0 + 32);
        self.receipts.retain(|r| {
            if t <= r.when {
                return true;
            }
            let Some(e) = s.get_entity(r.target.entity_id) else {
                return false;
            };
            if crate::entity_key_ro(s, e.id()) != r.target {
                return false;
            }
            let loss = r.hp.saturating_sub(e.hp().0);
            let key = (r.stamp, r.part);
            let ack = r.signal.load(Ordering::Relaxed).checked_sub(1);
            // One grant per contact group, independent of the number of victims.
            if qualifies(r.kind, loss, ack, r.shield) && !self.credited.contains(&key) {
                self.meter.credit(t);
                self.credited.push(key);
                trace(
                    s,
                    id,
                    format_args!("credit={:?} meter={}", r.kind, self.meter.n),
                );
            }
            trace(
                s,
                id,
                format_args!(
                    "receipt={:?} victim={} delta={} ack={ack:?} shield_delta={}",
                    r.kind,
                    e.id(),
                    loss,
                    r.shield.saturating_sub(e.shield())
                ),
            );
            false
        });
    }
}
fn push(s: &mut StableSim, id: usize, p: Pos, q: Pos, u: usize, n: usize) -> Pos {
    let f = u.min(n) as f64 / n as f64;
    let (x, y) = delta(p, q);
    let v = (
        (p.0 as f64 + x * f).round() as u64,
        (p.1 as f64 + y * f).round() as u64,
    );
    if s.entity_set_pos(id, v.0, v.1) {
        v
    } else {
        point(s, id).unwrap_or(p)
    }
}
fn sweep(s: &mut StableSim, id: usize, a: &mut State, m: &mut Motion, q: Pos) {
    let last = m.prev;
    let blade = m.action == Action::Slash;
    let g = crate::granger::ground(s);
    for (v, p, r) in targets(s, id, q, 35000., false) {
        if !m.seen.contains(&v) && along(last, q, p) <= WIDTH + r && clear(&g, q, p) {
            m.seen.push(v);
            let kind = if blade {
                Hit::Slash
            } else {
                Hit::Body(m.shadow.contains(&v))
            };
            let first = m.seen.len() == 1;
            deal(s, id, a, v, kind, (m.start, 2), None);
            if first {
                sound(s, id, "mlbb_gusion_sfx_attack", 2);
            }
        }
    }
    m.prev = q
}
include!("benedetta/runtime.rs");
include!("benedetta/decisions.rs");

#[cfg(test)]
mod receipt_tests {
    use super::*;
    #[test]
    fn benedetta_charge_gate() {
        for (damage, signal, shield, grant) in [
            (1, Some(0), 3, false),
            (0, Some(8), 0, false),
            (7, None, 8, false),
            (5, Some(5), 3, true),
            (10, None, 0, true),
        ] {
            assert_eq!(qualifies(Hit::Fan, damage, signal, shield), grant);
            assert!(!qualifies(Hit::Slash, damage, signal, shield));
        }
    }
}
