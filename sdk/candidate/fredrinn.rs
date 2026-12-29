//! Fredrinn. Three host actions and an independent Eruption with a one-shot AI intent.
mod rules;
use rules::*;
use Act::*;
type Pos = (u64, u64);
type Axis = (f64, f64);
use crate::{
    domain::{self, DomainOps as _},
    duel_contacts::Scoped as _,
    EntityKey,
};
use mod_api_stable::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};
const LOCK: &str = "mlbb_franco_ult_grip";
const WIDTH: f64 = 6000.;
fn trace(s: &StableSim, id: usize, m: std::fmt::Arguments) {
    static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("FRED_TRACE").is_some());
    if *TRACE {
        crate::wlog(format!(
            "FRED {} t={} id={id} {m}",
            crate::sim_head(s, id).replace("fanny#", "fred#"),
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
            &format!("fred_{tag}"),
            id,
            &InputTargetV1::pos(p.0, p.1),
            0,
            0,
            0,
        );
    }
}
fn sound(s: &mut StableSim, id: usize, key: &str, cue: usize) {
    crate::audio::play_throttled_sfx(s, id, key, 5400 + cue, &InputTargetV1::target(id));
}
fn line(s: &mut StableSim, id: usize, slot: &str) {
    let name = format!("mlbb_fredrinn_voice_{slot}");
    if slot == "ult" || (slot == "pulse" && crate::audio::global_voice_remaining(s).is_none()) {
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
                || !domain::allow(s, id, e.id(), "fred_contact")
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
    if immune(s, v) || !domain::allow(s, id, v, "fred_slow") {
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
fn delta(a: Pos, b: Pos) -> Axis {
    (b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64)
}
fn gap(a: Pos, b: Pos) -> f64 {
    let (x, y) = delta(a, b);
    x.hypot(y)
}
fn dir(a: Pos, b: Pos) -> Option<Axis> {
    let (x, y) = delta(a, b);
    let r = x.hypot(y);
    (r > 0.).then(|| (x / r, y / r))
}
fn ray(p: Pos, d: Axis, len: f64) -> Pos {
    (
        (p.0 as f64 + d.0 * len).round().clamp(0., 960000.) as u64,
        (p.1 as f64 + d.1 * len).round().clamp(0., 960000.) as u64,
    )
}
fn along(a: Pos, b: Pos, q: Pos) -> f64 {
    let (d, e) = delta(a, b);
    let (x, y) = delta(a, q);
    let u = ((x * d + y * e) / (d * d + e * e).max(1.)).clamp(0., 1.);
    (x - u * d).hypot(y - u * e)
}
fn bearing(d: Axis) -> usize {
    ((d.1.atan2(d.0) * 8. / std::f64::consts::PI).round() as i32).rem_euclid(16) as usize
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
fn hard(s: &StableSim, id: usize) -> bool {
    s.get_entity(id).is_some_and(|e| {
        (0..e.cc_count())
            .filter_map(|i| e.cc_at(i))
            .any(|cc| cc.kind != CcKindV1::Animation.code() && cc.tick > 0)
    })
}
fn suppressed(s: &StableSim, id: usize) -> bool {
    s.get_entity(id).is_some_and(|e| {
        (0..e.buff_count())
            .filter_map(|i| e.buff_at(i))
            .any(|b| b.name() == LOCK)
    })
}
#[derive(Clone, Copy)]
struct Cast {
    act: Act,
    t: usize,
    p: Pos,
    d: Axis,
    end: Pos,
    done: bool,
}
struct Receipt {
    t: usize,
    key: EntityKey,
    pre: usize,
    rate: usize,
    sig: Signal,
    skill: Act,
}
#[derive(Default)]
struct State {
    res: Reserve,
    cast: Option<Cast>,
    pulse: Option<usize>,
    last: Option<usize>,
    long: usize,
    lift: usize,
    prev_hp: usize,
    damage: usize,
    receipts: Vec<Receipt>,
    body: Body,
    exit_until: usize,
}
#[derive(Default)]
struct Body {
    prev: Option<Pos>,
    left: bool,
    tag: String,
    hud: String,
    cd: usize,
    until: usize,
    hit: usize,
    basic: &'static str,
}
fn qualifies(k: EntityKindV1) -> bool {
    matches!(
        k,
        EntityKindV1::Champion | EntityKindV1::Jungle | EntityKindV1::Epic
    )
}
fn unlocked(s: &StableSim, id: usize) -> bool {
    s.get_entity(id)
        .and_then(|e| e.cooldown(SkillSlotV1::Ult))
        .is_some_and(|c| c.unlocked)
}
fn put(s: &mut StableSim, id: usize, old: &mut String, new: String) {
    if *old == new {
        return;
    }
    if !old.is_empty() {
        s.entity_remove_buff(id, old);
    }
    if !new.is_empty() {
        s.add_buff(id, &BuffV1::named(&new));
    }
    *old = new;
}
fn directional(s: &mut StableSim, id: usize, p: Pos, tag: &str, d: Axis) {
    fx(s, id, p, &format!("{tag}{}", bearing(d)))
}
fn swing(long: bool, lift: bool) -> &'static str {
    match (long, lift) {
        (true, true) => "both",
        (true, false) => "long",
        (false, true) => "lift",
        _ => "basic",
    }
}
impl State {
    fn draw(&mut self, s: &mut StableSim, id: usize) {
        let Some(c) = s.get_entity(id) else { return };
        let t = s.tick();
        let p = c.pos();
        let mx = c.hp().1.max(1);
        let cd = c.cooldown(SkillSlotV1::Attack).map_or(0, |v| v.remaining);
        let b = &mut self.body;
        if cd > b.cd && cd > 8 && self.cast.is_none() && b.until <= t {
            b.until = t + 20;
            b.basic = swing(self.long > t, self.lift > t)
        }
        b.cd = cd;
        let tag = if let Some(m) = self.cast {
            let n = t.saturating_sub(m.t);
            b.left = m.d.0 < 0.;
            match m.act {
                Thrust => "thrust",
                Dash => "dash",
                Pulse => "pulse",
                Wrath if n < 34 => "raise",
                Wrath if n < 50 => "slam",
                Wrath => "recover",
                Basic => "basic",
            }
        } else if b.until > t {
            b.basic
        } else if t < b.hit {
            "hit"
        } else if let Some(q) = b.prev.filter(|&q| gap(q, p) > 95.) {
            if q.0.abs_diff(p.0) > 45 {
                b.left = p.0 < q.0;
            }
            "walk"
        } else {
            "idle"
        };
        b.prev = Some(p);
        let n = self.res.live(t);
        let mode = if n >= 3
            && c.cooldown(SkillSlotV1::Ult)
                .is_some_and(|v| v.unlocked && v.remaining == 0)
        {
            2
        } else if self.res.permit(Pulse, t, unlocked(s, id)) {
            1
        } else {
            0
        };
        let bar = (self.res.crystal * 12).div_ceil(mx).min(12);
        put(
            s,
            id,
            &mut b.tag,
            format!("fr_body_{tag}{}", if b.left { 'l' } else { 'r' }),
        );
        put(s, id, &mut b.hud, format!("fr_hud_{n}_{mode}_{bar}"));
    }
    fn hit(&mut self, s: &mut StableSim, id: usize, v: usize, act: Act, amount: usize) -> bool {
        let Some(c) = s.get_entity(id) else {
            return false;
        };
        let Some(e) = s
            .get_entity(v)
            .filter(|e| e.is_alive() && e.is_targetable() && e.team() != c.team())
        else {
            return false;
        };
        if !domain::allow(s, id, v, "fred_hit") {
            return false;
        }
        let kind = e.kind();
        let pre = e.hp().0;
        let org = kind.is_some_and(organic);
        if act != Basic && !org {
            return false;
        }
        let key = crate::entity_key_ro(s, v);
        let t = s.tick();
        let sig = Signal::default();
        if org {
            let own = crate::entity_key_ro(s, id);
            let mut all = OUT.lock().unwrap();
            let q = all.entry(own).or_default();
            q.retain(|r| r.1 + 1 >= t);
            q.push((key, t, sig.clone()));
        }
        let ty = if act == Basic {
            AttackTypeV1::BaseAttack
        } else {
            AttackTypeV1::Skill
        };
        if !s.checked_deal_damage_typed(id, v, amount, DamageTypeV1::Ad, ty) {
            return false;
        }
        trace(
            s,
            id,
            format_args!("hit={act:?} victim={v} kind={kind:?} raw={amount} hp={pre}"),
        );
        if org {
            let rate = match kind {
                Some(EntityKindV1::Minion) => 10,
                Some(EntityKindV1::Champion) if act == Wrath => 40,
                _ => 20,
            };
            self.receipts.push(Receipt {
                t,
                key,
                pre,
                rate,
                sig,
                skill: act,
            });
        }
        kind.is_some_and(qualifies)
    }
    fn settle(&mut self, s: &mut StableSim, id: usize, p: Pos) {
        let Some(c) = s.get_entity(id) else { return };
        let (hp, mx) = c.hp();
        let t = s.tick();
        let loss = confirmed(self.prev_hp, hp, std::mem::take(&mut self.damage));
        self.prev_hp = hp;
        if loss > 0 {
            self.res.loss(t, loss, mx.saturating_sub(hp));
            self.body.hit = t + 10;
            fx(s, id, p, "store");
            trace(
                s,
                id,
                format_args!("loss={loss} energy={}", self.res.crystal),
            );
        }
        self.res.tick(t, hp, mx);
        let mut total = 0;
        self.receipts.retain(|r| {
            if t <= r.t {
                return true;
            }
            let v = r.key.entity_id;
            if let Some(e) = s
                .get_entity(v)
                .filter(|_| crate::entity_key_ro(s, v) == r.key)
            {
                let actual = confirmed(
                    r.pre,
                    e.hp().0,
                    r.sig.load(Ordering::Relaxed).saturating_sub(1),
                );
                total += actual * r.rate;
                trace(
                    s,
                    id,
                    format_args!(
                        "receipt={:?} target={v} hp_loss={actual} rate={}",
                        r.skill, r.rate
                    ),
                );
            }
            false
        });
        if total > 0 && hp > 0 {
            let n = self.res.redeem(total, mx.saturating_sub(hp));
            if n > 0 {
                s.checked_heal(id, id, n);
                fx(s, id, p, "restore");
                trace(
                    s,
                    id,
                    format_args!("convert={n} energy={}", self.res.crystal),
                );
            }
        }
    }
    fn step(&mut self, s: &mut StableSim, id: usize, mut m: Cast) {
        let t = s.tick();
        let n = t.saturating_sub(m.t);
        let Some(c) = s.get_entity(id) else { return };
        let p = c.pos();
        let level = c.level();
        let mx = c.hp().1;
        let extra = c
            .stat()
            .attack
            .saturating_sub(91 + 4 * level.saturating_sub(1));
        let act = m.act;
        let d = m.d;
        if !m.done
            && (if act == Wrath {
                suppressed(s, id)
            } else {
                hard(s, id)
            })
        {
            trace(s, id, format_args!("interrupt={act:?}"));
            return;
        }
        let mut gain = false;
        let mut cut = [0, 0];
        if !m.done {
            match act {
                Thrust if n >= 12 => {
                    m.done = true;
                    directional(s, id, p, "streak", d);
                    sound(s, id, "mlbb_alpha_skill1_cast", 1);
                    for (v, q, r) in targets(s, id, p, 51000., false) {
                        if along(p, ray(p, d, 39000.), q) > WIDTH + r {
                            continue;
                        }
                        let camp = s
                            .get_entity(v)
                            .is_some_and(|e| matches!(e.kind(), Some(EntityKindV1::Jungle)));
                        let raw = (44 + mx * 5 / 100 + extra * 55 / 100)
                            * (if camp { 170 } else { 100 })
                            / 100;
                        gain |= self.hit(s, id, v, act, raw);
                        slow(s, id, v, "fr_slow", 30, 120);
                    }
                    self.long = t + 180;
                    s.entity_remove_buff(id, "fr_reach");
                    s.add_buff(id, &BuffV1::timed("fr_reach", 180));
                }
                Dash => {
                    let q = ray(m.p, d, gap(m.p, m.end) * n.min(16) as f64 / 16.);
                    let mut best = gap(p, q);
                    let mut target = None;
                    for (v, x, r) in targets(s, id, p, 26000., false) {
                        if !s
                            .get_entity(v)
                            .is_some_and(|e| e.kind().is_some_and(qualifies))
                        {
                            continue;
                        }
                        let (dx, dy) = delta(p, x);
                        let f = dx * d.0 + dy * d.1;
                        let side = (dx * d.1 - dy * d.0).abs();
                        let rr = 6500. + r;
                        if f < 0. || side > rr {
                            continue;
                        }
                        let entry = (f - (rr * rr - side * side).sqrt()).max(0.);
                        if entry <= best {
                            best = entry;
                            target = Some(v);
                        }
                    }
                    if let Some(v) = target {
                        push(s, id, p, ray(p, d, best), 1, 1);
                        gain = self.hit(s, id, v, act, 65 + extra * 65 / 100);
                        m.done = true;
                    } else {
                        push(s, id, m.p, m.end, n, 16);
                        m.done = n >= 16;
                    }
                    if m.done {
                        self.lift = t + 180;
                        trace(
                            s,
                            id,
                            format_args!("dash_stop={:?} contact={target:?}", point(s, id)),
                        );
                    }
                }
                Pulse if n >= 12 => {
                    m.done = true;
                    fx(s, id, p, "ring");
                    sound(s, id, "mlbb_aldous_s2_cast", 2);
                    for (v, _, _) in targets(s, id, p, 28000., false) {
                        gain |= self.hit(s, id, v, act, 70 + extra * 55 / 100);
                        if !immune(s, v)
                            && s.get_entity(v)
                                .is_some_and(|e| !matches!(e.kind(), Some(EntityKindV1::Epic)))
                        {
                            let mut cc = CcV1::of_kind(CcKindV1::Taunt, 60);
                            cc.target = id;
                            s.checked_apply_cc(id, v, &cc);
                            s.add_buff(v, &BuffV1::timed("fr_taunt", 60));
                        }
                    }
                    if gain {
                        for (i, slot) in [SkillSlotV1::Skill, SkillSlotV1::Skill2]
                            .into_iter()
                            .enumerate()
                        {
                            if let Some(cd) = s.get_entity(id).and_then(|e| e.cooldown(slot)) {
                                let n = refund(cd.remaining);
                                cut[i] = n;
                                if n > 0 {
                                    s.entity_reduce_cooldown(id, slot, n);
                                }
                            }
                        }
                        s.add_buff(
                            id,
                            &BuffV1 {
                                defence: 12,
                                magic_resistance: 12,
                                ..BuffV1::timed("fr_armor", 180)
                            },
                        );
                    }
                }
                Wrath if n >= 42 => {
                    m.done = true;
                    directional(s, id, m.p, "cracks", d);
                    directional(s, id, m.p, "center", d);
                    sound(s, id, "mlbb_aldous_atk_hit", 3);
                    let e = self.res.crystal;
                    for (v, q, _) in targets(s, id, m.p, 45000., false) {
                        let (dx, dy) = delta(m.p, q);
                        let Some(center) = sector(gap(m.p, q), dx * d.0 + dy * d.1) else {
                            continue;
                        };
                        let kind = s.get_entity(v).and_then(|u| u.kind());
                        let epic = matches!(kind, Some(EntityKindV1::Epic));
                        let amount = if epic || matches!(kind, Some(EntityKindV1::Champion)) {
                            wrath(e, center, level, epic)
                        } else {
                            raw_slam(e, center)
                        };
                        trace(
                            s,
                            id,
                            format_args!("slam target={v} center={center} energy={e} raw={amount}"),
                        );
                        gain |= self.hit(s, id, v, act, amount);
                    }
                }
                _ => {}
            }
        }
        if gain {
            self.res.gain(t);
            trace(
                s,
                id,
                format_args!("gain={act:?} points={} cut={cut:?}", self.res.points),
            )
        }
        let end = match act {
            Thrust => 26,
            Dash => 18,
            Pulse => 24,
            Wrath => 62,
            Basic => 0,
        };
        if n < end {
            self.cast = Some(m)
        } else {
            trace(s, id, format_args!("end={act:?}"))
        }
    }
}
include!("fredrinn/host.rs");
