//! Novaria. Timers live in the simulation. Display effects never decide hits.
mod rules;
use crate::{audio, entity_key_ro, EntityKey};
use mod_api_stable::*;
use rules::*;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{LazyLock, Mutex, MutexGuard},
};
type Sim<'a> = StableSim<'a>;
type Kind = EntityKindV1;
const HERO: &str = "mlbb_novaria";
const STATS: StatV1 = StatV1 {
    hp: 720,
    attack: 80,
    defence: 18,
    magic_resistance: 22,
    move_speed: 1020,
    hp_regen: 6,
    magic_power: 60,
    stack: 0,
    crit_chance: 0,
};
const GROWTH: StatV1 = StatV1 {
    hp: 95,
    attack: 3,
    defence: 3,
    magic_resistance: 3,
    move_speed: 4,
    hp_regen: 0,
    magic_power: 8,
    stack: 0,
    crit_chance: 0,
};
const VOICES: [&str; 4] = [
    "mlbb_novaria_voice_basic",
    "mlbb_novaria_voice_skill",
    "mlbb_novaria_voice_skill2",
    "mlbb_novaria_voice_ult",
];
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_NOVARIA_TRACE").is_some());
macro_rules! trace{($s:expr,$o:expr,$($t:tt)*)=>{if *TRACE{crate::wlog(format!("[NOVARIA] view={} t={} o={} {}",$s.sim_origin().map_or(99,|a|a.kind),$s.tick(),$o,format_args!($($t)*)))}}}
fn line(s: &mut Sim, o: usize, n: usize) {
    if audio::voice_sim_is_audible(s) {
        let ok = audio::play_voice(s, o, VOICES[n]);
        trace!(s, o, "line={} accepted={ok}", n);
    }
}
fn visible(s: &Sim) -> bool {
    !matches!(
        s.sim_origin()
            .and_then(|a| SimOriginKindV1::from_code(a.kind)),
        Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::Tool)
    )
}
fn fx(s: &mut Sim, o: usize, name: &str, p: Point) {
    if visible(s) {
        s.play_view_effect(
            &format!("mlbb_novaria_{name}"),
            o,
            &InputTargetV1::pos(p.0, p.1),
            0,
            0,
            0,
        );
    }
}
fn immune(s: &Sim, i: usize) -> bool {
    s.get_entity(i).is_none_or(|e| {
        (0..e.buff_count())
            .filter_map(|k| e.buff_at(k))
            .any(|b| b.cc_immune)
    })
}
fn alive(s: &Sim, i: usize) -> bool {
    s.get_entity(i)
        .is_some_and(|e| e.is_alive() && e.hp().0 > 0)
}
fn has(s: &Sim, i: usize, name: &str) -> bool {
    s.get_entity(i).is_some_and(|e| {
        (0..e.buff_count())
            .filter_map(|k| e.buff_at(k))
            .any(|b| b.name() == name)
    })
}
fn replace(s: &mut Sim, i: usize, b: BuffV1) {
    s.entity_remove_buff(i, b.name());
    s.add_buff(i, &b);
}
fn change_speed(s: &mut Sim, i: usize, name: &str, amount: i32, dur: usize) {
    let mut b = BuffV1::timed(name, dur);
    b.move_speed_mult = amount;
    replace(s, i, b);
}
fn eligible(k: Option<Kind>) -> bool {
    matches!(
        k,
        Some(
            Kind::Champion | Kind::Minion | Kind::Jungle | Kind::Epic | Kind::Serpen | Kind::Summon
        )
    )
}
static STATES: LazyLock<Mutex<HashMap<EntityKey, State>>> = LazyLock::new(Default::default);
fn states() -> MutexGuard<'static, HashMap<EntityKey, State>> {
    STATES.lock().unwrap_or_else(|e| e.into_inner())
}
fn take(k: EntityKey) -> Option<State> {
    states().remove(&k)
}
fn commit(s: &Sim, k: EntityKey, a: State) {
    if !s.is_end() && alive(s, k.entity_id) {
        states().insert(k, a);
    }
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

fn here(s: &Sim, i: usize) -> Point {
    s.get_entity(i).map_or((0, 0), |e| e.pos())
}
fn clear(g: &crate::Grid, (a, b): Point) -> bool {
    let (x, y) = (a as f64, b as f64);
    [
        (0., 0.),
        (2200., 0.),
        (-2200., 0.),
        (0., 2200.),
        (0., -2200.),
    ]
    .into_iter()
    .all(|(dx, dy)| {
        g.on_map(x + dx, y + dy) && !g.beyond_edge(x + dx, y + dy) && !g.is_wall(x + dx, y + dy)
    })
}
fn hostile_tower(s: &Sim, team: usize, p: Point, r: f64) -> bool {
    (0..s.entity_count())
        .filter_map(|i| s.entity_at(i))
        .any(|e| {
            e.kind() == Some(Kind::Tower)
                && e.team() != team
                && e.is_alive()
                && dist(p, e.pos()) < r
        })
}
fn foes(s: &Sim, team: usize, p: Point, r: f64) -> Vec<usize> {
    (0..s.entity_count())
        .filter_map(|j| {
            let e = s.entity_at(j)?;
            (e.team() != team
                && eligible(e.kind())
                && e.is_alive()
                && e.is_targetable()
                && dist(p, e.pos()) <= r)
                .then(|| e.id())
        })
        .collect()
}
fn sfx(s: &mut Sim, o: usize, n: usize) {
    if audio::voice_sim_is_audible(s) {
        let names = [
            "bolt", "hit", "place", "collapse", "draw", "catch", "shatter", "impact", "wave",
            "ring",
        ];
        audio::play_throttled_sfx(
            s,
            o,
            &format!("mlbb_novaria_{}", names[n]),
            4800 + n,
            &InputTargetV1::target(o),
        );
    }
}
fn slow(s: &mut Sim, v: usize, n: i32, d: usize) {
    if immune(s, v) {
        return;
    }
    const ID: &str = "mlbb_novaria_slow";
    if let Some(e) = s.get_entity(v) {
        if (0..e.buff_count()).filter_map(|i| e.buff_at(i)).any(|b| {
            b.name() == ID
                && (b.move_speed_mult < -n || (b.move_speed_mult == -n && b.duration_tick >= d))
        }) {
            return;
        }
    }
    change_speed(s, v, ID, -n, d)
}
fn aura(s: &mut Sim, team: usize, p: Point) {
    for v in foes(s, team, p, 14000.) {
        slow(s, v, 20, 5)
    }
}
fn effect(s: &mut Sim, o: usize, id: usize, frame: usize, p: Point) {
    if visible(s) {
        fx(s, o, &format!("e{id}_{frame}"), p)
    }
}
fn travel(s: &mut Sim, o: usize, id: usize, d: Dir, frame: usize, p: Point) {
    if visible(s) {
        fx(s, o, &format!("d{id}_{}_{frame}", heading(d)), p)
    }
}
#[derive(Default)]
struct Body {
    action: Option<(&'static str, usize)>,
    drawn: String,
    left: bool,
    last: Option<Point>,
    attack: usize,
    hurt: usize,
    meter: Option<usize>,
}
impl Body {
    fn pose(&mut self, tag: &'static str, d: Dir, end: usize) {
        if d.0.abs() > 0.01 {
            self.left = d.0 < 0.
        }
        self.action = Some((tag, end))
    }
    fn meter(&mut self, s: &mut Sim, o: usize, n: Option<usize>) {
        if self.meter == n {
            return;
        }
        if let Some(m) = self.meter {
            s.entity_remove_buff(o, &format!("mlbb_novaria_meter_{m}"));
        }
        self.meter = n;
        if let Some(m) = n {
            s.add_buff(o, &BuffV1::named(&format!("mlbb_novaria_meter_{m}")))
        }
    }
    fn draw(&mut self, s: &mut Sim, o: usize, flight: bool, held: Option<usize>) {
        let t = s.tick();
        let p = here(s, o);
        let last = self.last.replace(p).unwrap_or(p);
        if self.action.is_some_and(|(_, end)| end <= t) {
            self.action = None
        }
        let cd = s
            .get_entity(o)
            .and_then(|e| e.cooldown(SkillSlotV1::Attack))
            .map_or(0, |c| c.remaining);
        if cd > self.attack && cd > 10 && self.action.is_none() {
            self.action = Some(("attack", t + 20))
        }
        self.attack = cd;
        let moving = dist(p, last) > 100.;
        let tag = if let Some((tag, _)) = self.action {
            tag
        } else if flight {
            "glide"
        } else if self.hurt > t {
            "hit"
        } else if moving {
            if p.0.abs_diff(last.0) > 100 {
                self.left = p.0 < last.0
            }
            if held.is_some() {
                "carry"
            } else {
                "run"
            }
        } else if held.is_some() {
            "held"
        } else {
            "idle"
        };
        let side = if self.left { "l" } else { "r" };
        let orb = if held.is_some() { "orb" } else { "" };
        let name = format!("mlbb_novaria_body_{tag}{orb}{side}");
        self.meter(s, o, held);
        if name == self.drawn && (t % 30 != 0 || has(s, o, &name)) {
            return;
        }
        if !self.drawn.is_empty() {
            s.entity_remove_buff(o, &self.drawn);
        }
        s.add_buff(o, &BuffV1::named(&name));
        self.drawn = name;
    }
}
#[derive(Clone, Copy)]
enum Ball {
    Draw { at: Point, path: usize },
    Held { caught: usize, path: usize },
    // Reserve a valid catch at commitment, even on the final tick of the window.
    Firing { path: usize },
}
impl Ball {
    fn held(self, t: usize) -> Option<usize> {
        match self {
            Self::Held { caught, path } if t >= caught && t < caught + 300 => Some(path),
            Self::Firing { path } => Some(path),
            _ => None,
        }
    }
}
#[derive(Clone, Copy)]
struct Shot {
    a: Point,
    d: Dir,
    path: usize,
    t: usize,
}
struct Bolt {
    at: Point,
    v: usize,
    ad: usize,
    t: usize,
}
struct Echo {
    a: Point,
    d: Dir,
    t: usize,
    hits: Vec<usize>,
}
struct Phase {
    start: usize,
    ground: Point,
    grid: crate::Grid,
}
#[derive(Default)]
struct State {
    body: Body,
    field: Option<(usize, Point)>,
    ball: Option<Ball>,
    phase: Option<Phase>,
    shot: Option<Shot>,
    bolt: Option<Bolt>,
    echo: Option<Echo>,
    rings: BTreeMap<usize, usize>,
    ready: usize,
    reconcile: Option<usize>,
    pending: Option<(usize, Cast, Point)>,
    busy: usize,
    history: BTreeMap<usize, (usize, Point, Dir)>,
    last_cast: [Option<usize>; 4],
}
impl State {
    fn held(&self, t: usize) -> Option<usize> {
        self.ball.and_then(|b| b.held(t))
    }
    fn draw(&mut self, s: &mut Sim, o: usize) {
        let held = self.held(s.tick()).map(tier);
        self.body
            .draw(s, o, matches!(self.ball, Some(Ball::Draw { .. })), held)
    }
    fn tick_basic(&mut self, s: &mut Sim, o: usize) {
        let Some(mut b) = self.bolt.take() else {
            return;
        };
        let t = s.tick();
        let Some(u) = s.get_entity(b.v) else { return };
        if !u.is_alive() || !u.is_targetable() || t > b.t + 30 {
            return;
        }
        let q = u.pos();
        let d = dir(b.at, q);
        if !s.get_entity(o).is_some_and(|me| me.team() != u.team()) {
            return;
        }
        if t > b.t && dist(b.at, q) <= 6000. {
            let before = u.hp().0;
            s.checked_deal_damage(o, b.v, b.ad, 0, AttackTypeV1::BaseAttack);
            fx(s, o, "hit", q);
            sfx(s, o, 1);
            trace!(s, o, "bolt hit={} hp_before={before}", b.v);
        } else {
            if t > b.t {
                b.at = ray(b.at, d, 6000.)
            }
            travel(s, o, 1, d, (t - b.t) % 8, b.at);
            self.bolt = Some(b)
        }
    }
    fn meteor(&mut self, s: &mut Sim, o: usize) {
        let Some((start, p)) = self.field else { return };
        let t = s.tick();
        let age = t - start;
        let Some(me) = s.get_entity(o) else { return };
        let (team, l, ap) = (me.team(), me.level(), me.stat().magic_power);
        if age < 120 {
            if age % 40 == 0 {
                fx(s, o, "field", p)
            }
            if age % 30 == 0 {
                fx(s, o, "core", p)
            }
            if age % 3 == 0 {
                aura(s, team, p)
            }
        }
        let n = age / 20;
        if age != 120 && !PULSES.contains(&(age + 10)) {
            return;
        }
        if age == 120 {
            self.field = None;
            fx(s, o, "collapse", p);
            sfx(s, o, 3)
        } else {
            fx(s, o, "pulse", p)
        }
        let vs = foes(s, team, p, 22000.);
        trace!(s, o, "meteor tick={} count={}", age + 10, vs.len());
        for v in vs {
            let Some(u) = s.get_entity(v) else { continue };
            let raw = if age == 120 {
                collapse(l, ap, u.hp().1, u.is_champion())
            } else {
                pulse(l, ap)
            };
            slow(
                s,
                v,
                20 + 6 * n.min(5) as i32,
                if age == 120 { 45 } else { 21 },
            );
            s.checked_deal_damage(o, v, 0, raw, AttackTypeV1::Skill);
        }
    }
    fn rings(&mut self, s: &mut Sim, o: usize) {
        let t = s.tick();
        let team = s.get_entity(o).map_or(0, |x| x.team());
        self.rings.retain(|&v, end| {
            if !alive(s, v) {
                s.entity_remove_buff(v, "mlbb_novaria_ring");
                return false;
            }
            let p = here(s, v);
            let seen = s.is_visible(team, v);
            if t >= *end {
                if seen {
                    fx(s, o, "fade", p)
                }
                trace!(
                    s,
                    o,
                    "ring end v={v} r={:?}",
                    s.get_entity(v).map(|e| e.radius())
                );
                return false;
            }
            if !has(s, v, "mlbb_novaria_ring") {
                return false;
            }
            if seen {
                effect(s, o, 19, ((t + 300 - *end) % 40) * 9 / 40, p)
            }
            if t + 299 == *end || t + 240 == *end {
                trace!(
                    s,
                    o,
                    "ring verify v={v} seen={seen} r={:?}",
                    s.get_entity(v).map(|e| e.radius())
                )
            }
            true
        });
    }
    fn echo(&mut self, s: &mut Sim, o: usize) {
        let Some(w) = self.echo.as_mut() else { return };
        let age = s.tick() - w.t;
        let Some(me) = s.get_entity(o) else { return };
        let team = me.team();
        if age < 20 {
            travel(s, o, 18, w.d, age, ray(w.a, w.d, 7250. * age as f64))
        }
        if age == 0 {
            return;
        }
        let mut contact = false;
        for i in 0..s.champion_count() {
            let v = s.champion_id_at(i);
            let Some(u) = s.get_entity(v) else { continue };
            if u.team() == team
                || !u.is_targetable()
                || !u.is_alive()
                || w.hits.contains(&v)
                || !wave(w.a, w.d, age, u.pos(), u.radius() as f64)
            {
                continue;
            }
            let r = u.radius();
            let seen = s.is_visible(team, v);
            w.hits.push(v);
            // ABI 13 returned an unchanged radius at +150%. Avoid an unmeasured
            // effect on allied collisions. Only our own sweep consumes this marker.
            let b = BuffV1::timed("mlbb_novaria_ring", 300);
            replace(s, v, b);
            slow(s, v, 50, 45);
            self.rings.insert(v, s.tick() + 300);
            trace!(
                s,
                o,
                "echo hit={v} age={age} radius={r}->{:?} visibility={seen}->{}",
                s.get_entity(v).map(|x| x.radius()),
                s.is_visible(team, v)
            );
            if w.hits.len() == 1 {
                contact = true
            }
        }
        if contact {
            sfx(s, o, 9)
        }
        if age >= 20 {
            self.echo = None
        }
    }
    fn move_phase(&mut self, s: &mut Sim, o: usize) {
        let Some(ph) = self.phase.as_mut() else {
            return;
        };
        let t = s.tick();
        let age = t - ph.start;
        let p = here(s, o);
        if clear(&ph.grid, p) {
            ph.ground = p
        }
        if age >= 120 {
            s.entity_remove_buff(o, "mlbb_novaria_phase");
            if !clear(&ph.grid, p) && clear(&ph.grid, ph.ground) {
                s.entity_set_pos(o, ph.ground.0, ph.ground.1);
                trace!(s, o, "wall exit {:?}", ph.ground)
            }
            self.phase = None;
        } else {
            let mut b = BuffV1::timed("mlbb_novaria_phase", 2);
            b.ignore_wall = !blocked(s, o, true);
            b.move_speed_mult = haste(age);
            replace(s, o, b);
            if matches!(self.ball, Some(Ball::Draw { .. })) {
                effect(s, o, 12, (age % 24) * 9 / 24, p)
            }
        }
    }
    fn recall(&mut self, s: &mut Sim, o: usize, team: usize) {
        let t = s.tick();
        let p = here(s, o);
        if self.reconcile.is_some_and(|at| t >= at) {
            if let Some(cd) = s
                .get_entity(o)
                .and_then(|u| u.cooldown(SkillSlotV1::Skill2))
            {
                let remain = self.ready.saturating_sub(t);
                if cd.remaining > remain {
                    s.entity_reduce_cooldown(o, SkillSlotV1::Skill2, cd.remaining - remain);
                }
                trace!(s, o, "s2 cooldown host={} desired={remain}", cd.remaining);
            }
            self.reconcile = None
        }
        match self.ball {
            Some(Ball::Draw { at, path }) => {
                let target = ray(p, (if self.body.left { -1. } else { 1. }, 0.), 14000.);
                let d = dir(at, target);
                let len = dist(at, target);
                let step = len.min(3000.);
                let next = ray(at, d, step);
                let path = path + step.round() as usize;
                aura(s, team, next);
                if len <= 3000. {
                    self.ball = Some(Ball::Held { caught: t, path });
                    self.body.pose("catch", (0., 0.), t + 8);
                    s.entity_reduce_cooldown(o, SkillSlotV1::Skill2, usize::MAX);
                    sfx(s, o, 5);
                    trace!(
                        s,
                        o,
                        "catch path={path} tier={} ready={}",
                        tier(path),
                        self.ready
                    );
                } else {
                    self.ball = Some(Ball::Draw { at: next, path });
                    effect(s, o, 10, (t % 24) * 9 / 24, next);
                    travel(s, o, 11, d, t % 10, next)
                }
            }
            Some(Ball::Held { caught, .. }) if t >= caught + 300 => {
                self.ball = None;
                trace!(s, o, "hold expired");
            }
            Some(Ball::Held { .. } | Ball::Firing { .. }) => {
                if t % 3 == 0 {
                    aura(s, team, p)
                }
            }
            None => {}
        }
    }
    fn shatter(&mut self, s: &mut Sim, o: usize) {
        let Some(b) = self.shot else { return };
        let Some(me) = s.get_entity(o) else { return };
        let (team, l, ap) = (me.team(), me.level(), me.stat().magic_power);
        let age = s.tick() - b.t;
        if age == 0 {
            travel(s, o, 15, b.d, 0, b.a);
            return;
        }
        let start = ray(b.a, b.d, 6000. * (age - 1) as f64);
        let mut candidates = Vec::new();
        for i in 0..s.champion_count() {
            let v = s.champion_id_at(i);
            let Some(u) = s.get_entity(v) else { continue };
            if u.team() == team || !u.is_alive() || !u.is_targetable() {
                continue;
            }
            let marked = self.rings.get(&v).is_some_and(|&until| s.tick() < until)
                && has(s, v, "mlbb_novaria_ring");
            let r = effective_radius(u.radius(), marked);
            if let Some(at) = entry(start, b.d, 6000., u.pos(), 3500. + r) {
                candidates.push((at, v, marked))
            }
        }
        if let Some((at, first, marked)) = candidates
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        {
            let path = b.path + 6000 * (age - 1) + at.round() as usize;
            let q = ray(start, b.d, at);
            self.shot = None;
            fx(s, o, "impact", q);
            fx(s, o, "splash", q);
            sfx(s, o, 7);
            trace!(
                s,
                o,
                "shatter first={first} marked={marked} path={path} tier={} age={age}",
                tier(path)
            );
            let center = here(s, first);
            for i in 0..s.champion_count() {
                let v = s.champion_id_at(i);
                let Some(u) = s.get_entity(v) else { continue };
                if u.team() == team
                    || !u.is_targetable()
                    || !u.is_alive()
                    || dist(u.pos(), center) > 22000.
                {
                    continue;
                }
                let raw = shatter(l, ap, u.hp().1, path);
                trace!(s, o, "shatter v={v} raw={raw}");
                s.checked_deal_damage(o, v, 0, raw, AttackTypeV1::Skill);
            }
        } else if age >= 22 {
            self.shot = None;
            trace!(s, o, "shatter miss")
        } else {
            travel(s, o, 15, b.d, age % 10, ray(b.a, b.d, 6000. * age as f64))
        }
    }
    fn release(&mut self, s: &mut Sim, o: usize, cast: Cast, q: Point) {
        let t = s.tick();
        let p = here(s, o);
        let d = dir(p, q);
        trace!(s, o, "release {} at={p:?} target={q:?}", cast.name());
        match cast {
            Cast::Meteor => {
                let pos = ray(p, d, dist(p, q).min(72000.));
                self.field = Some((t, pos));
                fx(s, o, "arrival", pos);
                line(s, o, 1);
                sfx(s, o, 2)
            }
            Cast::Recall if self.held(t).is_some() => {
                let path = self.held(t).unwrap();
                self.ball = None;
                let at = ray(
                    p,
                    (if self.body.left { -1. } else { 1. }, 0.),
                    16000_f64.min(p.0.abs_diff(q.0) as f64),
                );
                self.shot = Some(Shot {
                    a: at,
                    d: dir(at, q),
                    t,
                    path,
                });
                self.body.pose("release", d, t + 10);
                sfx(s, o, 6);
            }
            Cast::Recall if self.ball.is_none() && self.phase.is_none() => {
                let grid = terrain(s);
                let at = (32..=80)
                    .rev()
                    .map(|i| ray(p, d, i as f64 * 1000.))
                    .find(|&(x, y)| {
                        grid.on_map(x as f64, y as f64) && !grid.beyond_edge(x as f64, y as f64)
                    })
                    .unwrap_or_else(|| ray(p, (-d.0, -d.1), 45000.));
                self.ball = Some(Ball::Draw { at, path: 0 });
                self.phase = Some(Phase {
                    start: t,
                    ground: p,
                    grid,
                });
                fx(s, o, "spawn", at);
                line(s, o, 2);
                sfx(s, o, 4);
            }
            Cast::Echo => {
                self.echo = Some(Echo {
                    a: p,
                    d,
                    t,
                    hits: vec![],
                });
                line(s, o, 3);
                sfx(s, o, 8)
            }
            _ => {}
        }
    }
    fn step(&mut self, s: &mut Sim, o: usize) {
        let t = s.tick();
        let Some(me) = s.get_entity(o) else { return };
        let team = me.team();
        if t % 5 == 0 {
            for j in 0..s.champion_count() {
                let v = s.champion_id_at(j);
                if !s.is_visible(team, v) || !alive(s, v) {
                    self.history.remove(&v);
                    continue;
                }
                let q = here(s, v);
                let vel = self.history.get(&v).filter(|(n, ..)| t == n + 5).map_or(
                    (0., 0.),
                    |(_, old, _)| {
                        let speed = (dist(*old, q) / 5.).min(1600.);
                        let d = dir(*old, q);
                        (speed * d.0, speed * d.1)
                    },
                );
                self.history.insert(v, (t, q, vel));
            }
        }
        if let Some((due, cast, q)) = self.pending {
            if blocked(s, o, false) {
                self.pending = None;
                if matches!(self.ball, Some(Ball::Firing { .. })) {
                    self.ball = None
                }
                self.body.action = None;
                self.busy = t;
                trace!(s, o, "interrupted {}", cast.name());
            } else if t >= due {
                self.pending = None;
                self.release(s, o, cast, q)
            }
        }
        self.move_phase(s, o);
        self.recall(s, o, team);
        self.shatter(s, o);
        self.tick_basic(s, o);
        self.meteor(s, o);
        self.echo(s, o);
        self.rings(s, o);
        self.draw(s, o);
    }
}
#[derive(Default)]
struct Passive {
    key: Option<EntityKey>,
    hurt: Option<usize>,
}
impl StablePassive for Passive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }
    fn on_spawn(&mut self, s: &mut Sim, _: usize, o: usize) {
        let k = crate::entity_key(s, o);
        if let Some(prev) = self.key.replace(k) {
            states().remove(&prev);
        }
        self.hurt = None;
        let mut a = State::default();
        a.body.left = s.get_entity(o).is_some_and(|u| u.team() == 1);
        a.draw(s, o);
        states().insert(k, a);
        trace!(
            s,
            o,
            "spawn {:?}",
            s.get_entity(o).map(|e| (e.team(), e.hp(), e.radius()))
        );
    }
    fn on_dead(&mut self, s: &mut Sim, _: usize) {
        if let Some(k) = self.key.take() {
            if let Some(mut a) = take(k) {
                let o = k.entity_id;
                a.body.meter(s, o, None);
                s.entity_remove_buff(o, &a.body.drawn);
                s.entity_remove_buff(o, "mlbb_novaria_phase");
                for &v in a.rings.keys() {
                    s.entity_remove_buff(v, "mlbb_novaria_ring");
                }
                trace!(s, o, "dead")
            }
        }
    }
    fn on_damaged(&mut self, s: &mut Sim, _: usize, _: usize, _: usize, d: usize) {
        if d > 0 {
            self.hurt = Some(s.tick())
        }
    }
    fn on_update(&mut self, s: &mut Sim, _: u64, _: usize, o: usize) {
        let k = entity_key_ro(s, o);
        if let Some(mut a) = take(k) {
            if alive(s, o) && !s.is_end() {
                if let Some(t) = self.hurt.take() {
                    if a.body.hurt <= t {
                        a.body.hurt = t + 10
                    }
                }
                a.step(s, o);
                commit(s, k, a)
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Cast {
    Basic,
    Meteor,
    Recall,
    Echo,
}
impl Cast {
    fn name(self) -> &'static str {
        ["attack", "skill", "skill2", "ult"][self as usize]
    }
    fn target(self) -> CastingTargetV1 {
        [
            CastingTargetV1::Enemy,
            CastingTargetV1::EnemyWithoutTower,
            CastingTargetV1::EnemyWithoutTower,
            CastingTargetV1::EnemyChampion,
        ][self as usize]
    }
}
impl StableEffectType for Cast {
    fn expected_damage(&self, c: &StatV1) -> (usize, usize) {
        match self {
            Self::Basic => (c.attack, 0),
            Self::Meteor => (
                0,
                pulse(1, c.magic_power) * 6 + collapse(1, c.magic_power, 0, true),
            ),
            Self::Recall => (0, shatter(1, c.magic_power, 0, 80000)),
            Self::Echo => (0, 0),
        }
    }
    fn apply(&self, s: &mut Sim, _: u64, o: usize, input: InputTargetV1) {
        if !alive(s, o) || blocked(s, o, false) {
            return;
        }
        let t = s.tick();
        let p = here(s, o);
        let q = if input.kind == InputTargetKindV1::Target.code() {
            here(s, input.target_id)
        } else {
            (input.x, input.y)
        };
        let d = dir(p, q);
        let k = entity_key_ro(s, o);
        let Some(mut a) = take(k) else { return };
        let n = *self as usize;
        if a.last_cast[n].is_some_and(|i| t <= i + 5) || a.pending.is_some() {
            commit(s, k, a);
            return;
        }
        if *self == Self::Basic {
            if let (Some(me), Some(v)) = (s.get_entity(o), s.get_entity(input.target_id)) {
                if input.kind == InputTargetKindV1::Target.code()
                    && v.is_targetable()
                    && v.is_alive()
                    && v.team() != me.team()
                {
                    a.body.pose("flick", d, t + 12);
                    a.bolt = Some(Bolt {
                        at: ray(p, (if a.body.left { -1. } else { 1. }, 0.), 15000.),
                        v: v.id(),
                        ad: me.stat().attack,
                        t,
                    });
                    line(s, o, 0);
                    sfx(s, o, 0)
                }
            }
        } else {
            let recast = *self == Self::Recall && a.held(t).is_some();
            if *self == Self::Recall {
                if !recast && (a.ready > t || a.ball.is_some()) {
                    a.reconcile = Some(t + 1);
                    commit(s, k, a);
                    return;
                }
                if recast {
                    a.reconcile = Some(t + 1);
                    if let Some(path) = a.held(t) {
                        a.ball = Some(Ball::Firing { path });
                    }
                } else {
                    let cd = s
                        .get_entity(o)
                        .and_then(|e| e.cooldown(SkillSlotV1::Skill2))
                        .map_or(540, |c| {
                            if c.remaining > 0 {
                                c.remaining
                            } else {
                                c.cooltime
                            }
                        });
                    a.ready = t + cd;
                }
            }
            let (tag, windup, dur) = match self {
                Self::Meteor => ("skill", 10, 20),
                Self::Echo => ("ult", 10, 24),
                _ if recast => ("fire", 8, 18),
                _ => ("skill2", 4, 14),
            };
            a.busy = t + dur - 1;
            a.body.pose(tag, d, a.busy);
            a.pending = Some((t + windup - 1, *self, q));
            trace!(s, o, "commit {tag} due={}", t + windup - 1);
        }
        a.last_cast[n] = Some(t);
        a.draw(s, o);
        commit(s, k, a)
    }
}
impl StableAction for Cast {
    fn clone_box(&self) -> Box<dyn StableAction> {
        Box::new(*self)
    }
    fn action_name(&self) -> String {
        self.name().into()
    }
    fn duration(&self) -> usize {
        [20, 20, 14, 24][*self as usize]
    }
    fn cooltime(&self, _: &StatV1, _: usize) -> usize {
        [90, 480, 540, 2160][*self as usize]
    }
    fn cancelable(&self) -> bool {
        *self == Self::Basic
    }
    fn can_use_with_move(&self) -> bool {
        matches!(self, Self::Recall)
    }
    fn casting_target(&self) -> CastingTargetV1 {
        self.target()
    }
    fn description(&self) -> String {
        format!(
            "#asset/base/text/champion?description.{HERO}.{}",
            self.name()
        )
    }
    fn effect(&self) -> Option<StableEffectSpec> {
        Some(StableEffectSpec {
            range: [62000, 72000, 132000, 145000][*self as usize],
            growth_range: 0,
            start_timing: [8, 1, 1, 1][*self as usize],
            casting: [
                CastingTypeV1::Targeting,
                CastingTypeV1::Position,
                CastingTypeV1::Position,
                CastingTypeV1::Position,
            ][*self as usize],
            target: self.target(),
            attack_type: if *self == Self::Basic {
                AttackTypeV1::BaseAttack
            } else {
                AttackTypeV1::Skill
            },
            effect: Box::new(*self),
        })
    }
    fn can_activate(&self, s: &Sim, o: usize) -> bool {
        if blocked(s, o, false) {
            return false;
        }
        let k = entity_key_ro(s, o);
        let t = s.tick();
        let map = states();
        let Some(a) = map.get(&k) else { return false };
        if a.pending.is_some() || a.busy > t {
            return false;
        }
        *self != Self::Recall || a.held(t).is_some() || (a.ball.is_none() && a.ready <= t)
    }
}
struct Ai;
impl StablePlayerAi for Ai {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_novaria_engage".into()
    }
    fn priority(&self) -> i32 {
        175
    }
    fn matches(&self, i: &StableAiInit) -> bool {
        i.champion_name == HERO
    }
    fn think(&mut self, c: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        if base.is_some_and(|x| x.kind == InputKindV1::Return.code()) {
            return None;
        }
        let player = c.player_id();
        let choices = {
            let s = c.sim()?;
            let e = s.get_player(player)?.champion()?;
            let o = e.id();
            if !e.is_alive() || blocked(&s, o, false) {
                return None;
            }
            let ready = |slot| {
                e.cooldown(slot)
                    .is_some_and(|v| v.unlocked && v.remaining == 0 && v.charges > 0)
            };

            let k = entity_key_ro(&s, o);
            let t = s.tick();
            let p = e.pos();
            let team = e.team();
            let (hp, max) = e.hp();
            let (held, draw, phase, available, history, field) = {
                let map = states();
                let a = map.get(&k)?;
                if a.pending.is_some() || a.busy > t {
                    return None;
                }
                (
                    a.held(t).is_some(),
                    matches!(a.ball, Some(Ball::Draw { .. })),
                    a.phase.is_some(),
                    a.ready <= t && a.ball.is_none(),
                    a.history.clone(),
                    a.field.is_some(),
                )
            };
            let mut enemies = vec![];
            let mut friends = vec![];
            for j in 0..s.champion_count() {
                let id = s.champion_id_at(j);
                let Some(u) = s.get_entity(id) else { continue };
                if id == o || !u.is_alive() || !u.is_targetable() || !s.is_visible(team, id) {
                    continue;
                }
                if u.team() == team {
                    friends.push(u.pos());
                    continue;
                }
                let d = dist(p, u.pos());
                if d <= 145000. {
                    enemies.push((id, u.pos(), u.hp().0, d, u.radius()))
                }
            }
            let mut actions = vec![];
            let predict = |v: usize, q: Point, dt: f64| {
                let vel = history.get(&v).map_or((0., 0.), |h| h.2);
                ray(q, vel, dt * 0.72)
            };
            let cast = |kind, q: Point, range: f64| {
                let a = ray(p, dir(p, q), dist(p, q).min(range - 250.));
                InputV1::action(kind, InputTargetV1::pos(a.0, a.1))
            };
            let nearest = enemies.iter().min_by(|a, b| a.3.total_cmp(&b.3)).copied();
            if let Some((nid, nq, _, nd, _)) = nearest {
                let &(id, q, _, d, _) = enemies.iter().min_by_key(|&&(v, q, h, d, _)| {
                    let cover = enemies
                        .iter()
                        .filter(|&&(i, x, _, _, r)| {
                            v != i && entry(p, dir(p, q), d, x, r as f64 + 3500.).is_some()
                        })
                        .count();
                    let group = enemies.iter().filter(|x| dist(x.1, q) < 22000.).count();
                    (
                        (d > 130000.),
                        h + d as usize / 320 + cover * 350 + 200 * (enemies.len() - group),
                        v,
                    )
                })?;
                let danger = nd < 34000. || hp * 3 < max;
                let retreat = base.filter(|a| {
                    a.kind == InputKindV1::Move.code() && dist((a.x, a.y), nq) > nd + 10000.
                });
                let support = friends.iter().any(|&x| dist(x, q) < 86000.);
                let can_s1 = ready(SkillSlotV1::Skill) && !field && nd < 72000.;
                let can_s2 = ready(SkillSlotV1::Skill2);
                let can_echo = ready(SkillSlotV1::Ult)
                    && !held
                    && !draw
                    && (support || enemies.len() > 1 || danger);
                if can_s1 && danger {
                    actions.push(cast(InputKindV1::Skill, predict(nid, nq, 10.), 72000.))
                }
                if can_echo && !danger {
                    let front = enemies.iter().max_by_key(|x| {
                        enemies
                            .iter()
                            .filter(|u| {
                                entry(p, dir(p, x.1), 145000., u.1, 12000. + u.3 * 0.23).is_some()
                            })
                            .count()
                    })?;
                    actions.push(cast(
                        InputKindV1::Ult,
                        predict(front.0, front.1, 10. + front.3 / 7250.),
                        145000.,
                    ))
                }
                if can_s2 && available && nd < 127000. {
                    actions.push(cast(InputKindV1::Skill2, q, 80000.))
                }
                if held && !danger && can_s1 {
                    actions.push(cast(InputKindV1::Skill, predict(nid, nq, 14.), 72000.))
                }
                if held && can_s2 && d < 132000. {
                    actions.push(cast(
                        InputKindV1::Skill2,
                        predict(id, q, 8. + d / 6000.),
                        132000.,
                    ))
                }
                if can_echo && danger {
                    actions.push(cast(InputKindV1::Ult, nq, 145000.))
                }
                if can_s1 && !held && !draw && !danger {
                    actions.push(cast(InputKindV1::Skill, predict(nid, nq, 15.), 72000.))
                }
                if (danger || draw && nd < 92000. || nd < 49000. && !ready(SkillSlotV1::Attack))
                    && !blocked(&s, o, true)
                {
                    if let Some(r) = retreat {
                        actions.push(r)
                    }
                    let g = terrain(&s);
                    let (x, y) = dir(nq, p);
                    for d in [
                        (x, y),
                        (0.8 * x - 0.6 * y, 0.8 * y + 0.6 * x),
                        (0.8 * x + 0.6 * y, 0.8 * y - 0.6 * x),
                    ] {
                        let z = ray(p, d, if phase { 39000. } else { 18000. });
                        if clear(&g, z)
                            && !hostile_tower(&s, team, z, 72000.)
                            && enemies.iter().all(|u| dist(z, u.1) > nd.min(30000.))
                            && (phase || (1..6).all(|n| clear(&g, ray(p, d, 3000. * n as f64))))
                        {
                            actions.push(InputV1::move_to(z.0, z.1));
                            break;
                        }
                    }
                }
                if nd < 62000.
                    && !draw
                    && !danger
                    && ready(SkillSlotV1::Attack)
                    && retreat.is_none()
                {
                    actions.push(InputV1::action(
                        InputKindV1::Attack,
                        InputTargetV1::target(nid),
                    ))
                }
            }
            // An empty lane is for farming and rotations. Preserve ordinary attack/return.
            if actions.is_empty()
                && base.is_some_and(|b| {
                    matches!(
                        InputKindV1::from_code(b.kind),
                        Some(InputKindV1::Skill2 | InputKindV1::Ult)
                    )
                })
            {
                if let Some(v) = foes(&s, team, p, 62000.)
                    .into_iter()
                    .find(|&v| s.is_visible(team, v))
                {
                    actions.push(InputV1::action(
                        InputKindV1::Attack,
                        InputTargetV1::target(v),
                    ))
                }
            }
            actions
        };
        choices.into_iter().find(|i| c.is_valid_input(i))
    }
}
pub(crate) fn register(m: &mut StableMod) {
    m.add_champion(Novaria);
    for cast in [Cast::Basic, Cast::Meteor, Cast::Recall, Cast::Echo] {
        m.scoped().add_native_effect(&format!("mlbb_heroes:novaria_{}", cast.name()), cast);
    }
    m.add_native_passive("mlbb_heroes:novaria_passive", Passive::default());
    m.add_player_input_ai(Ai);
}
fn blocked(sim: &StableSim<'_>, id: usize, movement: bool) -> bool {
    sim.get_entity(id).is_some_and(|e| {
        (0..e.cc_count()).filter_map(|i| e.cc_at(i)).any(|cc| {
            let kind = CcKindV1::from_code(cc.kind);
            matches!(
                kind,
                Some(
                    CcKindV1::Stun
                        | CcKindV1::Airborne
                        | CcKindV1::BlockSkill
                        | CcKindV1::ForceMove
                        | CcKindV1::Taunt
                        | CcKindV1::Fear
                        | CcKindV1::Charm
                )
            ) || movement && matches!(kind, Some(CcKindV1::Bind | CcKindV1::BlockMoveSkill))
        })
    })
}
struct Novaria;
impl StableChampion for Novaria {
    fn id(&self) -> String {
        HERO.into()
    }
    fn name(&self) -> String {
        format!("#asset/base/text/champion?description.{HERO}.name")
    }
    fn skill_icon(&self, i: usize) -> (String, String) {
        let slot = ["attack", "skill", "skill2", "ult"]
            .get(i)
            .unwrap_or(&"passive");
        (
            format!("asset/mlbb_heroes/icons/{HERO}_{slot}"),
            String::new(),
        )
    }
    fn category(&self) -> ChampionCategoryV1 {
        ChampionCategoryV1::Magician
    }
    fn tags(&self) -> Vec<ChampionTagV1> {
        vec![
            ChampionTagV1::Ap,
            ChampionTagV1::Magic,
            ChampionTagV1::Range,
            ChampionTagV1::Cc,
        ]
    }
    fn stat(&self) -> StatV1 {
        STATS
    }
    fn growth(&self) -> StatV1 {
        GROWTH
    }
    fn attack(&self) -> Box<dyn StableAction> {
        Box::new(Cast::Basic)
    }
    fn skill(&self) -> Box<dyn StableAction> {
        Box::new(Cast::Meteor)
    }
    fn skill2(&self) -> Box<dyn StableAction> {
        Box::new(Cast::Recall)
    }
    fn ult(&self) -> Option<Box<dyn StableAction>> {
        Some(Box::new(Cast::Echo))
    }
    fn passive(&self) -> Option<Box<dyn StablePassive>> {
        Some(Box::new(Passive::default()))
    }
    fn lane_prior(&self) -> Option<Vec<(LaneV1, usize)>> {
        Some(vec![
            (LaneV1::Support, 35),
            (LaneV1::Top, 5),
            (LaneV1::Jungle, 5),
            (LaneV1::Mid, 100),
            (LaneV1::Bottom, 10),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opposing_holds_do_not_share_path_or_expiry() {
        let mut blue = State::default();
        let mut red = State::default();
        blue.ball = Some(Ball::Held {
            caught: 70,
            path: 85000,
        });
        red.ball = Some(Ball::Held {
            caught: 85,
            path: 107000,
        });
        blue.rings.insert(7, 300);
        red.rings.insert(6, 350);
        for t in 85..370 {
            assert_eq!(blue.held(t).map(tier), Some(3));
            assert_eq!(red.held(t).map(tier), Some(4))
        }
        assert_eq!(blue.held(370), None);
        assert!(red.held(384).is_some());
        assert_eq!(red.held(385), None);
        blue.rings.clear();
        assert_eq!(red.rings.get(&6), Some(&350));
    }
    #[test]
    fn last_legal_tick_reserves_release_but_never_adds_path() {
        let ball = Ball::Held {
            caught: 10,
            path: 99999,
        };
        assert_eq!(ball.held(9), None);
        assert_eq!(ball.held(310), None);
        let queued = Ball::Firing {
            path: ball.held(309).unwrap(),
        };
        assert_eq!(queued.held(316), Some(99999));
    }
    #[test]
    fn ring_extends_own_shot_only() {
        let hit = |marked| {
            entry(
                (0, 0),
                (1., 0.),
                6000.,
                (5000, 24000),
                3500. + effective_radius(10000, marked),
            )
            .is_some()
        };
        assert!(!hit(false));
        assert!(hit(true));
        assert_eq!(effective_radius(10000, true), 25000.);
    }
    #[test]
    fn no_held_tier_before_arrival() {
        let b = Ball::Draw {
            at: (5000, 5000),
            path: 138000,
        };
        assert!(b.held(999).is_none());
    }
    #[test]
    fn four_slots_do_not_add_a_fifth_voice() {
        assert_eq!(VOICES.len(), 4);
        for v in VOICES {
            assert!(audio::voice_lock_ticks(v) <= 300);
        }
    }
    #[test]
    fn zero_damage_echo_and_start_timings() {
        for (action, start, cd) in [
            (Cast::Basic, 8, 90),
            (Cast::Meteor, 1, 480),
            (Cast::Recall, 1, 540),
            (Cast::Echo, 1, 2160),
        ] {
            assert_eq!(action.cooltime(&STATS, 1), cd);
            assert_eq!(action.effect().unwrap().start_timing, start);
        }
        assert_eq!(Cast::Echo.expected_damage(&STATS), (0, 0));
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
