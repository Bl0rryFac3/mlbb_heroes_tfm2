//! Alice. Timers live in the simulation. Display effects never decide hits.
mod rules;
use crate::{audio, entity_key_ro, EntityKey};
use mod_api_stable::*;
use rules::*;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{LazyLock, Mutex, MutexGuard},
};
type Sim<'a> = StableSim<'a>;
type Kind = EntityKindV1;
const HERO: &str = "mlbb_alice";
const STATS: StatV1 = StatV1 {
    hp: 900,
    attack: 84,
    defence: 34,
    magic_resistance: 27,
    move_speed: 1020,
    hp_regen: 7,
    magic_power: 30,
    stack: 0,
    crit_chance: 0,
};
const GROWTH: StatV1 = StatV1 {
    hp: 110,
    attack: 4,
    defence: 5,
    magic_resistance: 3,
    move_speed: 4,
    hp_regen: 0,
    magic_power: 6,
    stack: 0,
    crit_chance: 0,
};
const VOICES: [&str; 4] = [
    "mlbb_alice_voice_basic",
    "mlbb_alice_voice_skill",
    "mlbb_alice_voice_skill2",
    "mlbb_alice_voice_ult",
];
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_ALICE_TRACE").is_some());
macro_rules! trace{($s:expr,$o:expr,$($t:tt)*)=>{if *TRACE{crate::wlog(format!("[ALICE] view={} t={} o={} {}",$s.sim_origin().map_or(99,|a|a.kind),$s.tick(),$o,format_args!($($t)*)))}}}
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
            &format!("mlbb_alice_{name}"),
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
            "contact", "gleam", "shadow", "banquet", "waltz", "scorch", "rise", "land", "bind",
            "pulse",
        ];
        audio::play_throttled_sfx(
            s,
            o,
            &format!("mlbb_alice_{}", names[n]),
            4900 + n,
            &InputTargetV1::target(o),
        );
    }
}
fn slow(s: &mut Sim, v: usize, n: i32, d: usize) {
    if immune(s, v) {
        return;
    }
    const ID: &str = "mlbb_alice_slow";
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
            s.entity_remove_buff(o, &format!("mlbb_alice_meter_{m}"));
        }
        self.meter = n;
        if let Some(m) = n {
            s.add_buff(o, &BuffV1::named(&format!("mlbb_alice_meter_{m}")))
        }
    }
    fn draw(&mut self, s: &mut Sim, o: usize, held: Option<usize>) {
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
        } else if self.hurt > t {
            "hit"
        } else if moving {
            if p.0.abs_diff(last.0) > 100 {
                self.left = p.0 < last.0
            }
            "run"
        } else {
            "idle"
        };
        let side = if self.left { "l" } else { "r" };

        let name = format!("mlbb_alice_body_{tag}{side}");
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
            receipts::discard(prev);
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
            receipts::discard(k);
            if let Some(mut a) = take(k) {
                let o = k.entity_id;
                a.body.meter(s, o, None);
                s.entity_remove_buff(o, &a.body.drawn);

                for b in [
                    GUARD,
                    FAST,
                    "mlbb_alice_ring",
                    "mlbb_alice_boundary",
                    "mlbb_alice_vortex",
                    "mlbb_alice_armor",
                ] {
                    s.entity_remove_buff(o, b);
                }
                for &v in a.binds.keys() {
                    s.entity_remove_buff(v, "mlbb_alice_bind");
                }
                trace!(s, o, "dead")
            }
        }
    }
    fn on_attack(&mut self, s: &mut Sim, _: usize, o: usize, v: usize, amount: &mut usize) {
        receipts::record(s, o, v, *amount)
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
                        a.body.hurt = t + 9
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
    Gleam,
    Waltz,
    Throne,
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
impl StableAction for Cast {
    fn clone_box(&self) -> Box<dyn StableAction> {
        Box::new(*self)
    }
    fn action_name(&self) -> String {
        self.name().into()
    }
    fn duration(&self) -> usize {
        [20, 18, 18, 2][*self as usize]
    }
    fn cooltime(&self, _: &StatV1, _: usize) -> usize {
        [70, 600, 228, 2700][*self as usize]
    }
    fn cancelable(&self) -> bool {
        *self == Self::Basic
    }
    fn can_use_with_move(&self) -> bool {
        matches!(self, Self::Throne | Self::Gleam)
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
            range: [24000, 126000, 35000, 43000][*self as usize],
            growth_range: 0,
            start_timing: [8, 1, 1, 1][*self as usize],
            casting: [
                CastingTypeV1::Targeting,
                CastingTypeV1::Position,
                CastingTypeV1::None,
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
        let t = s.tick();
        let k = entity_key_ro(s, o);
        if blocked(s, o, false) {
            return false;
        }
        let allowed = states().get(&k).is_some_and(|a| a.legal(*self, t));
        allowed
    }
}
pub(crate) fn register(m: &mut StableMod) {
    m.add_champion(Alice);
    for cast in [Cast::Basic, Cast::Gleam, Cast::Waltz, Cast::Throne] {
        m.scoped().add_native_effect(&format!("mlbb_heroes:alice_{}", cast.name()), cast);
    }
    m.add_native_passive("mlbb_heroes:alice_passive", Passive::default());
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
struct Alice;
impl StableChampion for Alice {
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
        ChampionCategoryV1::Tank
    }
    fn tags(&self) -> Vec<ChampionTagV1> {
        vec![
            ChampionTagV1::Ap,
            ChampionTagV1::Melee,
            ChampionTagV1::Tank,
            ChampionTagV1::Heal,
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
        Box::new(Cast::Gleam)
    }
    fn skill2(&self) -> Box<dyn StableAction> {
        Box::new(Cast::Waltz)
    }
    fn ult(&self) -> Option<Box<dyn StableAction>> {
        Some(Box::new(Cast::Throne))
    }
    fn passive(&self) -> Option<Box<dyn StablePassive>> {
        Some(Box::new(Passive::default()))
    }
    fn lane_prior(&self) -> Option<Vec<(LaneV1, usize)>> {
        Some(vec![
            (LaneV1::Support, 10),
            (LaneV1::Top, 100),
            (LaneV1::Jungle, 55),
            (LaneV1::Mid, 15),
            (LaneV1::Bottom, 5),
        ])
    }
}

mod ai;
use ai::Ai;
const GUARD: &str = "mlbb_alice_protected";
const FAST: &str = "mlbb_alice_speed";
const AURA: &str = "mlbb_alice_ring";
const SHROUD: [&str; 3] = [
    "mlbb_alice_boundary",
    "mlbb_alice_vortex",
    "mlbb_alice_armor",
];
#[derive(Default)]
struct Flight {
    at: Point,
    d: Dir,
    damage: usize,
    hit: BTreeSet<usize>,
}
#[derive(Default)]
struct State {
    body: Body,
    clock: Window,
    ball: Option<Flight>,
    red: Crimson,
    orb_credit: bool,
    orb_hero: bool,
    paid: BTreeMap<Packet, usize>,
    pending: Option<(usize, Cast, Dir)>,
    busy: usize,
    reconcile: Option<usize>,
    binds: BTreeMap<usize, usize>,
    displayed: bool,
}
fn power(s: &Sim, o: usize) -> Power {
    s.get_entity(o).map_or(Power::default(), |e| {
        Power::read(e.level(), e.stat().magic_power, e.hp().1)
    })
}
fn rooted(s: &Sim, v: usize) -> bool {
    s.get_entity(v).is_some_and(|e| {
        (0..e.cc_count())
            .filter_map(|j| e.cc_at(j))
            .any(|c| c.kind == CcKindV1::Bind.code() && c.tick > 0)
    })
}
mod receipts;
use receipts::{spell, Packet};
fn timed_art(s: &mut Sim, o: usize, tag: &str, d: usize) {
    if visible(s) {
        replace(s, o, BuffV1::timed(tag, d))
    }
}
impl State {
    fn legal(&self, c: Cast, t: usize) -> bool {
        if self.pending.is_some() || t < self.busy {
            return false;
        }
        if c == Cast::Gleam && self.ball.is_some() {
            return self.clock.recast(t);
        }
        self.clock.due.is_none() && (c != Cast::Gleam || t >= self.clock.ready)
    }
    fn draw(&mut self, s: &mut Sim, o: usize) {
        let n = self.red.count(s.tick());
        self.body.draw(s, o, (n > 0).then_some(n))
    }
    fn shadow(&mut self, s: &mut Sim, o: usize, t: usize, p: Point) {
        let Some(ball) = self.ball.as_ref() else {
            return;
        };
        let q = ball.at;
        let team = s.get_entity(o).unwrap().team();
        let safe = ai::want_blink(s, o, q, self.orb_hero)
            && !blocked(s, o, true)
            && clear(&terrain(s), q)
            && !hostile_tower(s, team, q, 73000.);
        if !safe || !self.clock.recast(t) || !s.entity_set_pos(o, q.0, q.1) {
            trace!(s, o, "blink refused safe={safe}");
            return;
        }
        let actual = here(s, o);
        if !self.clock.blink(t, true) {
            return;
        }
        self.ball = None;
        self.reconcile = Some(t + 1);
        fx(s, o, "depart", p);
        fx(s, o, "arrive", actual);
        sfx(s, o, 2);
        if self.clock.due.is_none() {
            self.busy = t + 9;
            self.body.pose("shadow", dir(p, q), self.busy);
        }
        trace!(
            s,
            o,
            "blink from={p:?} sphere={q:?} actual={actual:?} due={:?} deadline={}",
            self.clock.due,
            self.clock.ready
        );
    }
    fn start_throne(&mut self, s: &mut Sim, o: usize, t: usize) {
        self.clock.charge(t);
        self.body.pose("rise", (0., 0.), t + 82);
        let mut b = BuffV1::timed(GUARD, CHARGE);
        b.cc_immune = true;
        b.damaged_reduce = 50;
        b.move_speed_mult = -50;
        replace(s, o, b);
        for name in SHROUD {
            timed_art(s, o, name, CHARGE)
        }
        line(s, o, 3);
        sfx(s, o, 6);
        trace!(
            s,
            o,
            "charge at={:?} due={} flight={}",
            here(s, o),
            t + CHARGE,
            self.ball.is_some()
        );
    }
    fn advance(&mut self, s: &mut Sim, o: usize, team: usize, t: usize) {
        let (Some(b), Some(start)) = (&mut self.ball, self.clock.fired) else {
            return;
        };
        let age = t.saturating_sub(start);
        let next = ray(b.at, b.d, STEP);
        for v in foes(s, team, b.at, 40000.) {
            if b.hit.contains(&v) {
                continue;
            }
            let Some(e) = s.get_entity(v) else { continue };
            let kind = e.kind();
            let q = e.pos();
            if entry(b.at, b.d, STEP, q, 3500. + e.radius() as f64).is_none() {
                continue;
            }
            b.hit.insert(v);
            spell(s, o, v, b.damage, Packet::Orb);
            if s.is_visible(team, v) {
                fx(s, o, "contact", q)
            }
            trace!(
                s,
                o,
                "gleam victim={v} kind={kind:?} age={age} stacks={}",
                self.red.count(t)
            );
        }
        b.at = next;
        fx(
            s,
            o,
            &format!("flight_{}_{}", heading(b.d), (age / 2) % 9),
            next,
        );
        if age < FLIGHT && t >= self.busy && ai::want_blink(s, o, next, self.orb_hero) {
            s.entity_reduce_cooldown(o, SkillSlotV1::Skill, usize::MAX);
        }
        if age >= FLIGHT {
            self.ball = None;
            self.clock.fired = None;
            trace!(s, o, "expired ready={}", self.clock.ready);
        }
    }
    fn area(&mut self, s: &mut Sim, o: usize, team: usize, c: Cast) {
        let t = s.tick();
        let p = here(s, o);
        let stats = power(s, o);
        let land = c == Cast::Throne;
        let active = self.red.count(t) == 2 && !land;
        let mut count = 0;
        if land {
            fx(s, o, "strike", p);
            fx(s, o, "rupture", p);
            sfx(s, o, 7)
        } else {
            sfx(s, o, 4)
        }
        for v in foes(s, team, p, if land { 43000. } else { 35000. }) {
            let Some(e) = s.get_entity(v) else { continue };
            let k = e.kind();
            let h = e.hp().1;
            let champ = k == Some(Kind::Champion);
            spell(
                s,
                o,
                v,
                if land { stats.throne() } else { stats.sweep() },
                if land { Packet::Landing } else { Packet::Waltz },
            );
            if !alive(s, v) || !alive(s, o) {
                continue;
            }
            count += 1;
            if land {
                if !immune(s, v) && !matches!(k, Some(Kind::Epic | Kind::Serpen)) {
                    s.checked_apply_cc(o, v, &CcV1::of_kind(CcKindV1::Bind, 60));
                    if rooted(s, v) {
                        self.binds.insert(v, t + 60);
                        trace!(s, o, "bind victim={v}");
                    }
                }
            } else {
                slow(s, v, 70, 60);
                if active {
                    spell(s, o, v, stats.drain(h, champ) * 3, Packet::Scorch)
                }
            }
        }
        if land && !self.binds.is_empty() {
            sfx(s, o, 8)
        }
        trace!(
            s,
            o,
            "area={} at={p:?} targets={count} active={active} stacks={}",
            c.name(),
            self.red.count(t)
        );
    }
    fn pulse(&mut self, s: &mut Sim, o: usize, team: usize) {
        let p = here(s, o);
        let stats = power(s, o);
        for v in foes(s, team, p, 32000.) {
            let Some(e) = s.get_entity(v) else { continue };
            let kind = e.kind();
            let q = e.pos();
            let hero = kind == Some(Kind::Champion);
            let n = stats.drain(e.hp().1, hero);
            spell(s, o, v, n, Packet::Pulse);
            if s.is_visible(team, v) {
                let mid = ((p.0 + q.0) / 2, (p.1 + q.1) / 2);
                let bucket = (dist(p, q) / 8000.).round().clamp(1., 4.) as usize;
                fx(
                    s,
                    o,
                    &format!("link_{}_{}", heading(dir(q, p)) / 2, bucket),
                    mid,
                );
            }
        }
    }
}
impl State {
    fn step(&mut self, s: &mut Sim, o: usize) {
        let Some(me) = s.get_entity(o) else { return };
        let team = me.team();
        let p = me.pos();
        let t = s.tick();
        if self.reconcile.is_some_and(|at| t >= at) {
            if let Some(cd) = me.cooldown(SkillSlotV1::Skill) {
                let desired = self.clock.ready.saturating_sub(t);
                if cd.remaining > desired {
                    s.entity_reduce_cooldown(o, SkillSlotV1::Skill, cd.remaining - desired);
                }
                trace!(s, o, "cooldown host={} desired={desired}", cd.remaining);
            }
            self.reconcile = None;
        }
        receipts::settle(s, o, self);
        if self.ball.is_some() {
            self.advance(s, o, team, t)
        }
        if let Some((due, c, d)) = self.pending.filter(|a| a.0 <= t) {
            self.pending = None;
            if !blocked(s, o, false) {
                if c == Cast::Gleam {
                    self.clock.launch(due, self.clock.ready);
                    self.orb_credit = false;
                    self.orb_hero = false;
                    let q = ray(p, (if self.body.left { -1. } else { 1. }, 0.), 16000.);
                    self.ball = Some(Flight {
                        at: q,
                        d,
                        damage: power(s, o).orb(),
                        ..Default::default()
                    });

                    line(s, o, 1);
                    sfx(s, o, 1);
                    fx(s, o, &format!("flight_{}_0", heading(d)), q);
                    trace!(s, o, "launch pos={q:?} d={d:?} ready={}", self.clock.ready);
                } else {
                    self.area(s, o, team, c)
                }
            } else {
                trace!(s, o, "cancel {}", c.name());
            }
        }
        if let Some(deadline) = self.clock.due {
            if t + 8 == deadline {
                self.body.pose("land", (0., 0.), deadline + 12);
            }
            if self.clock.land(t) {
                s.entity_remove_buff(o, GUARD);
                for name in SHROUD {
                    s.entity_remove_buff(o, name);
                }
                self.busy = t + 12;
                self.area(s, o, team, Cast::Throne);
            }
        }
        if !alive(s, o) {
            return;
        }
        let active = self.red.count(t) == 2;
        if active != self.displayed {
            if active {
                timed_art(s, o, AURA, 300);
                sfx(s, o, 3)
            } else {
                s.entity_remove_buff(o, AURA);
                s.entity_remove_buff(o, FAST);
            }
            self.displayed = active;
        }
        if active {
            if !has(s, o, FAST) || t % 30 == 0 {
                change_speed(s, o, FAST, 8, 32)
            }
            if visible(s) && !has(s, o, AURA) {
                timed_art(s, o, AURA, 300)
            }
            if self.red.pulse(t) {
                self.pulse(s, o, team)
            }
        }
        self.binds.retain(|&v, end| {
            let keep = t < *end && alive(s, v) && rooted(s, v);
            // One-tick frames follow the actual victim. A cleanse cannot leave a cage.
            if keep && s.is_visible(team, v) {
                let j = (60 - end.saturating_sub(t)).min(8);
                fx(s, o, &format!("root_{j}"), here(s, v))
            }
            keep
        });
        if alive(s, o) {
            self.draw(s, o)
        }
    }
}
impl StableEffectType for Cast {
    fn expected_damage(&self, c: &StatV1) -> (usize, usize) {
        let a = Power::read(1, c.magic_power, c.hp);
        match self {
            Self::Basic => (c.attack, 0),
            Self::Gleam => (0, a.orb()),
            Self::Waltz => (0, a.sweep()),
            Self::Throne => (0, a.throne()),
        }
    }
    fn apply(&self, s: &mut Sim, _: u64, o: usize, input: InputTargetV1) {
        if !alive(s, o) || blocked(s, o, false) {
            return;
        }
        let t = s.tick();
        let k = entity_key_ro(s, o);
        let Some(mut a) = take(k) else { return };
        let p = here(s, o);
        let q = if input.kind == InputTargetKindV1::Target.code() {
            here(s, input.target_id)
        } else {
            (input.x, input.y)
        };
        let d = dir(p, q);
        if !a.legal(*self, t) {
            if *self == Self::Gleam && a.ball.is_none() {
                a.reconcile = Some(t + 1)
            }
            commit(s, k, a);
            return;
        }
        match self {
            Self::Basic => {
                if let (Some(me), Some(v)) = (s.get_entity(o), s.get_entity(input.target_id)) {
                    if input.kind == InputTargetKindV1::Target.code()
                        && v.is_alive()
                        && v.team() != me.team()
                        && v.is_targetable()
                        && dist(p, q) <= 29000. + v.radius() as f64
                    {
                        let ad = me.stat().attack;
                        let id = v.id();
                        a.body.pose("strike", d, t + 12);
                        s.checked_deal_damage(o, id, ad, 0, AttackTypeV1::BaseAttack);
                        fx(s, o, "contact", q);
                        line(s, o, 0);
                        sfx(s, o, 0);
                        trace!(s, o, "basic victim={id}");
                    }
                }
            }
            Self::Gleam if a.ball.is_some() => {
                a.shadow(s, o, t, p);
                if a.ball.is_some() {
                    a.reconcile = Some(t + 1)
                }
            }
            Self::Throne => a.start_throne(s, o, t),
            Self::Waltz | Self::Gleam => {
                let orb = *self == Self::Gleam;
                a.busy = t + 17;
                a.pending = Some((t + 7, *self, d));
                if orb {
                    let cd = s
                        .get_entity(o)
                        .and_then(|e| e.cooldown(SkillSlotV1::Skill))
                        .map_or(600, |c| {
                            if c.remaining > 0 {
                                c.remaining
                            } else {
                                c.cooltime
                            }
                        });
                    a.clock.ready = t + cd;
                    a.body.pose("skill", d, t + 18);
                } else {
                    a.body.pose("skill2", (0., 0.), t + 18);
                    timed_art(s, o, "mlbb_alice_sweep", 18);
                    line(s, o, 2);
                }
                trace!(s, o, "commit {} due={}", self.name(), t + 7);
            }
        }
        if alive(s, o) {
            a.draw(s, o)
        }
        commit(s, k, a);
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
