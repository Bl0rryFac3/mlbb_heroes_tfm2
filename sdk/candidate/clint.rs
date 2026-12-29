//! Clint — one native attack clock, one chamber and a host-owned grenade magazine.
mod rules;
use rules::*;
use Act::*;
const READY: &str = "cl_rifle_ready";
const CRIT: &str = "cl_crit";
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
fn trace(s: &StableSim, id: usize, m: std::fmt::Arguments) {
    static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("CLINT_TRACE").is_some());
    if *TRACE {
        crate::wlog(format!(
            "CLINT {} t={} id={id} {m}",
            crate::sim_head(s, id).replace("fanny#", "clint#"),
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
            &format!("cl_{tag}"),
            id,
            &InputTargetV1::pos(p.0, p.1),
            0,
            0,
            0,
        );
    }
}
fn sound(s: &mut StableSim, id: usize, key: &str, cue: usize) {
    crate::audio::play_throttled_sfx(s, id, key, 5500 + cue, &InputTargetV1::target(id));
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
            if visible && !s.is_visible(team, e.id()) || !domain::allow(s, id, e.id(), "cl_contact")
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
    if immune(s, v) || !domain::allow(s, id, v, "cl_slow") {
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
fn forget(k: EntityKey) {
    states().remove(&k);
}
fn held(s: &StableSim, id: usize) -> bool {
    s.get_entity(id).is_none_or(|c| {
        (0..c.buff_count())
            .filter_map(|i| c.buff_at(i))
            .any(|b| b.name() == "mlbb_franco_ult_grip")
    })
}
#[derive(Clone, Copy)]
struct Cast {
    act: Act,
    t: usize,
    d: Axis,
    v: usize,
    seed: u64,
    ad: usize,
    ap: usize,
    fire: usize,
    origin: Pos,
    landing: Option<Pos>,
}
#[derive(Default)]
struct State {
    chamber: Chamber,
    cast: Option<Cast>,
    rounds: Vec<Round>,
    sent: Vec<usize>,
    contacts: Vec<usize>,
    next_r: usize,
    prev: Option<Pos>,
    left: bool,
    tag: String,
    hud: String,
    glint: String,
    hurt: usize,
    walking: usize,
    clean_at: usize,
    bind: Option<(usize, usize)>,
    stock: Option<usize>,
    last: Option<usize>,
}
struct Round {
    act: Act,
    from: Pos,
    d: Axis,
    remaining: f64,
    target: usize,
    hit: Vec<usize>,
    ad: usize,
    ap: usize,
    crit: bool,
    age: usize,
}
impl Act {
    fn tag(self) -> &'static str {
        match self {
            Basic => "basic",
            Rifle => "rifle",
            Volley => "volley",
            Net => "net",
            Grenade => "grenade",
        }
    }
    fn timing(self) -> (usize, usize) {
        match self {
            Basic | Rifle => (8, 22),
            Volley => (5, 32),
            Net => (6, 22),
            Grenade => (9, 24),
        }
    }
}
fn clear_roll(s: &mut StableSim, id: usize) {
    s.entity_remove_buff(id, CRIT);
    s.add_buff(id, &BuffV1::timed("cl_refresh", 1));
}
impl State {
    fn draw(&mut self, s: &mut StableSim, id: usize) {
        let Some(c) = s.get_entity(id) else { return };
        let p = c.pos();
        let t = s.tick();
        let slot = c.cooldown(SkillSlotV1::Ult).filter(|d| d.unlocked);
        let n = slot.map(|d| d.charges.min(3));
        if n != self.stock {
            trace(s, id, format_args!("stock={n:?} cd={slot:?}"));
            self.stock = n;
        }
        let tag = if let Some(m) = self.cast {
            self.left = m.d.0 < 0.;
            m.act.tag()
        } else if t < self.hurt {
            "hit"
        } else {
            if let Some(q) = self.prev.filter(|&q| gap(q, p) > 95.) {
                if q.0.abs_diff(p.0) > 60 {
                    self.left = q.0 > p.0
                }
                self.walking = t + 3;
            }
            if self.walking > t {
                "walk"
            } else {
                "idle"
            }
        };
        self.prev = Some(p);
        let side = if self.left { 'l' } else { 'r' };
        put(s, id, &mut self.tag, format!("cl_body_{tag}{side}"));
        put(
            s,
            id,
            &mut self.hud,
            n.map_or_else(String::new, |k| format!("cl_stock_{k}")),
        );
        put(
            s,
            id,
            &mut self.glint,
            if self.chamber.live(t) && matches!(tag, "idle" | "walk") {
                format!("cl_shine_{side}")
            } else {
                String::new()
            },
        );
    }
    fn release(&mut self, s: &mut StableSim, id: usize, m: &mut Cast) {
        let Some(p) = point(s, id) else { return };
        let t = s.tick();
        let mut target = m.v;
        let mut d = m.d;
        let act = match m.act {
            Basic | Rifle => {
                let Some(e) = s
                    .get_entity(target)
                    .filter(|e| e.is_alive() && e.is_targetable())
                else {
                    return;
                };
                let unit = e.kind().is_some_and(organic);
                let kind = self.chamber.release(t, unit);
                if kind == Rifle {
                    s.entity_remove_buff(id, READY);
                }
                d = dir(p, point(s, target).unwrap_or(p)).unwrap_or(d);
                kind
            }
            act => {
                if m.fire == 0 {
                    self.chamber.prime(t);
                    s.entity_remove_buff(id, READY);
                    s.add_buff(id, &BuffV1::timed(READY, WINDOW));
                }
                if act == Volley {
                    let mut list = targets(s, id, p, 82000., true);
                    list.retain(|&(_, pos, r)| {
                        gap(p, pos) <= 70000. + r && in_fan(d, dir(p, pos).unwrap_or(d))
                    });
                    list.sort_by_key(|&(v, q, _)| {
                        let u = dir(p, q).unwrap_or(d);
                        (
                            (1e6 * (1. - u.0 * d.0 - u.1 * d.1)) as usize,
                            gap(p, q) as usize,
                            v,
                        )
                    });
                    target = pick(&list, &self.sent).unwrap_or(usize::MAX);
                    if let Some(&(_, q, _)) = list.iter().find(|x| x.0 == target) {
                        d = dir(p, q).unwrap_or(d);
                    }
                    self.sent.push(target);
                } else if act == Net {
                    m.origin = p;
                    let mut end = legal(s, p, (-d.0, -d.1), 19000);
                    if !safe(s, s.get_entity(id).unwrap().team(), p, end)
                        || crate::granger::blocked(s, id, true)
                    {
                        end = p
                    }
                    m.landing = Some(end);
                    trace(s, id, format_args!("recoil={p:?}->{end:?}"))
                }
                act
            }
        };
        let (range, stem, cue) = match act {
            Basic => (96000., "basic", 0),
            Rifle => (LINE, "lethal", 1),
            Volley => (75000., "basic", 2 + m.fire),
            Net => (51000., "grenade", 7),
            Grenade => (92000., "ult", 8),
        };
        let critical = act == Rifle && crit(m.seed, s.get_entity(id).unwrap().stat().crit_chance);
        sound(s, id, &format!("mlbb_lesley_{stem}"), cue);
        if m.fire == 0 {
            voice(s, id, act)
        }
        if act == Volley && matches!(m.fire, 1 | 2 | 4) {
            directional(s, id, ray(p, d, 14000.), "flash", d)
        }
        trace(
            s,
            id,
            format_args!(
                "fire={act:?} index={} v={target} p={p:?} d={d:?} ad={} crit={critical} until={}",
                m.fire, m.ad, self.chamber.deadline
            ),
        );
        self.rounds.push(Round {
            act,
            from: p,
            d,
            remaining: range,
            target,
            hit: vec![],
            ad: m.ad,
            ap: m.ap,
            crit: critical,
            age: 0,
        });
        m.fire += 1
    }
    fn land_hit(&mut self, s: &mut StableSim, id: usize, b: &Round, v: usize, p: Pos) {
        let Some(e) = s.get_entity(v) else { return };
        let kind = e.kind();
        let hp = e.hp().0;
        let selected = v == b.target;
        let primary = b.act == Basic || (b.act == Rifle && selected);
        let raw = match b.act {
            Basic => b.ad,
            Rifle => {
                if selected {
                    s.entity_remove_buff(id, CRIT);
                    s.add_buff(
                        id,
                        &BuffV1 {
                            crit_chance: if b.crit { 100 } else { -1000 },
                            ..BuffV1::timed(CRIT, 3)
                        },
                    );
                    self.clean_at = s.tick() + 1;
                }
                rifle(b.ad, b.crit, selected)
            }
            Volley => {
                let n = self.contacts.iter().filter(|&&x| x == v).count();
                self.contacts.push(v);
                packet(b.ad, n)
            }
            Net => net(b.ad, b.ap),
            Grenade => grenade(b.ad),
        };
        if !s.checked_deal_damage_typed(
            id,
            v,
            raw,
            DamageTypeV1::Ad,
            if primary {
                AttackTypeV1::BaseAttack
            } else {
                AttackTypeV1::Skill
            },
        ) {
            return;
        }
        trace(
            s,
            id,
            format_args!(
                "hit={:?} v={v} kind={kind:?} hp={hp} base={primary} raw={raw} age={} pos={p:?}",
                b.act, b.age
            ),
        );
        let epic = matches!(kind, Some(EntityKindV1::Epic));
        match b.act {
            Net => {
                if let Some(c) = s
                    .get_entity(id)
                    .and_then(|e| e.cooldown(SkillSlotV1::Skill2))
                {
                    let n = refund(c.cooltime, c.remaining);
                    let ok = s.entity_reduce_cooldown(id, SkillSlotV1::Skill2, n);
                    trace(
                        s,
                        id,
                        format_args!("net refund={n} before={} ok={ok}", c.remaining),
                    )
                }
                if !epic && !immune(s, v) {
                    s.checked_apply_cc(id, v, &CcV1::of_kind(CcKindV1::Bind, 72));
                    let name = "cl_trapped";
                    s.add_buff(v, &BuffV1::timed(&name, 72));
                    self.bind = Some((v, s.tick() + 72));
                }
            }
            Grenade => {
                fx(s, id, p, "burst");
                sound(s, id, "mlbb_lesley_grenade", 10);
                if !epic && !immune(s, v) {
                    slow(s, id, v, "cl_slow", 50, 30);
                }
            }
            Rifle => fx(s, id, p, "spark"),
            _ => fx(s, id, p, "spark"),
        }
    }
}
fn voice(s: &mut StableSim, id: usize, act: Act) {
    let slot = match act {
        Basic | Rifle => "basic",
        Volley => "skill",
        Net => "skill2",
        Grenade => "ult",
    };
    if media::VOICE {
        crate::audio::play_voice(s, id, &format!("mlbb_clint_voice_{slot}"));
    }
}
pub(crate) mod media;
impl State {
    fn advance(&mut self, s: &mut StableSim, id: usize, b: &mut Round) -> bool {
        let t = s.tick();
        let a = b.from;
        let speed: f64 = match b.act {
            Basic => 9000.,
            Rifle => 14200.,
            Net => 5600.,
            Volley => 9700.,
            Grenade => 6800.,
        };
        if b.act == Basic {
            let Some(aim) = point(s, b.target) else {
                return false;
            };
            b.d = dir(a, aim).unwrap_or(b.d)
        }
        let dist = speed.min(b.remaining);
        let q = ray(a, b.d, dist);
        let mut hits = Vec::new();
        let mut candidate = |v: usize, p: Pos, r: f64| {
            if !b.hit.contains(&v) {
                let width = match b.act {
                    Rifle => 3000.,
                    Net | Grenade => 2600.,
                    _ => 1600.,
                };
                if let Some(f) = intersection(a, q, p, r + width) {
                    hits.push((f, v, p));
                }
            }
        };
        if matches!(b.act, Basic | Volley) {
            if let Some(v) = s.get_entity(b.target).filter(|e| {
                e.is_alive() && e.is_targetable() && domain::allow(s, id, e.id(), "cl_round")
            }) {
                candidate(v.id(), v.pos(), v.radius() as f64)
            }
        } else {
            for (v, p, r) in targets(s, id, a, dist + 16000., false) {
                candidate(v, p, r)
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut stop = false;
        let mut end = q;
        for (f, v, p) in hits {
            self.land_hit(s, id, b, v, p);
            b.hit.push(v);
            if b.act != Rifle {
                stop = true;
                end = ray(a, b.d, dist * f);
                break;
            }
        }
        let tag = match b.act {
            Basic => "round",
            Rifle => "trace",
            Volley => "quick",
            Net => "net",
            Grenade => "shell",
        };
        if b.age == 0 && gap(a, end) > 9500. || b.age > 0 {
            directional(s, id, end, tag, b.d)
        }
        b.age += 1;
        b.remaining -= dist;
        b.from = end;
        if b.remaining < 1. || b.age >= 24 || stop || a == q {
            if b.act == Rifle {
                fx(s, id, end, "end")
            }
            if b.hit.is_empty() {
                trace(s, id, format_args!("miss={:?} t={t}", b.act))
            }
            false
        } else {
            true
        }
    }
    fn step(&mut self, s: &mut StableSim, id: usize) {
        let t = s.tick();
        if self.clean_at > 0 && t >= self.clean_at {
            clear_roll(s, id);
            self.clean_at = 0;
        }
        if self.chamber.deadline != 0 && !self.chamber.live(t) {
            self.chamber.deadline = 0;
            s.entity_remove_buff(id, READY);
        }
        if let Some(mut m) = self.cast.take() {
            let elapsed = t.saturating_sub(m.t);
            if elapsed < m.act.timing().1 && !held(s, id) && !crate::granger::blocked(s, id, false)
            {
                if (m.act == Volley && TIMES.contains(&elapsed))
                    || (m.act != Volley && elapsed == m.act.timing().0)
                {
                    self.release(s, id, &mut m)
                }
                if let Some(end) = m.landing {
                    if crate::granger::blocked(s, id, true) {
                        m.landing = None
                    } else if elapsed > 6 && elapsed <= 16 {
                        let pos = push(s, id, m.origin, end, elapsed - 6, 10);
                        if elapsed == 16 {
                            fx(s, id, pos, "dust");
                            trace(s, id, format_args!("land={pos:?}"))
                        }
                    }
                }
                self.cast = Some(m);
            }
        }
        let mut rounds = std::mem::take(&mut self.rounds);
        rounds.retain_mut(|b| self.advance(s, id, b));
        self.rounds = rounds;
        if let Some((v, end)) = self.bind {
            let active = s.get_entity(v).is_some_and(|e| {
                e.is_alive()
                    && (0..e.cc_count())
                        .filter_map(|i| e.cc_at(i))
                        .any(|c| c.kind == CcKindV1::Bind.code() && c.tick > 0)
            });
            if t >= end || (!active && t + 70 < end) {
                self.bind = None;
                if let Some(p) = point(s, v) {
                    s.entity_remove_buff(v, "cl_trapped");
                    fx(s, id, p, "break")
                }
            }
        }
        self.draw(s, id);
    }
}
impl StableEffectType for Act {
    fn apply(&self, s: &mut StableSim, seed: u64, id: usize, x: InputTargetV1) {
        let Some(c) = s.get_entity(id).filter(|e| e.is_alive()) else {
            return;
        };
        let (t, p, stats, team, level) = (s.tick(), c.pos(), c.stat(), c.team(), c.level());
        let k = crate::entity_key_ro(s, id);
        let d = aim(s, p, x).unwrap_or((if team == 0 { 1. } else { -1. }, 0.));
        let saved = states().remove(&k);
        let Some(mut a) = saved else { return };
        if a.last == Some(t) {
            states().insert(k, a);
            return;
        }
        let mut act = *self;
        if act == Basic
            && a.chamber.live(t)
            && s.get_entity(x.target_id)
                .is_some_and(|e| e.kind().is_some_and(organic))
        {
            act = Rifle;
        }
        if act == Grenade {
            // Data champions can receive direct inputs outside the AI. The engine
            // has already debited the native magazine by the time apply runs.
            if t < a.next_r {
                if let Some(cd) = c.cooldown(SkillSlotV1::Ult) {
                    let ticks = charge_cost(cd.cooltime, cd.max_charges, cd.remaining);
                    let ok = s.entity_reduce_cooldown(id, SkillSlotV1::Ult, ticks);
                    trace(
                        s,
                        id,
                        format_args!("early_grenade refunded={ticks} ok={ok} next={}", a.next_r),
                    );
                }
                states().insert(k, a);
                return;
            }
            a.next_r = t + 60;
        }
        if act == Volley {
            a.sent.clear();
            a.contacts.clear()
        }
        a.last = Some(t);
        a.cast = Some(Cast {
            act,
            t,
            d,
            v: x.target_id,
            seed,
            ad: stats.attack,
            ap: stats.magic_power,
            origin: p,
            landing: None,
            fire: 0,
        });
        trace(
            s,
            id,
            format_args!(
                "cast={act:?} lv={level} team={team} p={p:?} hp={:?} ad={} target={} d={d:?}",
                c.hp(),
                stats.attack,
                x.target_id
            ),
        );
        a.draw(s, id);
        states().insert(k, a);
    }
    fn expected_damage(&self, v: &StatV1) -> (usize, usize) {
        (
            match self {
                Basic => v.attack,
                Rifle => v.attack + 40,
                Volley => (0..5).map(|i| packet(v.attack, i)).sum(),
                Net => net(v.attack, v.magic_power),
                Grenade => grenade(v.attack),
            },
            0,
        )
    }
    fn may_adjust_range(&self) -> bool {
        *self == Basic
    }
    fn range_adjust(&self, e: &StableEntityView, v: &StableEntityView) -> u64 {
        if *self == Basic && v.kind().is_some_and(organic) && e.has_buff(READY) {
            BONUS
        } else {
            0
        }
    }
}
impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }
    fn on_spawn(&mut self, s: &mut StableSim, _: usize, id: usize) {
        let k = crate::entity_key(s, id);
        if let Some(prev) = self.key.replace(k) {
            forget(prev)
        }
        let mut a = State::default();
        a.left = s.get_entity(id).is_some_and(|e| e.team() != 0);
        a.draw(s, id);
        trace(s, id, format_args!("spawn left={}", a.left));
        states().insert(k, a);
    }
    fn on_dead(&mut self, s: &mut StableSim, _: usize) {
        if let Some(k) = self.key.take() {
            let id = k.entity_id;
            let old = states().remove(&k);
            if let Some(a) = old {
                for name in [a.tag.as_str(), &a.glint, &a.hud, CRIT, READY] {
                    if !name.is_empty() {
                        s.entity_remove_buff(id, name);
                    }
                }
            }
            trace(s, id, format_args!("dead"));
        }
    }
    fn on_update(&mut self, s: &mut StableSim, _: u64, _: usize, id: usize) {
        let Some(k) = self.key else { return };
        if s.is_end() {
            forget(k);
            return;
        }
        if point(s, id).is_none() {
            return;
        }
        let saved = states().remove(&k);
        if let Some(mut a) = saved {
            a.step(s, id);
            if self.key == Some(k) && point(s, id).is_some() {
                states().insert(k, a);
            }
        }
    }
    fn on_attack(&mut self, s: &mut StableSim, _: usize, id: usize, v: usize, d: &mut usize) {
        trace(s, id, format_args!("receipt v={v} damage={d}"));
    }
    fn on_damaged(&mut self, s: &mut StableSim, _: usize, id: usize, from: usize, amt: usize) {
        if amt > 0 {
            if let Some(k) = self.key {
                if let Some(a) = states().get_mut(&k) {
                    if a.cast.is_none() && a.hurt <= s.tick() {
                        a.hurt = s.tick() + 9;
                    }
                }
            }
            trace(s, id, format_args!("taken from={from} damage={amt}"));
        }
    }
}
include!("clint/ai.rs");

pub(crate) fn register(m: &mut StableMod) {
    for (k, act) in [
        ("attack", Basic),
        ("skill", Volley),
        ("skill2", Net),
        ("ult", Grenade),
    ] {
        m.scoped()
            .add_native_effect(format!("mlbb_heroes:clint_{k}"), act);
    }
    m.add_native_passive("mlbb_heroes:clint_passive", Passive::default());
    m.add_player_input_ai(Sheriff);
}
