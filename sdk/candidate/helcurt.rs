//! Helcurt. Timers live in the simulation. Display effects never decide hits.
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
const HERO: &str = "mlbb_helcurt";
const STATS: StatV1 = StatV1 {
    hp: 790,
    attack: 94,
    defence: 22,
    magic_resistance: 20,
    move_speed: 1100,
    hp_regen: 6,
    magic_power: 0,
    stack: 0,
    crit_chance: 0,
};
const GROWTH: StatV1 = StatV1 {
    hp: 96,
    attack: 6,
    defence: 4,
    magic_resistance: 3,
    move_speed: 0,
    hp_regen: 0,
    magic_power: 0,
    stack: 0,
    crit_chance: 0,
};
const VOICES: [&str; 4] = [
    "mlbb_helcurt_voice_basic",
    "mlbb_helcurt_voice_skill",
    "mlbb_helcurt_voice_skill2",
    "mlbb_helcurt_voice_ult",
];
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_HELCURT_TRACE").is_some());
macro_rules! trace{($s:expr,$o:expr,$($t:tt)*)=>{if *TRACE{crate::wlog(format!("[HELCURT] view={} t={} o={} {}",$s.sim_origin().map_or(99,|a|a.kind),$s.tick(),$o,format_args!($($t)*)))}}}
fn line(s: &mut Sim, o: usize, n: usize) {
    if audio::voice_sim_is_audible(s) {
        let ok = audio::play_voice(s, o, VOICES[n]);
        trace!(s, o, "line={} accepted={ok}", n);
    }
}
fn sfx(s: &mut Sim, o: usize, n: usize) {
    if audio::voice_sim_is_audible(s) {
        let sounds = [
            "mlbb_gusion_sfx_attack",
            "mlbb_gusion_sfx_s1_recast",
            "mlbb_gusion_sfx_s2_throw",
            "mlbb_gusion_sfx_ult",
            "mlbb_atlas_reunion",
            "mlbb_aldous_atk_hit",
            "mlbb_gusion_sfx_s2_recall",
        ];
        audio::play_throttled_sfx(s, o, sounds[n], 4700 + n, &InputTargetV1::target(o));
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
            &format!("mlbb_helcurt_{name}"),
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
fn mobile(k: Option<Kind>) -> bool {
    matches!(k, Some(Kind::Champion | Kind::Minion | Kind::Jungle))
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
fn near_enemy(s: &Sim, team: usize, p: Point, r: f64) -> bool {
    (0..s.champion_count())
        .filter_map(|j| s.get_entity(s.champion_id_at(j)))
        .any(|e| e.team() != team && e.is_alive() && dist(p, e.pos()) < r)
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
#[derive(Default)]
struct Body {
    action: Option<(&'static str, usize)>,
    drawn: String,
    left: bool,
    last: Option<Point>,
    attack: usize,
    hurt: usize,
}
impl Body {
    fn pose(&mut self, tag: &'static str, d: Dir, end: usize) {
        if d.0.abs() > 0.01 {
            self.left = d.0 < 0.
        }
        self.action = Some((tag, end))
    }
    fn draw(&mut self, s: &mut Sim, o: usize, ready: bool) {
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
        let tag = if let Some((tag, _)) = self.action {
            tag
        } else if self.hurt > t {
            "hit"
        } else if dist(last, p) > 100. {
            if p.0.abs_diff(last.0) > 100 {
                self.left = p.0 < last.0
            }
            if ready {
                "stalk"
            } else {
                "run"
            }
        } else if ready {
            "crouch"
        } else {
            "idle"
        };
        let side = if self.left { "l" } else { "r" };
        if self
            .drawn
            .strip_prefix("mlbb_helcurt_body_")
            .and_then(|x| x.strip_suffix(side))
            == Some(tag)
            && t % 60 != 0
        {
            return;
        }
        let name = format!("mlbb_helcurt_body_{tag}{side}");
        if name == self.drawn && has(s, o, &name) {
            return;
        }
        if !self.drawn.is_empty() {
            s.entity_remove_buff(o, &self.drawn);
        }
        s.add_buff(o, &BuffV1::named(&name));
        self.drawn = name;
    }
}
struct Jump {
    t: usize,
    q: Point,
    fear: bool,
    moved: bool,
}
struct Volley {
    t: usize,
    origin: Point,
    d: Dir,
    n: usize,
    ad: usize,
    level: usize,
    hits: [Vec<usize>; 5],
}
#[derive(Default)]
struct State {
    fears: Vec<(usize, usize)>,
    body: Body,
    night: Night,
    mist: Mist,
    h: Hunter,
    ammo: Ammo,
    last_cast: [Option<usize>; 4],
    jump: Option<Jump>,
    volley: Option<Volley>,
    marks: BTreeMap<usize, (usize, Point)>,
    speed: i32,
    meter: Option<usize>,
    aura: bool,
    last_seen: Option<bool>,
    sheltered: bool,
    skip: Option<(usize, usize)>,
}
impl State {
    fn damage(&mut self, s: &mut Sim, o: usize, v: usize, raw: usize, basic: bool) {
        let Some(e) = s.get_entity(v) else { return };
        let hero = e.is_champion();
        s.checked_deal_damage(
            o,
            v,
            raw,
            0,
            if basic {
                AttackTypeV1::BaseAttack
            } else {
                AttackTypeV1::Skill
            },
        );
        trace!(s, o, "damage id={v} champ={hero} raw={raw} basic={basic}");
    }
    fn update_mist(&mut self, s: &mut Sim, o: usize) {
        let t = s.tick();
        let mut fog = None;
        self.marks.retain(|id, (until, pos)| {
            if t > *until {
                return false;
            }
            if let Some(u) = s.get_entity(*id) {
                if u.is_alive() && u.hp().0 > 0 {
                    *pos = u.pos();
                    return true;
                }
            }
            fog.get_or_insert(*pos);
            false
        });
        if let Some(q) = fog {
            if self.mist.open(t, q) {
                fx(s, o, "fog", q);
                sfx(s, o, 6);
                trace!(s, o, "fog {q:?}");
            }
        }
    }
    fn night(&mut self, s: &mut Sim, o: usize) {
        self.night.start(s.tick());
        fx(s, o, "sigil", here(s, o));
        replace(s, o, BuffV1::timed("mlbb_helcurt_night", 180));
        if self.body.action.is_none() {
            self.body.action = Some(("ult", s.tick() + 9))
        }
        line(s, o, 3);
        sfx(s, o, 3);
        trace!(s, o, "night");
    }
    fn passive(&mut self, s: &mut Sim, o: usize) {
        let t = s.tick();
        let Some(e) = s.get_entity(o) else { return };
        let (p, team, ad, hp) = (e.pos(), e.team(), e.stat().attack, e.hp());
        let s1 = e.cooldown(SkillSlotV1::Skill);
        let s2 = e.cooldown(SkillSlotV1::Skill2);
        let night = self.night.active(t);
        let mist = self.mist.inside(t, p);
        let watch = (self.night.approach || mist) && hostile_tower(s, team, p, 55000.);
        let close = self.night.approach && near_enemy(s, team, p, 35000.);
        let approach = self.night.hide(t, close, watch);
        let hide = approach || mist && !watch;
        let cloaked = hide && s.entity_set_invisible(o, 2);
        let seen = s.is_visible(1usize.saturating_sub(team), o);
        if self.sheltered != hide || self.last_seen != Some(seen) {
            trace!(
                s,
                o,
                "visible={seen} hide={hide} night={night} fog={mist} pos={p:?}"
            );
            self.last_seen = Some(seen);
            self.sheltered = hide;
        }
        // Visibility is team-wide and can stay true during native personal concealment.
        // An accepted concealment counts for Prowler only, never for enemy targeting.
        if self.h.step(t, seen && !cloaked) {
            let mut buff = BuffV1::timed("mlbb_helcurt_surge", 240);
            buff.attack_speed_mult = 50;
            replace(s, o, buff);
            trace!(s, o, "detected");
        }
        let ready = self.h.ready;
        if ready {
            if let Some(c) = s1.filter(|c| c.unlocked && c.remaining > 0) {
                s.entity_reduce_cooldown(o, SkillSlotV1::Skill, c.remaining.min(2));
            }
            if self.h.pulse(t) && hp.0 < hp.1 {
                let amount = (ad * 3 / 10).min(hp.1 - hp.0);
                s.checked_heal(o, o, amount);
                fx(s, o, "heal", p);
                trace!(s, o, "heal {amount}");
            }
        }
        let speed = self.h.speed(t, night);
        if speed != self.speed || speed > 0 && t % 30 == 0 {
            if speed > 0 {
                change_speed(s, o, "mlbb_helcurt_haste", speed, 35)
            } else {
                // Clear the cached movement bonus immediately on leaving Prowler.
                if s.entity_remove_buff(o, "mlbb_helcurt_haste") != 0 && s.sim_origin().is_some_and(|origin|
                    matches!(SimOriginKindV1::from_code(origin.kind), Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::ClientMatchView))) {
                    s.add_buff(o, &BuffV1::timed("mlbb_helcurt_haste_refresh", 1));
                }
            }
            self.speed = speed;
        }
        if ready != self.aura || ready && t % 60 == 0 && !has(s, o, "mlbb_helcurt_aura") {
            if ready {
                replace(s, o, BuffV1::named("mlbb_helcurt_aura"))
            } else {
                s.entity_remove_buff(o, "mlbb_helcurt_aura");
            }
            self.aura = ready;
            trace!(s, o, "prowler={ready}");
        }
        self.ammo.step(ready && s2.is_some_and(|c| c.unlocked));
        self.display(s, o);
    }
    fn display(&mut self, s: &mut Sim, o: usize) {
        let n = self.ammo.count;
        if self.meter == Some(n) && s.tick() % 60 != 0 {
            return;
        }
        let name = format!("mlbb_helcurt_meter_{n}");
        if self.meter == Some(n) && has(s, o, &name) {
            return;
        }
        if let Some(old) = self.meter.replace(n) {
            s.entity_remove_buff(o, &format!("mlbb_helcurt_meter_{old}"));
        }
        s.add_buff(o, &BuffV1::named(&name));
        trace!(s, o, "ammo={n}");
    }
    fn basic(&mut self, s: &mut Sim, o: usize, v: usize) {
        let (Some(me), Some(e)) = (s.get_entity(o), s.get_entity(v)) else {
            return;
        };
        if me.team() == e.team() || !e.is_alive() || !e.is_targetable() {
            return;
        }
        let (p, q, ad, ok) = (me.pos(), e.pos(), me.stat().attack, eligible(e.kind()));
        let learned = me.cooldown(SkillSlotV1::Skill2).is_some_and(|c| c.unlocked);
        self.night.stop_hide();
        self.body.pose("release", dir(p, q), s.tick() + 12);
        line(s, o, 0);
        sfx(s, o, 0);
        self.damage(s, o, v, ad, true);
        if ok && learned {
            self.ammo.add();
            self.display(s, o)
        }
    }

    fn begin_jump(&mut self, s: &mut Sim, o: usize, q: Point) {
        if blocked(s, o, true) {
            return;
        }
        let p = here(s, o);
        let g = terrain(s);
        let Some(end) = landing(p, q, |z| clear(&g, z)) else {
            trace!(s, o, "blocked landing");
            return;
        };
        self.night.stop_hide();
        self.jump = Some(Jump {
            t: s.tick(),
            q: end,
            fear: self.h.ready,
            moved: false,
        });
        self.body.pose("skill", dir(p, end), s.tick() + 15);
        line(s, o, 1);
        sfx(s, o, 1);
        fx(s, o, "departure", p);
        trace!(s, o, "jump {p:?}->{end:?} ambush={}", self.h.ready)
    }
    fn update_jump(&mut self, s: &mut Sim, o: usize) {
        let Some(mut j) = self.jump.take() else {
            return;
        };
        let age = s.tick() - j.t;
        if !j.moved && blocked(s, o, true) {
            self.body.action = None;
            trace!(s, o, "interrupted");
            return;
        }
        if age >= 5 && !j.moved {
            if !clear(&terrain(s), j.q) || !s.entity_set_pos(o, j.q.0, j.q.1) {
                return;
            }
            j.moved = true;
            fx(s, o, "ring", j.q);
            trace!(s, o, "land {:?}", here(s, o));
        }
        if age < 8 {
            self.jump = Some(j);
            return;
        }
        let Some(e) = s.get_entity(o) else { return };
        let p = e.pos();
        let raw = blink(e.level(), e.stat().attack);
        let team = e.team();

        for v in foes(s, team, p, 22000.) {
            let q = here(s, v);
            let kind = s.get_entity(v).and_then(|u| u.kind());
            self.damage(s, o, v, raw, false);
            if alive(s, v) && mobile(kind) && !immune(s, v) {
                change_speed(s, v, "mlbb_helcurt_slow", -60, 45);
                if j.fear && kind == Some(Kind::Champion) {
                    let d = dir(p, q);
                    let mut cc = CcV1::of_kind(CcKindV1::Fear, 36);
                    cc.dx = (d.0 * 1000000.) as i64;
                    cc.dy = (d.1 * 1000000.) as i64;
                    s.checked_apply_cc(o, v, &cc);
                    self.fears.push((v, s.tick()));
                }
            }
        }
    }
    fn fire(&mut self, s: &mut Sim, o: usize, q: Point) {
        let Some(me) = s.get_entity(o) else { return };
        let p = me.pos();
        let n = self.ammo.spend();
        if n == 0 {
            return;
        }
        let d = dir(p, q);
        self.night.stop_hide();
        self.volley = Some(Volley {
            t: s.tick(),
            d,
            n,
            origin: p,
            ad: me.stat().attack,
            level: me.level(),
            hits: Default::default(),
        });
        self.body.pose("skill2", d, s.tick() + 18);
        self.display(s, o);
        fx(s, o, "windup", p);
        line(s, o, 2);
        trace!(s, o, "volley n={n} dir={} pos={p:?}", heading(d))
    }
    fn update_shots(&mut self, s: &mut Sim, o: usize) {
        let Some(mut v) = self.volley.take() else {
            return;
        };
        let age = s.tick() - v.t;
        if age < 6 {
            self.volley = Some(v);
            return;
        }
        let Some(e) = s.get_entity(o) else { return };
        let team = e.team();
        if age == 6 {
            v.origin = e.pos();
            sfx(s, o, 2);
            trace!(s, o, "release n={}", v.n)
        }
        let ids = foes(s, team, v.origin, 68000.);
        let mut hit = false;
        for i in 0..v.n {
            let start = 6 + i * 2;
            if !(start..start + 8).contains(&age) {
                continue;
            }
            let n = (age - start) as f64 * 6000.;
            let a = ray(v.origin, v.d, n);
            let b = ray(v.origin, v.d, n + 6000.);
            if visible(s) {
                fx(s, o, &format!("dart_{}_{}", heading(v.d), age - start), b)
            }
            for &id in &ids {
                if v.hits[i].contains(&id) {
                    continue;
                }
                let Some(u) = s.get_entity(id) else { continue };
                let q = u.pos();
                if !u.is_alive() || !contact(a, b, q, 3500. + (u.radius() as f64).min(12000.)) {
                    continue;
                }
                let reduced = matches!(
                    u.kind(),
                    Some(Kind::Minion | Kind::Jungle | Kind::Epic | Kind::Serpen)
                );
                v.hits[i].push(id);
                self.damage(s, o, id, sting(v.level, v.ad, reduced), false);
                fx(s, o, "impact", q);
                hit = true;
                trace!(s, o, "dart={} id={id} reduced={reduced}", i + 1)
            }
        }
        if hit {
            sfx(s, o, 5)
        }
        if age < 6 + (v.n - 1) * 2 + 7 {
            self.volley = Some(v)
        }
    }
    fn step(&mut self, s: &mut Sim, o: usize) {
        let mut sound = false;
        self.fears.retain(|&(v, t)| {
            if s.get_entity(v).is_some_and(|u| {
                (0..u.cc_count())
                    .filter_map(|i| u.cc_at(i))
                    .any(|c| c.kind == CcKindV1::Fear.code())
            }) {
                sound = true;
                fx(s, o, "fear", here(s, v));
                trace!(s, o, "fear target={v}");
                false
            } else {
                s.tick() < t + 2
            }
        });
        if sound {
            sfx(s, o, 4)
        }
        self.update_mist(s, o);
        self.passive(s, o);
        self.update_jump(s, o);
        self.update_shots(s, o);
        self.body.draw(s, o, self.h.ready);
    }
}
#[derive(Default)]
struct Passive {
    key: Option<EntityKey>,
    hurt: Option<(usize, bool)>,
    receipts: Vec<(EntityKey, usize, usize, Point, bool, usize)>,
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
        self.receipts.clear();
        self.hurt = None;
        let mut a = State::default();
        a.body.left = s.get_entity(o).is_some_and(|u| u.team() == 1);
        a.body.draw(s, o, false);
        states().insert(k, a);
        trace!(
            s,
            o,
            "spawn {:?}",
            s.get_entity(o).map(|e| (e.hp(), e.team()))
        )
    }
    fn on_dead(&mut self, s: &mut Sim, _: usize) {
        if let Some(k) = self.key.take() {
            if let Some(a) = take(k) {
                let o = k.entity_id;
                for name in [
                    &a.body.drawn[..],
                    "mlbb_helcurt_night",
                    "mlbb_helcurt_aura",
                    "mlbb_helcurt_haste",
                    "mlbb_helcurt_surge",
                ] {
                    s.entity_remove_buff(o, name);
                }
                s.entity_remove_buff(o, &format!("mlbb_helcurt_meter_{}", a.ammo.count));
                trace!(s, o, "dead")
            }
        }
    }
    fn on_attack(&mut self, s: &mut Sim, _: usize, _: usize, v: usize, damage: &mut usize) {
        if let Some(e) = s.get_entity(v) {
            let net = damage.saturating_sub(e.shield());
            if net > 0 {
                self.receipts.push((
                    entity_key_ro(s, v),
                    s.tick(),
                    e.hp().0,
                    e.pos(),
                    e.is_champion(),
                    net,
                ));
            }
        }
    }
    fn on_damaged(&mut self, s: &mut Sim, _: usize, _: usize, v: usize, d: usize) {
        if d > 0 {
            self.hurt = Some((
                s.tick(),
                self.hurt.is_some_and(|(_, x)| x)
                    || s.get_entity(v).is_some_and(|u| u.is_champion()),
            ))
        }
    }
    fn on_update(&mut self, s: &mut Sim, _: u64, _: usize, o: usize) {
        let k = entity_key_ro(s, o);
        if let Some(mut a) = take(k) {
            if alive(s, o) && !s.is_end() {
                self.receipts.retain(|&(target,t,before,p,hero,net)|{
 if s.tick()<=t{return true}
 let v=target.entity_id;
 let hp=if let Some(e)=s.get_entity(v){if entity_key_ro(s,v)!=target{return false} e.hp().0}else{0};
 let lost=net.min(before.saturating_sub(hp));
 if lost>0{a.h.break_heal(t);if hero{a.marks.insert(v,(t+180,p));}
 trace!(s,o,"confirmed id={v} champ={hero} net={net} hp={before}->{hp} loss_cap={lost}");}
 false
 });
                if let Some((t, champ)) = self.hurt.take() {
                    if champ {
                        a.night.stop_hide()
                    }
                    if t >= a.body.hurt {
                        a.body.hurt = t + 18;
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
    Blink,
    Volley,
    Night,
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
        (
            match self {
                Self::Basic => c.attack,
                Self::Blink => blink(1, c.attack),
                Self::Volley => sting(1, c.attack, false) * 3,
                Self::Night => 0,
            },
            0,
        )
    }
    fn apply(&self, s: &mut Sim, _: u64, o: usize, input: InputTargetV1) {
        if !alive(s, o) {
            return;
        }
        let t = s.tick();
        let p = here(s, o);
        let q = if input.kind == InputTargetKindV1::Target.code() {
            here(s, input.target_id)
        } else if input.kind == InputTargetKindV1::Dir.code() {
            (
                p.0.saturating_add_signed(input.dir_x),
                p.1.saturating_add_signed(input.dir_y),
            )
        } else {
            (input.x, input.y)
        };
        let k = entity_key_ro(s, o);
        let Some(mut a) = take(k) else { return };
        let n = *self as usize;
        if !a.last_cast[n].is_some_and(|i| t <= i + 5)
            && !a.skip.is_some_and(|(slot, end)| slot == n && t <= end)
        {
            a.last_cast[n] = Some(t);
            match self {
                Self::Basic => {
                    if input.kind == InputTargetKindV1::Target.code() {
                        a.basic(s, o, input.target_id)
                    }
                }
                Self::Blink => a.begin_jump(s, o, q),
                Self::Volley => a.fire(s, o, q),
                Self::Night => a.night(s, o),
            }
        }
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
        [20, 15, 18, 4][*self as usize]
    }
    fn cooltime(&self, _: &StatV1, _: usize) -> usize {
        [58, 720, 240, 1920][*self as usize]
    }
    fn cancelable(&self) -> bool {
        *self == Self::Basic
    }
    fn can_use_with_move(&self) -> bool {
        matches!(self, Self::Night)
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
            range: [23000, 52000, 48000, 90000][*self as usize],
            growth_range: 0,
            start_timing: [8, 1, 1, 1][*self as usize],
            casting: [
                CastingTypeV1::Targeting,
                CastingTypeV1::Position,
                CastingTypeV1::Position,
                CastingTypeV1::None,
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
        match self {
            Self::Basic => true,
            Self::Blink => !blocked(s, o, true),
            Self::Volley => states()
                .get(&entity_key_ro(s, o))
                .is_some_and(|a| a.ammo.count != 0),
            Self::Night => !blocked(s, o, false),
        }
    }
}
struct Ai;
impl StablePlayerAi for Ai {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_helcurt_engage".into()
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
            let (ammo, prowl, night, busy, mist, preparing) = {
                let guard = states();
                let a = guard.get(&k)?;
                (
                    a.ammo.count,
                    a.h.ready,
                    a.night.active(s.tick()),
                    a.jump.is_some() || a.volley.as_ref().is_some_and(|v| s.tick() < v.t + 15),
                    a.mist.inside(s.tick(), e.pos()),
                    a.night.approach && !a.h.ready && a.night.end.saturating_sub(s.tick()) > 148,
                )
            };
            if busy {
                return None;
            }
            let p = e.pos();
            let team = e.team();
            let (hp, max) = e.hp();
            let can_jump = ready(SkillSlotV1::Skill) && !blocked(&s, o, true);
            let can_r = ready(SkillSlotV1::Ult);
            let can_s = ready(SkillSlotV1::Skill2);
            let can_a = ready(SkillSlotV1::Attack);
            if !can_jump && !can_r && !can_s {
                return None;
            }
            let mut enemies = vec![];
            for i in 0..s.champion_count() {
                let id = s.champion_id_at(i);
                let Some(u) = s.get_entity(id) else { continue };
                if u.team() == team
                    || !u.is_alive()
                    || !u.is_targetable()
                    || !s.is_visible(team, id)
                {
                    continue;
                }
                let d = dist(p, u.pos()) as usize;
                if d <= 90000 {
                    enemies.push((id, u.pos(), u.hp().0, d, u.stat().defence))
                }
            }
            let champ = enemies
                .iter()
                .min_by_key(|&&(id, q, h, d, armor)| {
                    let crowd = enemies
                        .iter()
                        .filter(|x| x.0 != id && dist(q, x.1) < 43000.)
                        .count();
                    (d > 62000, h + armor * 4 + d / 180 + crowd * 240)
                })
                .copied();
            let camp = || {
                foes(&s, team, p, 48000.)
                    .into_iter()
                    .filter_map(|id| {
                        let u = s.get_entity(id)?;
                        (matches!(u.kind(), Some(Kind::Epic | Kind::Jungle | Kind::Serpen))
                            && s.is_visible(team, id))
                        .then(|| {
                            (
                                id,
                                u.pos(),
                                u.hp().0,
                                dist(p, u.pos()) as usize,
                                u.stat().defence,
                            )
                        })
                    })
                    .min_by_key(|u| u.3)
            };
            let target = champ.or_else(camp);
            let base_slot = base.and_then(|x| match InputKindV1::from_code(x.kind) {
                Some(InputKindV1::Skill) => Some(1),
                Some(InputKindV1::Skill2) => Some(2),
                Some(InputKindV1::Ult) => Some(3),
                _ => None,
            });
            let mut options = vec![];
            let ult = InputV1::action(InputKindV1::Ult, InputTargetV1::default());
            let jump = |dest: Point| {
                InputV1::action(InputKindV1::Skill, InputTargetV1::pos(dest.0, dest.1))
            };
            if let Some((v, q, health, d, _)) = target {
                let melee = d <= 23000;
                let threat = champ.is_some();
                let (run, shoot) = approach(
                    hp,
                    max,
                    threat,
                    ammo,
                    sting(e.level(), e.stat().attack, !threat),
                    health,
                    melee,
                    can_a,
                );
                if run || threat && mist && hp * 2 < max {
                    let exit = base
                        .filter(|x| x.kind == InputKindV1::Move.code())
                        .map(|x| (x.x, x.y))
                        .filter(|&r| dist(q, r) > d as f64 + 18000.)
                        .unwrap_or_else(|| ray(p, dir(q, p), 49000.));
                    if can_jump {
                        let g = terrain(&s);
                        if let Some(z) = landing(p, exit, |z| {
                            clear(&g, z)
                                && dist(q, z) > d as f64 + 15000.
                                && !hostile_tower(&s, team, z, 72000.)
                                && !near_enemy(&s, team, z, 29000.)
                        }) {
                            options.push(jump(z))
                        }
                    }
                    if can_r {
                        options.push(ult)
                    }
                } else {
                    if threat && can_r && d > 36000 && can_jump && ammo >= 3 {
                        options.push(ult)
                    }
                    if !preparing
                        && can_jump
                        && d <= 60000
                        && d > 1000
                        && (if threat {
                            (prowl
                                || night
                                || d > 23000
                                || health <= blink(e.level(), e.stat().attack))
                                && hp * 100 > max * 33
                        } else {
                            d < 43000 && hp * 2 > max
                        })
                    {
                        let g = terrain(&s);
                        let dest = ray(
                            p,
                            dir(p, q),
                            (d.saturating_sub(6500).max(1400) as f64).min(51700.),
                        );
                        if let Some(z) = landing(p, dest, |z| {
                            clear(&g, z)
                                && dist(z, q) < 18000.
                                && !hostile_tower(&s, team, z, 73000.)
                        }) {
                            options.push(jump(z))
                        }
                    }
                    if !preparing && can_s && d <= 48000 && (shoot || !threat && ammo >= 2) {
                        options.push(InputV1::action(
                            InputKindV1::Skill2,
                            InputTargetV1::pos(q.0, q.1),
                        ))
                    }
                    if can_a && melee && (base_slot.is_some() || ammo == 4 || night) {
                        options.push(InputV1::action(
                            InputKindV1::Attack,
                            InputTargetV1::target(v),
                        ))
                    }
                }
            }
            if let Some(n) = base_slot {
                if options.is_empty() && can_a && n == 2 && ammo == 0 {
                    if let Some(id) = foes(&s, team, p, 23000.)
                        .into_iter()
                        .find(|&i| s.is_visible(team, i))
                    {
                        options.push(InputV1::action(
                            InputKindV1::Attack,
                            InputTargetV1::target(id),
                        ))
                    }
                }
                if !options
                    .iter()
                    .any(|x| base.is_some_and(|b| b.kind == x.kind))
                {
                    if let Some(a) = states().get_mut(&k) {
                        a.skip = Some((n, s.tick() + 1));
                    }
                }
            }
            options
        };
        choices.into_iter().find(|i| c.is_valid_input(i))
    }
}

pub(crate) fn register(m: &mut StableMod) {
    m.add_champion(Helcurt);
    for cast in [Cast::Basic, Cast::Blink, Cast::Volley, Cast::Night] {
        m.scoped().add_native_effect(&format!("mlbb_heroes:helcurt_{}", cast.name()), cast);
    }
    m.add_native_passive("mlbb_heroes:helcurt_passive", Passive::default());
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
struct Helcurt;
impl StableChampion for Helcurt {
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
        ChampionCategoryV1::Assassin
    }
    fn tags(&self) -> Vec<ChampionTagV1> {
        vec![ChampionTagV1::Ad, ChampionTagV1::Melee, ChampionTagV1::Cc]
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
        Box::new(Cast::Blink)
    }
    fn skill2(&self) -> Box<dyn StableAction> {
        Box::new(Cast::Volley)
    }
    fn ult(&self) -> Option<Box<dyn StableAction>> {
        Some(Box::new(Cast::Night))
    }
    fn passive(&self) -> Option<Box<dyn StablePassive>> {
        Some(Box::new(Passive::default()))
    }
    fn lane_prior(&self) -> Option<Vec<(LaneV1, usize)>> {
        Some(vec![
            (LaneV1::Support, 5),
            (LaneV1::Top, 25),
            (LaneV1::Jungle, 100),
            (LaneV1::Mid, 5),
            (LaneV1::Bottom, 5),
        ])
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
