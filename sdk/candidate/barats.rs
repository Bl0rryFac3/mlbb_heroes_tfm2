//! Barats and Detona share one champion, one life and one combat clock.
use crate::EntityKey;
use mod_api_stable::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};
type Point = (u64, u64);
type Dir = (f64, f64);
type Sim<'a> = StableSim<'a>;
type Kind = EntityKindV1;
const HOLD: usize = 72;
const WIND: usize = 18;
const GUARD: &str = "mlbb_barats_charge_guard";
#[derive(Clone, Copy, Debug)]
struct Foe {
    id: usize,
    p: Point,
    r: f64,
    kind: Kind,
}
fn dist(a: Point, b: Point) -> f64 {
    (a.0.abs_diff(b.0) as f64).hypot(a.1.abs_diff(b.1) as f64)
}
fn unit(x: f64, y: f64) -> Dir {
    let n = x.hypot(y);
    if n < 0.01 {
        (1., 0.)
    } else {
        (x / n, y / n)
    }
}
fn dir(a: Point, b: Point) -> Dir {
    unit(b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64)
}
fn ray(a: Point, d: Dir, n: f64) -> Point {
    (
        (a.0 as f64 + d.0 * n).round() as u64,
        (a.1 as f64 + d.1 * n).round() as u64,
    )
}
fn project(a: Point, d: Dir, b: Point) -> (f64, f64) {
    let (x, y) = (b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64);
    (x * d.0 + y * d.1, (x * d.1 - y * d.0).abs())
}
fn terrain(s: &Sim) -> crate::Grid {
    if let Some(mode) = crate::fanny_map::identify(s) {
        return crate::MAP_GRIDS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&mode.code())
            .cloned()
            .unwrap_or_else(|| crate::Grid::builtin(mode));
    }
    crate::granger::ground(s)
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Stop {
    Free,
    Edge,
    Wall,
    Body(usize),
}
fn line(g: &crate::Grid, p: Point, d: Dir, n: f64) -> (Point, Stop) {
    let mut last = p;
    for i in 1..=(n / 500.).ceil() as usize {
        let q = ray(p, d, (i as f64 * 500.).min(n));
        let (x, y) = (q.0 as f64, q.1 as f64);
        if !g.on_map(x, y) || g.beyond_edge(x, y) || x == 0. || y == 0. {
            return (last, Stop::Edge);
        }
        if g.is_wall(x, y) {
            return (last, Stop::Wall);
        }
        last = q;
    }
    (last, Stop::Free)
}
fn sweep(
    g: &crate::Grid,
    p: Point,
    d: Dir,
    n: f64,
    fs: &[Foe],
    skip: Option<usize>,
) -> (Point, Stop) {
    let (q, stop) = line(g, p, d, n);
    let mut limit = dist(q, p);
    let mut out = (q, stop);
    for f in fs
        .iter()
        .filter(|f| f.kind == Kind::Champion && Some(f.id) != skip)
    {
        let (x, y) = project(p, d, f.p);
        let radius = 6000. + f.r;
        if x < 0. || y > radius {
            continue;
        }
        let enter = (x - (radius * radius - y * y).sqrt()).max(0.);
        if enter <= limit
            && crate::path_is_clear(g, (p.0 as f64, p.1 as f64), (f.p.0 as f64, f.p.1 as f64))
        {
            limit = enter;
            out = (ray(p, d, enter), Stop::Body(f.id));
        }
    }
    out
}
fn foes(s: &Sim, team: usize) -> Vec<Foe> {
    (0..s.entity_count())
        .filter_map(|i| {
            let e = s.entity_at(i)?;
            let k = e.kind()?;
            if !matches!(
                k,
                Kind::Champion
                    | Kind::Minion
                    | Kind::Summon
                    | Kind::Jungle
                    | Kind::Epic
                    | Kind::Serpen
            ) || e.team() == team
                || !e.is_alive()
                || !e.is_targetable()
                || !s.is_visible(team, e.id())
            {
                return None;
            }
            Some(Foe {
                id: e.id(),
                p: e.pos(),
                r: (e.radius() as f64).clamp(1000., 12000.),
                kind: k,
            })
        })
        .collect()
}
fn immune(s: &Sim, i: usize) -> bool {
    s.get_entity(i).is_none_or(|e| {
        !e.is_alive()
            || (0..e.buff_count())
                .filter_map(|j| e.buff_at(j))
                .any(|b| b.cc_immune)
    })
}
fn hp(s: &Sim, i: usize) -> usize {
    s.get_entity(i).map_or(0, |e| e.hp().0)
}
fn log(s: &Sim, o: usize, msg: impl std::fmt::Display) {
    if std::env::var_os("MLBB_BARATS_TRACE").is_some() {
        crate::wlog(format!(
            "[BARATS] o={o} t={} view={} {msg}",
            s.tick(),
            s.sim_origin().map_or(99, |a| a.kind)
        ))
    }
}
fn hit(s: &mut Sim, o: usize, i: usize, n: usize, basic: bool) -> bool {
    let before = hp(s, i);
    if before == 0 {
        return false;
    }
    s.checked_deal_damage(
        o,
        i,
        n,
        0,
        if basic {
            AttackTypeV1::BaseAttack
        } else {
            AttackTypeV1::Skill
        },
    );
    let after = hp(s, i);
    log(s, o, format_args!("hit v={i} raw={n} hp={before}->{after}"));
    after < before
}
fn protect(s: &mut Sim, o: usize) {
    let mut b = BuffV1::timed(GUARD, 2);
    b.cc_immune = true;
    s.entity_remove_buff(o, GUARD);
    s.add_buff(o, &b)
}
fn shelter(s: &mut Sim, v: usize, t: usize) {
    let mut b = BuffV1::timed("mlbb_barats_sheltered", t);
    b.damaged_reduce = 100;
    s.entity_remove_buff(v, b.name());
    s.add_buff(v, &b)
}
fn lock(s: &mut Sim, o:usize,i: usize, t: u64) {
    for k in [CcKindV1::BlockAttack, CcKindV1::BlockSkill, CcKindV1::Bind] {
        s.checked_apply_cc(o, i, &CcV1::of_kind(k, t))
    }
}
fn refund_ticks(cycle: usize, remaining: usize) -> usize {
    remaining.min(cycle / 2)
}
fn miss(s: &mut Sim, o: usize) {
    s.entity_remove_buff(o, GUARD);
    if let Some(cd) = s.get_entity(o).and_then(|e| e.cooldown(SkillSlotV1::Ult)) {
        let t = refund_ticks(cd.cooltime, cd.remaining);
        if t > 0 {
            s.entity_reduce_cooldown(o, SkillSlotV1::Ult, t);
        }
        log(
            s,
            o,
            format_args!("miss refund={t} left={}", cd.remaining - t),
        )
    }
}
#[derive(Clone, Copy, Debug)]
enum Ult {
    Rush {
        start: usize,
        d: Dir,
    },
    Hold {
        t: usize,
        v: usize,
        at: Point,
        d: Dir,
    },
    Spit {
        t: usize,
        v: usize,
        d: Dir,
    },
}
fn aim_spit(s: &Sim, team: usize, v: usize, p: Point, d: Dir, g: &crate::Grid) -> Dir {
    let enemies = foes(s, team);
    let mut best = (0., d);
    for f in enemies
        .iter()
        .filter(|f| f.kind == Kind::Champion && f.id != v && dist(f.p, p) < 60000.)
    {
        let a = dir(p, f.p);
        if matches!(sweep(g, p, a, 48000., &enemies, Some(v)).1, Stop::Body(_)) {
            return a;
        }
    }
    for angle in [0f64, 30., -30., 60., -60., 90., -90., 135., -135., 180.] {
        let (y, x) = angle.to_radians().sin_cos();
        let a = (x * d.0 - y * d.1, y * d.0 + x * d.1);
        let (q, st) = line(g, p, a, 48000.);
        if st == Stop::Wall {
            return a;
        }
        if st == Stop::Edge {
            continue;
        }
        let mut score = 0.;
        for j in 0..s.champion_count() {
            if let Some(e) = s.get_entity(s.champion_id_at(j)) {
                if e.team() == team && e.is_alive() && dist(p, e.pos()) < 105000. {
                    score += (dist(p, e.pos()) - dist(q, e.pos())) / 1000.
                }
            }
        }
        for j in 0..s.tower_count() {
            if let Some(e) = s.get_entity(s.tower_id_at(j)) {
                if e.team() != team && e.is_alive() && dist(q, e.pos()) < 90000. {
                    score -= 100.;
                }
            }
        }
        if score > best.0 {
            best = (score, a)
        }
    }
    best.1
}
fn welcome(s: &mut Sim, o: usize, u: Ult, state: &mut State) -> Option<Ult> {
    let now = s.tick();
    let (p, team, a, h) = s
        .get_entity(o)
        .map(|e| (e.pos(), e.team(), e.stat().attack, e.hp().1))?;
    match u {
        Ult::Rush { start, d } => {
            let n = now - start;
            if s.get_entity(o).is_none_or(|e| !e.is_targetable()) {
                miss(s, o);
                return None;
            }
            if n < WIND {
                if n % 2 == 0 {
                    protect(s, o)
                }
                return Some(u);
            }
            if n == 18 {
                state.body.pose(now, d, "rush", 12)
            }
            let g = terrain(s);
            let fs = foes(s, team);
            let (q, st) = sweep(&g, p, d, 5000., &fs, None);
            if q != p {
                s.entity_set_pos(o, q.0, q.1);
            }
            if let Stop::Body(v) = st {
                fx(s, o, 14, q, d);
                sound(s, o, 9);
                let blocked = immune(s, v);
                packet(s, o, v, 40 + 35 * a / 100 + h / 100, false, Phase::Bite);
                if blocked {
                    miss(s, o);
                    return None;
                }
                if hp(s, v) == 0 || hp(s, o) == 0 {
                    s.entity_remove_buff(o, GUARD);
                    return None;
                }
                let at = s.get_entity(v)?.pos();
                state.anchor = q;
                if !s.checked_entity_banish(o, v, 2, "", "") {
                    log(s, o, "banish rejected");
                    s.entity_remove_buff(o, GUARD);
                    return None;
                }
                log(s, o, format_args!("bite v={v} at={at:?}"));
                protect(s, o);
                state.fill(s, o);
                state.body.pose(now, d, "swallow", 18);
                fx(s, o, 15, q, d);
                return Some(Ult::Hold { t: now, v, at, d });
            }
            if st != Stop::Free || n >= WIND + 11 {
                miss(s, o);
                return None;
            }
            if n % 2 == 0 {
                protect(s, o)
            }
            Some(u)
        }
        Ult::Hold { t, v, at, mut d } => {
            let n = now - t;
            if immune(s, v)
                || s.get_entity(v)
                    .is_none_or(|e| !e.is_alive() || e.team() == team)
                || s.get_entity(o).is_none_or(|e| !e.is_targetable())
            {
                s.entity_remove_buff(o, GUARD);
                return None;
            }
            if p != state.anchor {
                s.entity_set_pos(o, state.anchor.0, state.anchor.1);
            }
            if n == 18 {
                state.body.pose(now, d, "hold", 48);
                fx(s, o, 16, p, d)
            }
            if n == 48 {
                d = aim_spit(s, team, v, at, d, &terrain(s));
                state.body.left = d.0 < 0.;
                fx(s, o, 17, ray(at, d, 24000.), d);
                log(s, o, format_args!("aim={d:?}"))
            }
            if n == 66 {
                state.body.pose(now, d, "spit", 22)
            }
            if n < HOLD {
                shelter(s, v, 2.min(HOLD - n));
                if !s.checked_entity_banish(o, v, 2.min(HOLD - n), "", "") {
                    log(s, o, "renewal rejected");
                    s.entity_remove_buff(o, GUARD);
                    return None;
                }
                if n % 2 == 0 {
                    protect(s, o)
                }
                if n % 12 == 0 {
                    log(
                        s,
                        o,
                        format_args!(
                            "hold {n} v={v} state={:?}",
                            s.get_entity(v)
                                .map(|e| (e.pos(), e.is_targetable(), e.cc_count()))
                        ),
                    )
                }
                return Some(Ult::Hold { t, v, at, d });
            }
            s.entity_remove_buff(o, GUARD);
            s.entity_remove_buff(v, "mlbb_barats_sheltered");
            log(
                s,
                o,
                format_args!(
                    "release v={v} state={:?}",
                    s.get_entity(v)
                        .map(|e| (e.pos(), e.is_targetable(), e.cc_count()))
                ),
            );
            if immune(s, v) {
                return None;
            }
            fx(s, o, 18, at, d);
            sound(s, o, 10);
            lock(s,o, o, 8);
            Some(Ult::Spit { t: now, v, d })
        }
        Ult::Spit { t, v, d } => {
            let n = now - t;
            let target = s.get_entity(v)?;
            if !target.is_alive()
                || target.team() == team
                || !target.is_targetable()
                || immune(s, v)
            {
                log(s, o, "spit ended on invalid victim");
                return None;
            }
            let from = target.pos();
            let g = terrain(s);
            let fs = foes(s, team);
            let (q, stop) = sweep(&g, from, d, 6000., &fs, Some(v));
            if q != from {
                if !crate::yin::move_victim(s, v, q) { return None; }
            }
            if matches!(stop, Stop::Wall | Stop::Body(_)) {
                fx(s, o, 19, q, d);
                sound(s, o, 11);
                log(s, o, format_args!("crash v={v} p={q:?} cause={stop:?}"));
                for f in fs
                    .iter()
                    .filter(|f| f.id == v || stop == Stop::Body(f.id) || dist(q, f.p) <= 26000.)
                {
                    packet(
                        s,
                        o,
                        f.id,
                        65 + a * 55 / 100 + h * 3 / 100,
                        false,
                        Phase::Crash,
                    );
                    if !immune(s, f.id)
                        && matches!(f.kind, Kind::Champion | Kind::Minion | Kind::Summon)
                    {
                        s.checked_apply_cc(o, f.id, &CcV1::of_kind(CcKindV1::Stun, 60));
                        fx(s, f.id, 20, f.p, d)
                    }
                }
                return None;
            }
            if stop == Stop::Edge || n >= 8 {
                log(s, o, format_args!("open v={v} at={q:?}"));
                return None;
            }
            lock(s,o, v, 1);
            Some(u)
        }
    }
}
#[derive(Default)]
struct State {
    ult: Option<Ult>,
    anchor: Point,
    big: Big,
    applied_defense: i32,
    oil: Option<Shot>,
    missile: Option<Shot>,
    body: Body,
}
#[derive(Default, Debug, Clone, Copy)]
struct Big {
    n: u8,
    until: usize,
}
impl Big {
    fn expire(&mut self, t: usize) {
        if t >= self.until {
            self.n = 0
        }
    }
    fn earn(&mut self, t: usize, n: u8) {
        self.expire(t);
        if n != 0 {
            self.n = self.n.saturating_add(n).min(10);
            // A later confirmation of an earlier hit cannot shorten the window.
            self.until = self.until.max(t + 720);
        }
    }
    fn size(self) -> usize {
        self.n.min(10) as usize
    }
    fn refresh_trample(&mut self, impact: usize) {
        if self.n == 10 && impact < self.until {
            self.until = self.until.max(impact + 720);
        }
    }
}
// The host has one ultimate unlock rather than three manually learned ranks.
// Spread MLBB's 6/8/10 rank values across the remaining TFM2 levels.
fn defense_step(level: usize, unlocked: bool) -> i32 {
    match (unlocked, level) {
        (false, _) | (_, 0..=4) => 4,
        (_, 5..=7) => 6,
        (_, 8..=10) => 8,
        _ => 10,
    }
}
fn stacks(c: u8, m: u8) -> u8 {
    c.saturating_add(m).min(10)
}
fn eligible(k: Kind) -> bool {
    matches!(
        k,
        Kind::Minion | Kind::Champion | Kind::Epic | Kind::Jungle | Kind::Serpen | Kind::Summon
    )
}
fn mobile(k: Kind) -> bool {
    matches!(k, Kind::Minion | Kind::Champion | Kind::Summon)
}
fn stomp(a: usize, h: usize) -> usize {
    // One physical hit. Keep both fractional contributions until the final floor.
    (a * 1400 + h * 35) / 1000
}
fn meter(n: u8) -> String {
    format!("mlbb_barats_grow_{n}")
}
fn growth(n: u8, step: i32) -> BuffV1 {
    let mut b = BuffV1::named(&meter(n));
    b.defence = i32::from(n) * step;
    b.magic_resistance = b.defence;
    b.toughness = if n == 10 { 20 } else { 0 };
    b
}
fn slow(s: &mut Sim, i: usize, t: usize) {
    if immune(s, i) {
        return;
    }
    let name = "mlbb_barats_slow";
    if s.get_entity(i).is_some_and(|e| {
        (0..e.buff_count())
            .filter_map(|j| e.buff_at(j))
            .any(|b| b.name() == name && b.duration_tick >= t)
    }) {
        return;
    }
    let mut b = BuffV1::timed(name, t);
    b.move_speed_mult = -40;
    s.entity_remove_buff(i, name);
    s.add_buff(i, &b);
}
impl State {
    fn sync(&mut self, s: &mut Sim, o: usize, before: u8) {
        let n = self.big.n;
        if n == 0 && before == 0 {
            return;
        }
        let Some(e) = s.get_entity(o) else { return };
        let level = e.level();
        let unlocked = e
            .cooldown(SkillSlotV1::Ult)
            .map_or(level >= 5, |cd| cd.unlocked);
        let step = defense_step(level, unlocked);
        let value = i32::from(n) * step;
        if before == n && value == self.applied_defense {
            return;
        }
        if before > 0 {
            s.entity_remove_buff(o, &meter(before));
        }
        if n > 0 {
            s.add_buff(o, &growth(n, step));
        }
        self.applied_defense = value;
        if n == 10 && before < 10 {
            fx(s, o, 3, here(s, o), (1., 0.));
            sound(s, o, 4)
        }
        log(s, o, format_args!(
            "growth {before}->{n} until={} level={level} unlocked={unlocked} step={step} bonus={value}", self.big.until));
    }
    fn expire(&mut self, s: &mut Sim, o: usize) {
        let n = self.big.n;
        self.big.expire(s.tick());
        self.sync(s, o, n)
    }
    fn credit(&mut self, s: &mut Sim, o: usize, gain: u8) {
        if hp(s, o) == 0 {
            return;
        }
        let b = self.big.n;
        self.big.earn(s.tick(), gain);
        self.sync(s, o, b)
    }
    fn fill(&mut self, s: &mut Sim, o: usize) {
        self.credit(s, o, 10)
    }
    fn basic(&mut self, s: &mut Sim, o: usize, v: usize, a: usize, team: usize, p: Point) {
        let Some(f) = s.get_entity(v) else { return };
        let Some(k) = f.kind() else { return };
        let structured = matches!(k, Kind::Nexus | Kind::Tower);
        if !structured && !eligible(k) {
            return;
        }
        if !structured
            && (!f.is_targetable()
                || !s.is_visible(team, v)
                || dist(p, f.pos())
                    > 24000. + f.radius() as f64 + s.get_entity(o).map_or(0, |z| z.radius()) as f64)
        {
            return;
        }
        let full = self.big.n == 10 && !structured;
        let dmg = if full {
            stomp(a, s.get_entity(o).unwrap().hp().1)
        } else {
            a
        };
        let at = f.pos();
        let d = dir(p, at);
        self.body.basic(s.tick(), d, full);
        sound(s, o, 0);
        if !full {
            sound(s, o, 12)
        }
        fx(s, o, if full { 4 } else { 1 }, if full { p } else { at }, d);
        if full {
            packet(s, o, v, dmg, true, Phase::Trample)
        } else {
            hit(s, o, v, dmg, true);
        }
        if full {
            if mobile(k) {
                slow(s, v, 12)
            }
            sound(s, o, 5);
            for f in foes(s, team)
                .into_iter()
                .filter(|f| f.id != v && dist(p, f.p) <= 26000. + f.r)
            {
                packet(s, o, f.id, dmg, false, Phase::Trample);
                if mobile(f.kind) {
                    slow(s, f.id, 12)
                }
            }
        }
        log(s, o, format_args!("basic full={full} target={v} n={dmg}"));
    }
}
fn here(s: &Sim, o: usize) -> Point {
    s.get_entity(o).map_or((0, 0), |e| e.pos())
}
#[derive(Default)]
struct Body {
    drawn: Option<(&'static str, bool, usize)>,
    left: bool,
    last: Option<Point>,
    action: Option<(&'static str, usize)>,
    hurt: usize,
    attack: usize,
}
fn pose_name((name, left, size): (&str, bool, usize)) -> String {
    format!(
        "mlbb_barats_body_{size}{name}{}",
        if left { "l" } else { "r" }
    )
}
impl Body {
    fn pose(&mut self, t: usize, d: Dir, name: &'static str, length: usize) {
        if d.0.abs() > 0.01 {
            self.left = d.0 < 0.
        }
        self.action = Some((name, t + length));
    }
    fn basic(&mut self, t: usize, d: Dir, full: bool) {
        let tag = if full { "stomp" } else { "bite" };
        if self
            .action
            .is_none_or(|(name, end)| name != tag || end <= t)
            || self.left != (d.0 < 0.)
        {
            self.pose(t, d, if full { "stomprelease" } else { "biterelease" }, 16)
        }
    }
    fn clear(&mut self, s: &mut Sim, o: usize) {
        if let Some(k) = self.drawn.take() {
            s.entity_remove_buff(o, &pose_name(k));
        }
    }
    fn update(&mut self, s: &mut Sim, o: usize, big: Big) {
        let now = s.tick();
        let p = here(s, o);
        let prev = self.last.replace(p).unwrap_or(p);
        if self.action.is_some_and(|(_, end)| now >= end) {
            self.action = None
        }
        let cd = s
            .get_entity(o)
            .and_then(|e| e.cooldown(SkillSlotV1::Attack))
            .map_or(0, |c| c.remaining);
        if cd > self.attack && cd > 10 && self.action.is_none() {
            self.action = Some((if big.n == 10 { "stomp" } else { "bite" }, now + 26))
        }
        self.attack = cd;
        let moved = dist(p, prev) > 110.;
        let tag = if let Some((name, _)) = self.action {
            name
        } else if now < self.hurt {
            "hit"
        } else if moved {
            if p.0.abs_diff(prev.0) > 100 {
                self.left = p.0 < prev.0
            }
            "run"
        } else {
            "idle"
        };
        let size = if self.drawn.is_some_and(|(name, _, _)| name == tag) && self.action.is_some() {
            self.drawn.unwrap().2
        } else {
            big.size()
        };
        let draw = (tag, self.left, size);
        if self.drawn == Some(draw) {
            return;
        }
        self.clear(s, o);
        s.add_buff(o, &BuffV1::named(&pose_name(draw)));
        self.drawn = Some(draw);
    }
}
const SOUNDS: [&str; 13] = [
    "mlbb_barats_voice_basic",
    "mlbb_barats_voice_skill",
    "mlbb_barats_voice_skill2",
    "mlbb_barats_voice_ult",
    "mlbb_gusion_sfx_ult_recast",
    "mlbb_aldous_atk_hit",
    "mlbb_valir_blast",
    "mlbb_atlas_ejection",
    "mlbb_gusion_sfx_s2_recall",
    "mlbb_aldous_atk_hit",
    "mlbb_gusion_sfx_s1_throw",
    "mlbb_atlas_reunion",
    "mlbb_gusion_sfx_attack",
];
fn sound(s: &mut Sim, o: usize, id: usize) {
    if !crate::audio::voice_sim_is_audible(s) {
        return;
    }
    if id < 4 {
        crate::audio::play_voice(s, o, SOUNDS[id]);
    } else {
        crate::audio::play_throttled_sfx(s, o, SOUNDS[id], 4500 + id, &InputTargetV1::target(o));
    }
}
fn heading(d: Dir) -> i32 {
    ((d.1.atan2(d.0) * 4. / std::f64::consts::PI).round() as i32).rem_euclid(8)
}
fn fx(s: &mut Sim, o: usize, id: usize, p: Point, d: Dir) {
    let angle = if matches!(id, 5 | 6 | 8 | 9 | 11 | 12 | 13 | 17 | 18) {
        heading(d)
    } else {
        0
    };
    let aim = if matches!(id, 3 | 16 | 20) {
        InputTargetV1::target(o)
    } else {
        InputTargetV1::pos(p.0, p.1)
    };
    s.play_view_effect(&format!("mlbb_barats_fx_{id}_{angle}"), o, &aim, 0, 0, 0);
}
fn rocket(s: &mut Sim, o: usize, q: Shot, t: usize) {
    let p = missile(q, t);
    s.play_view_effect(
        &format!("mlbb_barats_fx_9_{}_{}", heading(q.d), (t - 6).min(8)),
        o,
        &InputTargetV1::pos(p.0, p.1),
        0,
        0,
        0,
    );
}
#[cfg(test)]
mod presentation {
    use super::*;
    #[test]
    fn eight_directions() {
        for i in 0..8 {
            let a = i as f64 * std::f64::consts::FRAC_PI_4;
            assert_eq!(heading((a.cos(), a.sin())), i)
        }
    }
    #[test]
    fn one_voice_slot_per_cast() {
        assert!(SOUNDS[..4].iter().all(|s| s.contains("voice")));
        assert!(SOUNDS[4..].iter().all(|s| !s.contains("voice")))
    }
}

#[derive(Clone, Copy)]
struct Shot {
    start: usize,
    p: Point,
    d: Dir,
    at: Point,
    n: u8,
}
fn cone(n: u8) -> (f64, f64) {
    (
        36000. + 800. * n as f64,
        (32. + n as f64).to_radians().tan(),
    )
}
fn coated(q: Shot, f: Foe) -> bool {
    let (r, tan) = cone(q.n);
    let (a, b) = project(q.p, q.d, f.p);
    a >= 0. && dist(q.p, f.p) <= r + f.r && b <= a * tan + f.r
}
fn teamwork(a: usize, h: usize, fire: bool, kind: Kind) -> usize {
    if !fire {
        return 20 + h * 3 / 100;
    }
    let n = 40 + a * 70 / 100;
    if matches!(kind, Kind::Jungle | Kind::Epic | Kind::Serpen) {
        n / 2
    } else {
        n
    }
}
impl State {
    fn oil_step(&mut self, s: &mut Sim, o: usize) {
        let Some(q) = self.oil else { return };
        let t = s.tick() - q.start;
        if t <= 8 && crate::hanzo::blocked(s, o, false) {
            self.oil = None;
            return;
        }
        if t == 5 {
            fx(s, o, 5, ray(q.p, q.d, 11000.), q.d)
        }
        if t == 23 {
            fx(s, o, 7, q.at, q.d)
        }
        if t >= 32 {
            self.oil = None
        }
        if t != 8 && t != 32 {
            return;
        }
        let fire = t == 32;
        fx(s, o, if fire { 8 } else { 6 }, q.at, q.d);
        if fire {
            sound(s, o, 6)
        }
        let Some(e) = s.get_entity(o) else { return };
        let (a, h, team) = (e.stat().attack, e.hp().1, e.team());
        for f in foes(s, team).into_iter().filter(|f| coated(q, *f)) {
            packet(
                s,
                o,
                f.id,
                teamwork(a, h, fire, f.kind),
                false,
                if fire { Phase::Fire } else { Phase::Oil },
            );
        }
        log(s, o, format_args!("oil fire={fire}"))
    }
}
#[cfg(test)]
mod oil_tests {
    use super::*;
    #[test]
    fn damage_by_target() {
        assert_eq!(teamwork(88, 910, false, Kind::Champion), 47);
        assert_eq!(teamwork(88, 910, true, Kind::Minion), 101);
        for k in [Kind::Epic, Kind::Serpen, Kind::Jungle] {
            assert_eq!(teamwork(88, 910, true, k), 50)
        }
    }
    #[test]
    fn angle_depth_and_recheck() {
        let mut q = Shot {
            start: 0,
            p: (100000, 100000),
            d: (1., 0.),
            at: (100000, 100000),
            n: 0,
        };
        let mut f = Foe {
            id: 1,
            p: (142000, 100000),
            r: 1000.,
            kind: Kind::Champion,
        };
        assert!(!coated(q, f));
        q.n = 10;
        assert!(coated(q, f));
        f.p = (95000, 100000);
        assert!(!coated(q, f));
        q.d = (-1., 0.);
        assert!(coated(q, f));
        f.p = (90000, 129000);
        assert!(!coated(q, f))
    }
}

#[cfg(test)]
mod growth_tests {
    use super::*;
    #[test]
    fn one_timer_and_no_respawn_credit() {
        let mut b = Big::default();
        b.earn(2, 6);
        b.earn(6, 6);
        assert_eq!(b.n, 10);
        b.earn(725, 1);
        b.expire(1444);
        assert_eq!(b.n, 10);
        b.earn(1445, 2);
        assert_eq!(b.n, 2);
        assert_eq!(Big::default().n, 0)
    }
    #[test]
    fn each_stack_grows_and_only_max_resists() {
        let mut b = Big::default();
        for i in 0..=10 {
            assert_eq!(b.size(), i);
            for step in [4, 6, 8, 10] {
                let g = growth(b.n, step);
                let v = i as i32 * step;
                assert_eq!((g.defence, g.magic_resistance), (v, v));
                assert_eq!(g.toughness, if i == 10 { 20 } else { 0 });
            }
            b.earn(i, 1)
        }
    }
    #[test]
    fn defense_follows_unlock_and_level_bands_while_stacks_persist() {
        let mut b = Big::default();
        b.earn(100, 7);
        for (level, unlocked, value) in [
            (1, false, 28),
            (4, false, 28),
            (5, false, 28),
            (5, true, 42),
            (7, true, 42),
            (8, true, 56),
            (10, true, 56),
            (11, true, 70),
            (12, true, 70),
        ] {
            assert_eq!(growth(b.n, defense_step(level, unlocked)).defence, value);
            assert_eq!(b.until, 820);
        }
    }
    #[test]
    fn per_enemy_per_stage_without_wave_caps() {
        assert_eq!(stacks(0, 5), 5);
        assert_eq!(stacks(4, 2), 6);
        assert_eq!(stacks(0, 0), 0);
        assert_eq!(stacks(255, 255), 10);
        let mut b = Big::default();
        b.earn(8, stacks(1, 4));
        assert_eq!(b.n, 5);
        b.earn(32, stacks(1, 4));
        assert_eq!((b.n, b.until), (10, 752));
        for k in [
            Kind::Champion,
            Kind::Epic,
            Kind::Jungle,
            Kind::Serpen,
            Kind::Minion,
            Kind::Summon,
        ] {
            assert!(eligible(k))
        }
        for k in [Kind::Tower, Kind::Nexus] {
            assert!(!eligible(k))
        }
    }
    #[test]
    fn trample_refreshes_only_a_live_full_stack_window() {
        let mut b = Big::default();
        b.earn(0, 9);
        b.refresh_trample(1);
        assert_eq!((b.n, b.until), (9, 720));
        b.earn(10, 1);
        b.refresh_trample(729);
        b.refresh_trample(729);
        assert_eq!((b.n, b.until), (10, 1449));
        b.refresh_trample(1449);
        b.expire(1449);
        assert_eq!(b.n, 0);
        b.refresh_trample(1450);
        assert_eq!(b.n, 0);
    }
    #[test]
    fn trample_is_one_total_ad_and_max_hp_hit() {
        assert_eq!(stomp(88, 910), 155);
        assert_eq!(stomp(104, 1358), 193);
        assert_eq!(stomp(132, 2142), 259);
        assert_eq!(stomp(100, 2000), 210);
    }
    #[test]
    fn independent_hit_times_and_no_timer_rewind() {
        let mut a = Big::default();
        let mut b = Big::default();
        a.earn(100, 4);
        a.earn(99, 1);
        b.earn(101, 10);
        assert_eq!(a.until, 820);
        a.expire(820);
        b.expire(820);
        assert_eq!((a.n, b.n), (0, 10));
    }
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
impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }
    fn on_spawn(&mut self, s: &mut Sim, _: usize, o: usize) {
        let k = crate::entity_key(s, o);
        let mut a = states();
        if let Some(old) = self.key.replace(k) {
            a.remove(&old);
        }
        let mut st = State::default();
        st.body.left = s.get_entity(o).is_some_and(|e| e.team() != 0);
        a.insert(k, st);
    }
    fn on_attack(&mut self, s: &mut Sim, _: usize, o: usize, id: usize, damage: &mut usize) {
        let k = crate::entity_key_ro(s, o);
        let v = crate::entity_key_ro(s, id);
        if let Some(r) = pending().get_mut(&k).and_then(|a| {
            a.iter_mut()
                .find(|p| p.target == v && p.net.is_none() && s.tick().saturating_sub(p.tick) <= 2)
        }) {
            if let Some(e) = s.get_entity(id) {
                r.landed = *damage > 0;
                r.net = Some(damage.saturating_sub(e.shield()));
                r.hp = e.hp().0;
            }
        }
    }
    fn on_damaged(&mut self, s: &mut Sim, _: usize, o: usize, _: usize, _: usize) {
        if let Some(st) = states().get_mut(&crate::entity_key_ro(s, o)) {
            if st.body.hurt <= s.tick() {
                st.body.hurt = s.tick() + 12;
            }
        }
    }
    fn on_dead(&mut self, s: &mut Sim, _: usize) {
        if let Some(k) = self.key.take() {
            pending().remove(&k);
            let old = states().remove(&k);
            if let Some(mut st) = old {
                st.body.clear(s, k.entity_id);
                s.entity_remove_buff(k.entity_id, &meter(st.big.n));
                s.entity_remove_buff(k.entity_id, GUARD);
            }
        }
    }
    fn on_update(&mut self, s: &mut Sim, _: u64, _: usize, o: usize) {
        let k = crate::entity_key_ro(s, o);
        if s.is_end() || hp(s, o) == 0 {
            pending().remove(&k);
            states().remove(&k);
            return;
        }
        let Some(mut a) = states().remove(&k) else {
            return;
        };
        settle(s, o, &mut a, k);
        a.expire(s, o);
        a.oil_step(s, o);
        a.missile_step(s, o);
        if let Some(u) = a.ult.take() {
            a.ult = welcome(s, o, u, &mut a)
        }
        if hp(s, o) > 0 {
            a.body.update(s, o, a.big);
            states().insert(k, a);
        } else {
            a.body.clear(s, o);
        }
    }
}
#[derive(Clone, Copy)]
struct Cast(u8);
impl StableEffectType for Cast {
    fn expected_damage(&self, s: &StatV1) -> (usize, usize) {
        (
            match self.0 {
                1 => {
                    teamwork(s.attack, s.hp, false, Kind::Champion)
                        + teamwork(s.attack, s.hp, true, Kind::Champion)
                }
                2 => 2 * (35 + s.attack * 35 / 100),
                3 => 40 + s.attack * 35 / 100 + s.hp / 100,
                _ => s.attack,
            },
            0,
        )
    }
    fn apply(&self, s: &mut Sim, _: u64, o: usize, aim: InputTargetV1) {
        let Some(e) = s.get_entity(o) else { return };
        if !e.is_alive() || !e.is_targetable() {
            return;
        }
        let p = e.pos();
        let a = e.stat().attack;
        let team = e.team();
        let target = aim.kind == InputTargetKindV1::Target.code();
        let q = if target {
            let Some(f) = s.get_entity(aim.target_id) else {
                if self.0 == 3 {
                    miss(s, o)
                }
                return;
            };
            if f.team() == team || !f.is_alive() {
                if self.0 == 3 {
                    miss(s, o)
                }
                return;
            }
            f.pos()
        } else {
            (aim.x, aim.y)
        };
        let d = if aim.kind == InputTargetKindV1::Dir.code() {
            unit(aim.dir_x as f64, aim.dir_y as f64)
        } else {
            dir(p, q)
        };
        let k = crate::entity_key_ro(s, o);
        if self.0 == 1 {
            let mut all = states();
            let Some(st) = all.get_mut(&k) else { return };
            if st.ult.is_some() || st.oil.is_some() {
                return;
            }
            let n = st.big.n;
            st.body.pose(s.tick(), d, "oil", 36);
            st.oil = Some(Shot {
                start: s.tick(),
                p,
                d,
                at: ray(p, d, cone(n).0 * 0.5),
                n,
            });
            drop(all);
            sound(s, o, 1);
        } else if self.0 == 2 {
            let mut all = states();
            let Some(st) = all.get_mut(&k) else { return };
            if st.ult.is_some() || st.missile.is_some() {
                return;
            }
            let reach = if aim.kind == InputTargetKindV1::Dir.code() {
                58000.
            } else {
                (dist(p, q) + if target { 8000. } else { 0. }).min(58000.)
            };
            st.body.pose(s.tick(), d, "launch", 26);
            st.missile = Some(Shot {
                start: s.tick(),
                p,
                d,
                at: ray(p, d, reach),
                n: 0,
            });
            drop(all);
            sound(s, o, 2);
        } else if self.0 == 3 {
            if let Some(state) = states().get_mut(&k) {
                if state.ult.is_some() {
                    return;
                }
                state.body.pose(s.tick(), d, "charge", 18);
                state.ult = Some(Ult::Rush { start: s.tick(), d });
            } else {
                return;
            }
            protect(s, o);
            fx(s, o, 13, ray(p, d, 30000.), d);
            sound(s, o, 3);
            log(s, o, "charge");
        } else if self.0 == 0 && target {
            let actor = states().remove(&k);
            if let Some(mut st) = actor {
                st.expire(s, o);
                if st.ult.is_none() {
                    st.basic(s, o, aim.target_id, a, team, p);
                }
                if hp(s, o) > 0 {
                    states().insert(k, st);
                }
            }
        }
    }
}
pub(crate) fn register(m: &mut StableMod) {
    m.add_player_input_ai(HoldAi);
    m.add_native_passive("mlbb_heroes:barats_stance", Passive::default());
    for (i, name) in ["basic", "skill", "skill2", "ult"].iter().enumerate() {
        m.scoped().add_native_effect(&format!("mlbb_heroes:barats_{name}"), Cast(i as u8));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn champ(id: usize, x: u64) -> Foe {
        Foe {
            id,
            p: (x, 16000),
            r: 4000.,
            kind: Kind::Champion,
        }
    }
    #[test]
    fn first_visible_champion_before_wall() {
        let g = crate::Grid::from_rows(&["...#.."]);
        let mut minion = champ(0, 22000);
        minion.kind = Kind::Minion;
        assert_eq!(
            sweep(
                &g,
                (16000, 16000),
                (1., 0.),
                110000.,
                &[minion, champ(2, 73000), champ(1, 53000)],
                None
            )
            .1,
            Stop::Body(1)
        );
        assert_eq!(
            sweep(
                &g,
                (16000, 16000),
                (1., 0.),
                110000.,
                &[champ(2, 120000)],
                None
            )
            .1,
            Stop::Wall
        )
    }
    #[test]
    fn no_crash_beyond_edge_or_on_open_spit() {
        let g = crate::Grid::from_rows(&["...."]);
        assert_eq!(
            sweep(
                &g,
                (16000, 16000),
                (1., 0.),
                48000.,
                &[champ(2, 19000)],
                Some(2)
            )
            .1,
            Stop::Free
        );
        assert_eq!(line(&g, (98000, 16000), (1., 0.), 48000.).1, Stop::Edge);
    }
    #[test]
    fn only_paid_time_refunded() {
        assert_eq!(refund_ticks(1560, 1530), 780);
        assert_eq!(refund_ticks(1248, 1218), 624);
        assert_eq!(refund_ticks(1560, 0), 0);
        assert_eq!(HOLD, 72);
    }
}

#[derive(Clone)]
struct HoldAi;
impl StablePlayerAi for HoldAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_barats_hold".into()
    }
    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name == "mlbb_barats"
    }
    fn think(&mut self, c: &mut StableAiContext<'_>, _base: Option<InputV1>) -> Option<InputV1> {
        let i = c.player_id();
        let s = c.sim()?;
        let e = s.get_player(i)?.champion()?;
        let k = crate::entity_key_ro(&s, e.id());
        let (current, n) = {
            let all = states();
            let st = all.get(&k)?;
            (st.ult, st.big.n)
        };
        if matches!(current, Some(Ult::Hold { .. })) {
            let p = e.pos();
            return Some(InputV1::move_to(p.0, p.1));
        }
        guard_order(&s, e.id(), _base?, n)
    }
}
fn strip(q: Shot, f: Foe) -> Option<f64> {
    let (back, side) = project(q.at, (-q.d.0, -q.d.1), f.p);
    let length = dist(q.p, q.at);
    (back >= -f.r && back <= 42000f64.min(length) + f.r && side <= 12000. + f.r)
        .then_some((length - back).clamp(0., 16000.))
}
fn missile(q: Shot, t: usize) -> Point {
    ray(
        q.p,
        q.d,
        dist(q.p, q.at) * t.saturating_sub(6).min(10) as f64 / 10.,
    )
}
impl State {
    fn missile_step(&mut self, s: &mut Sim, o: usize) {
        let Some(q) = self.missile else { return };
        let t = s.tick() - q.start;
        if t <= 6 && crate::hanzo::blocked(s, o, false) {
            self.missile = None;
            return;
        }
        if (6..16).contains(&t) {
            rocket(s, o, q, t)
        }
        if t == 16 {
            fx(s, o, 10, q.at, q.d);
            fx(s, o, 11, q.at, q.d);
            sound(s, o, 7)
        }
        if t >= 46 {
            self.missile = None
        }
        if t != 46 && t != 16 {
            return;
        }
        if t == 46 {
            fx(s, o, 12, q.at, q.d);
            sound(s, o, 8)
        }
        let Some(e) = s.get_entity(o) else { return };
        let (team, a) = (e.team(), e.stat().attack);
        let g = terrain(s);
        for f in foes(s, team) {
            let push = if t == 16 {
                if dist(q.at, f.p) > 16000. + f.r {
                    continue;
                }
                0.
            } else {
                let Some(n) = strip(q, f) else { continue };
                n
            };
            packet(
                s,
                o,
                f.id,
                35 + 35 * a / 100,
                false,
                if t == 16 {
                    Phase::Landing
                } else {
                    Phase::Exhaust
                },
            );
            if immune(s, f.id) || !mobile(f.kind) {
                continue;
            }
            if t == 16 {
                slow(s, f.id, 60);
                continue;
            }
            let d = (-q.d.0, -q.d.1);
            let to = line(&g, f.p, d, push).0;
            let speed = (dist(f.p, to) / 8.) as u64;
            if speed > 0 {
                let mut cc = CcV1::of_kind(CcKindV1::ForceMove, 8);
                cc.dx = (d.0 * 1000000.) as i64;
                cc.dy = (d.1 * 1000000.) as i64;
                cc.speed = speed;
                s.checked_apply_cc(o, f.id, &cc);
            }
        }
        log(s, o, format_args!("missiles stage={t}"))
    }
}
#[cfg(test)]
mod missile_tests {
    use super::*;
    #[test]
    fn return_strip_stops_at_caster() {
        for sign in [-1., 1.] {
            let p = (100000, 100000);
            let d = (sign, 0.);
            let q = Shot {
                start: 0,
                p,
                d,
                at: ray(p, d, 40000.),
                n: 0,
            };
            assert_eq!(missile(q, 6), p);
            assert_eq!(missile(q, 16), q.at);
            let mut f = Foe {
                id: 1,
                p: ray(p, d, 31000.),
                r: 3000.,
                kind: Kind::Champion,
            };
            assert_eq!(strip(q, f), Some(16000.));
            f.p = ray(p, d, 7000.);
            assert_eq!(strip(q, f), Some(7000.));
            f.p.1 += 19000;
            assert_eq!(strip(q, f), None);
        }
    }
    #[test]
    fn push_clips_to_wall() {
        let g = crate::Grid::from_rows(&[".#."]);
        let (q, st) = line(&g, (68000, 16000), (-1., 0.), 16000.);
        assert_eq!(st, Stop::Wall);
        assert_eq!(q.0, 64000)
    }
}
// Damage is queued by 0.8.0. A live before/after read around deal_damage
// usually sees identical HP. Skills need confirmed HP loss. A connected
// Trample can refresh through a shield, but can never grant a stack.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Phase {
    Oil,
    Fire,
    Landing,
    Exhaust,
    Trample,
    Bite,
    Crash,
}
#[derive(Clone, Copy)]
struct Receipt {
    tick: usize,
    phase: Phase,
    target: EntityKey,
    kind: Kind,
    hp: usize,
    net: Option<usize>,
    landed: bool,
}
static PENDING: LazyLock<Mutex<HashMap<EntityKey, Vec<Receipt>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
fn pending() -> MutexGuard<'static, HashMap<EntityKey, Vec<Receipt>>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}
fn packet(s: &mut Sim, o: usize, i: usize, n: usize, basic: bool, phase: Phase) {
    let Some(e) = s.get_entity(i) else { return };
    let Some(kind) = e.kind() else { return };
    if eligible(kind) && e.is_alive() {
        let r = Receipt {
            tick: s.tick(),
            phase,
            target: crate::entity_key_ro(s, i),
            kind,
            hp: e.hp().0,
            net: None,
            landed: false,
        };
        let k = crate::entity_key_ro(s, o);
        pending().entry(k).or_default().push(r);
    }
    hit(s, o, i, n, basic);
}
fn confirm(net: Option<usize>, before: usize, after: usize) -> bool {
    net.is_some_and(|v| v > 0) && before > after
}
fn settle(s: &mut Sim, o: usize, a: &mut State, k: EntityKey) {
    let now = s.tick();
    let Some(events) = pending().remove(&k) else {
        return;
    };
    let mut phases: Vec<(usize, Phase, u8, u8)> = vec![];
    let mut again = vec![];
    for r in events {
        let id = r.target.entity_id;
        let age = now.saturating_sub(r.tick);
        if age == 0 {
            again.push(r);
            continue;
        }
        let left = if s.get_entity(id).is_none() {
            0
        } else if crate::entity_key_ro(s, id) != r.target {
            continue;
        } else {
            hp(s, id)
        };
        if (r.phase == Phase::Trample && r.landed) || confirm(r.net, r.hp, left) {
            if phases
                .last()
                .is_none_or(|q| q.0 != r.tick || q.1 != r.phase)
            {
                phases.push((r.tick, r.phase, 0, 0))
            }
            let q = phases.last_mut().unwrap();
            if r.kind == Kind::Champion {
                q.2 = q.2.saturating_add(1)
            } else {
                q.3 = q.3.saturating_add(1)
            }
        } else if age < 3 && r.net != Some(0) {
            again.push(r)
        } else {
            log(
                s,
                o,
                format_args!(
                    "no credit {:?} v={id} net={:?} hp={}->{}",
                    r.phase, r.net, r.hp, left
                ),
            );
        }
    }
    if !again.is_empty() {
        pending().insert(k, again);
    }
    for (impact, phase, c, m) in phases {
        let before = a.big.n;
        if phase == Phase::Trample {
            a.big.refresh_trample(impact);
        } else {
            a.big.earn(impact, stacks(c, m));
        }
        a.sync(s, o, before);
        log(
            s,
            o,
            format_args!("settled {phase:?} c={c} m={m} stacks={}", a.big.n),
        );
    }
}
#[cfg(test)]
mod receipts {
    use super::*;
    #[test]
    fn requires_both_owner_and_hp_loss() {
        assert!(!confirm(None, 140, 80));
        assert!(!confirm(Some(0), 140, 80));
        assert!(!confirm(Some(52), 140, 140));
        assert!(confirm(Some(10), 6, 0));
    }
    #[test]
    fn refresh_starts_on_impact() {
        let mut b = Big::default();
        b.earn(10, 10);
        b.refresh_trample(242);
        assert_eq!(b.until, 962);
        b.expire(962);
        assert_eq!(b.n, 0)
    }
}
// Restrict only an existing ultimate order. Other combat, return-to-base,
// jungle and retreat decisions stay with the stock controller.
fn reserve(s: &Sim, team: usize, p: Point, goal: Point, k: usize) -> bool {
    (0..s.tower_count()).any(|j| {
        s.get_entity(s.tower_id_at(j)).is_some_and(|e| {
            e.team() != team
                && e.is_alive()
                && dist(e.pos(), goal) < 92000.
                && dist(e.pos(), goal) + 500. < dist(e.pos(), p)
        })
    }) && k < 2
}
fn guard_order(s: &Sim, o: usize, order: InputV1, stacks: u8) -> Option<InputV1> {
    if order.kind != InputKindV1::Ult.code()
        || order.target.kind != InputTargetKindV1::Target.code()
    {
        return None;
    }
    let e = s.get_entity(o)?;
    let from = e.pos();
    let team = e.team();
    let g = terrain(s);
    let enemies = foes(s, team);
    let mut best = None;
    let mut score = f64::NEG_INFINITY;
    for f in enemies
        .iter()
        .filter(|f| f.kind == Kind::Champion && dist(from, f.p) <= 60000.)
    {
        let d = dir(from, f.p);
        let (to, stop) = sweep(&g, from, d, 60000., &enemies, None);
        if stop != Stop::Body(f.id) || immune(s, f.id) {
            continue;
        }
        let friends = (0..s.champion_count())
            .filter_map(|i| s.get_entity(s.champion_id_at(i)))
            .filter(|a| {
                a.id() != o && a.team() == team && a.is_alive() && dist(a.pos(), to) < 85000.
            })
            .count();
        if reserve(s, team, from, to, friends) {
            continue;
        }
        let threat = enemies
            .iter()
            .filter(|n| n.kind == Kind::Champion && dist(n.p, to) < 80000.)
            .count();
        let (hp, max) = e.hp();
        if hp * 3 < max && threat > friends + 1 {
            continue;
        }
        let follow = enemies
            .iter()
            .any(|n| n.kind == Kind::Champion && n.id != f.id && dist(n.p, f.p) <= 48000.);
        let value = if follow { 45. } else { 0. }
            + if f.id == order.target.target_id {
                35.
            } else {
                0.
            }
            + friends as f64 * 8.
            - dist(from, to) / 2000.;
        if value > score {
            score = value;
            best = Some(f.id)
        }
    }
    if let Some(i) = best {
        return (i != order.target.target_id)
            .then(|| InputV1::action(InputKindV1::Ult, InputTargetV1::target(i)));
    }
    let f = enemies
        .iter()
        .filter(|f| f.kind == Kind::Champion)
        .min_by_key(|f| dist(from, f.p) as u64)?;
    let gap = dist(from, f.p);
    if stacks < 10
        && gap < 36000.
        && e.cooldown(SkillSlotV1::Skill)
            .is_some_and(|c| c.remaining == 0)
        && !crate::hanzo::blocked(s, o, false)
    {
        return Some(InputV1::action(
            InputKindV1::Skill,
            InputTargetV1::pos(f.p.0, f.p.1),
        ));
    }
    if gap <= 24000. + f.r {
        return Some(InputV1::action(
            InputKindV1::Attack,
            InputTargetV1::target(f.id),
        ));
    }
    if gap < 58000.
        && e.cooldown(SkillSlotV1::Skill2)
            .is_some_and(|c| c.remaining == 0)
        && !crate::hanzo::blocked(s, o, false)
    {
        return Some(InputV1::action(
            InputKindV1::Skill2,
            InputTargetV1::target(f.id),
        ));
    }
    None
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
