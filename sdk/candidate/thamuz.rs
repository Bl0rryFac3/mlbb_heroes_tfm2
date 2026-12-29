//! Thamuz. Timers live in the simulation. Display effects never decide hits.
mod rules;
use crate::{audio, entity_key_ro, EntityKey};
use mod_api_stable::*;
use rules::*;
use std::{
    collections::{BTreeSet, HashMap},
    sync::{LazyLock, Mutex, MutexGuard},
};
type Sim<'a> = StableSim<'a>;
type Kind = EntityKindV1;
const HERO: &str = "mlbb_thamuz";
const STATS: StatV1 = StatV1 {
    hp: 870,
    attack: 104,
    defence: 31,
    magic_resistance: 23,
    move_speed: 1060,
    hp_regen: 7,
    magic_power: 0,
    stack: 0,
    crit_chance: 0,
};
const GROWTH: StatV1 = StatV1 {
    hp: 103,
    attack: 6,
    defence: 4,
    magic_resistance: 3,
    move_speed: 4,
    hp_regen: 0,
    magic_power: 0,
    stack: 0,
    crit_chance: 0,
};
const VOICES: [&str; 4] = [
    "mlbb_thamuz_voice_basic",
    "mlbb_thamuz_voice_skill",
    "mlbb_thamuz_voice_skill2",
    "mlbb_thamuz_voice_ult",
];
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_THAMUZ_TRACE").is_some());
macro_rules! trace{($s:expr,$o:expr,$($t:tt)*)=>{if *TRACE{crate::wlog(format!("[THAMUZ] view={} t={} o={} {}",$s.sim_origin().map_or(99,|a|a.kind),$s.tick(),$o,format_args!($($t)*)))}}}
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
            &format!("mlbb_thamuz_{name}"),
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
            "contact", "throw", "recall", "catch", "trample", "flare", "lava", "heal", "swing",
            "warning",
        ];
        audio::play_throttled_sfx(
            s,
            o,
            &format!("mlbb_thamuz_{}", names[n]),
            5000 + n,
            &InputTargetV1::target(o),
        );
    }
}
fn slow(s: &mut Sim, v: usize, n: i32, d: usize) {
    if immune(s, v) {
        return;
    }
    const ID: &str = "mlbb_thamuz_slow";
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
    resume: Option<(&'static str, usize, usize)>,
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
        if self.meter == n
            && n.is_none_or(|v| s.tick() % 30 != 0 || has(s, o, &format!("mlbb_thamuz_meter_{v}")))
        {
            return;
        }
        if let Some(m) = self.meter {
            s.entity_remove_buff(o, &format!("mlbb_thamuz_meter_{m}"));
        }
        self.meter = n;
        if let Some(m) = n {
            s.add_buff(o, &BuffV1::timed(&format!("mlbb_thamuz_meter_{m}"), 300))
        }
    }
    fn draw(&mut self, s: &mut Sim, o: usize, held: Option<usize>, away: bool, charged: bool) {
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
            self.action = Some((if charged { "enhanced" } else { "attack" }, t + 20))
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

        let suffix = if away
            && matches!(
                tag,
                "idle" | "run" | "attack" | "strike" | "hit" | "ult" | "jump"
            ) {
            "empty"
        } else {
            ""
        };
        // A catch changes the art without restarting a jump or active swing.
        let until = self.action.map_or(self.hurt, |(_, end)| end);
        if !away && self.drawn.contains(&format!("_{tag}empty")) {
            let times: &[usize] = match tag {
                "jump" => &[2, 2, 2, 3, 3, 2, 3, 3, 4],
                "ult" => &[2; 9],
                "hit" => &[1; 9],
                "strike" => &[1, 1, 2, 1, 1, 2, 1, 1, 2],
                "attack" => &[2, 2, 2, 2, 1, 1, 2, 1, 1, 2, 1, 1, 2],
                _ => &[],
            };
            let left = until.saturating_sub(t);
            if !times.is_empty() && left > 0 {
                let index = (0..times.len())
                    .rev()
                    .find(|&j| times[j..].iter().sum::<usize>() >= left)
                    .unwrap_or(0);
                self.resume = Some((tag, until, index));
            }
        }
        let name = if let Some((_, _, j)) = self
            .resume
            .filter(|&(pose, end, n)| pose == tag && until == end && n > 0 && !away)
        {
            format!("mlbb_thamuz_body_{tag}{j}{side}")
        } else {
            format!("mlbb_thamuz_body_{tag}{suffix}{side}")
        };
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

                for tag in [
                    FAST,
                    FORM,
                    AURA,
                    "mlbb_thamuz_retrieve",
                    "mlbb_thamuz_ignite",
                    "mlbb_thamuz_heal",
                ] {
                    s.entity_remove_buff(o, tag);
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
            } else {
                receipts::discard(k);
                trace!(s, o, "retired");
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Cast {
    Basic,
    Throw,
    Jump,
    Inferno,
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
        [20, 18, 24, 18][*self as usize]
    }
    fn cooltime(&self, _: &StatV1, _: usize) -> usize {
        [60, 300, 480, 2400][*self as usize]
    }
    fn cancelable(&self) -> bool {
        *self == Self::Basic
    }
    fn can_use_with_move(&self) -> bool {
        matches!(self, Self::Inferno)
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
            range: [24000, 84000, 55000, 30000][*self as usize],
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
    m.add_champion(Thamuz);
    for cast in [Cast::Basic, Cast::Throw, Cast::Jump, Cast::Inferno] {
        m.scoped().add_native_effect(&format!("mlbb_heroes:thamuz_{}", cast.name()), cast);
    }
    m.add_native_passive("mlbb_heroes:thamuz_passive", Passive::default());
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
struct Thamuz;
impl StableChampion for Thamuz {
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
        ChampionCategoryV1::Melee
    }
    fn tags(&self) -> Vec<ChampionTagV1> {
        vec![
            ChampionTagV1::Ad,
            ChampionTagV1::Melee,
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
        Box::new(Cast::Throw)
    }
    fn skill2(&self) -> Box<dyn StableAction> {
        Box::new(Cast::Jump)
    }
    fn ult(&self) -> Option<Box<dyn StableAction>> {
        Some(Box::new(Cast::Inferno))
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
mod receipts;
use receipts::{strike, Packet};
const FAST: &str = "mlbb_thamuz_haste";
const FORM: &str = "mlbb_thamuz_inferno";
const AURA: &str = "mlbb_thamuz_aura";
fn art(s: &mut Sim, o: usize, tag: &str, n: usize) {
    if visible(s) {
        replace(s, o, BuffV1::timed(tag, n))
    }
}
fn power(s: &Sim, o: usize) -> Power {
    s.get_entity(o).map_or(Power::default(), |e| {
        Power::read(e.level(), e.stat().attack, e.hp().1)
    })
}
enum Leg {
    Out(Point),
    Park(usize),
    Back,
}
struct Blades {
    id: u64,
    born: usize,
    at: Point,
    leg: Leg,
    stats: Power,
    hits: BTreeSet<usize>,
}
struct Leap {
    from: Point,
    to: Point,
    start: usize,
    throw: Option<u64>,
}
#[derive(Default)]
struct State {
    body: Body,
    serial: u64,
    pair: Option<Blades>,
    jump: Option<Leap>,
    reset: Reset,
    rage: Rage,
    pending: Option<(usize, Cast, Point)>,
    busy: usize,
    lava: Vec<(usize, Point, usize)>,
    form: Option<(usize, Power)>,
    next_heal: usize,
    last: usize,
    after_expiry: Option<usize>,
}
impl State {
    fn legal(&self, c: Cast, t: usize) -> bool {
        self.pending.is_none()
            && t >= self.busy
            && self.jump.is_none()
            && match c {
                Cast::Throw => self.pair.is_none(),
                Cast::Inferno => self.form.is_none(),
                _ => true,
            }
    }
    fn draw(&mut self, s: &mut Sim, o: usize) {
        let away = self.pair.is_some();
        let ready = self.rage.ready > s.tick();
        let tag = self.rage.chance() + if ready { 1 } else { 0 };
        self.body.draw(s, o, Some(tag), away, ready && !away)
    }
    fn award(&mut self, s: &mut Sim, o: usize, id: u64, land: bool) {
        if self.reset.event(id, land) {
            let cd = s
                .get_entity(o)
                .and_then(|e| e.cooldown(SkillSlotV1::Skill))
                .map_or(0, |x| x.remaining);
            let ok = cd > 0 && s.entity_reduce_cooldown(o, SkillSlotV1::Skill, cd);
            trace!(s, o, "reset={id} remaining={cd} ok={ok}");
        }
    }
    fn catch(&mut self, s: &mut Sim, o: usize, id: u64) {
        s.entity_remove_buff(o, FAST);
        self.rage.catch(s.tick(), id);
        art(s, o, "mlbb_thamuz_retrieve", 6);
        sfx(s, o, 3);
        self.award(s, o, id, false);
        trace!(s, o, "catch={id}");
    }
    fn cast(&mut self, s: &mut Sim, o: usize, team: usize, c: Cast, q: Point) {
        let t = s.tick();
        let p = here(s, o);
        let stats = power(s, o);
        match c {
            Cast::Throw => {
                self.serial += 1;
                let end = ray(p, dir(p, q), dist(p, q).clamp(6000., 84000.));
                self.pair = Some(Blades {
                    id: self.serial,
                    born: t,
                    at: p,
                    leg: Leg::Out(end),
                    stats,
                    hits: Default::default(),
                });
                change_speed(s, o, FAST, 25, 240);
                line(s, o, 1);
                sfx(s, o, 1);
                trace!(s, o, "throw={} from={p:?} to={end:?}", self.serial);
            }
            Cast::Jump => {
                let z = ray(p, dir(p, q), dist(p, q).min(55000.));
                let grid = terrain(s);
                let Some(to) = (2..=10)
                    .rev()
                    .map(|i| ray(p, dir(p, z), dist(p, z) * i as f64 / 10.))
                    .find(|&r| clear(&grid, r))
                else {
                    return;
                };
                let id = self.pair.as_mut().and_then(|b| {
                    if matches!(b.leg, Leg::Back) {
                        None
                    } else {
                        b.leg = Leg::Back;
                        Some(b.id)
                    }
                });
                self.reset.lift(id);
                self.jump = Some(Leap {
                    start: t,
                    from: p,
                    to,
                    throw: id,
                });
                line(s, o, 2);
                trace!(s, o, "lift={id:?} from={p:?} to={to:?}");
            }
            Cast::Inferno => {
                let gain = stats.hp();
                let old = s.get_entity(o).unwrap().hp();
                let mut b = BuffV1::timed(FORM, 542);
                b.hp = gain as i32;
                b.attack_speed_mult = 50;
                replace(s, o, b);
                let now = s.get_entity(o).unwrap().hp();
                let missing = gain.saturating_sub(now.0.saturating_sub(old.0));
                if missing > 0 {
                    s.checked_heal(o, o, missing);
                }
                self.form = Some((t, stats));
                self.rage.extra = 50;
                self.next_heal = t;
                line(s, o, 3);
                sfx(s, o, 5);
                art(s, o, "mlbb_thamuz_ignite", 10);
                if s.get_entity(o).is_some_and(|u| u.hp().0 > old.0) {
                    art(s, o, "mlbb_thamuz_heal", 12);
                }
                fx(s, o, "burst", p);
                art(s, o, AURA, 540);
                trace!(
                    s,
                    o,
                    "inferno hp={old:?} buff={now:?} gain={gain} after={:?}",
                    s.get_entity(o).unwrap().hp()
                );
                for v in foes(s, team, p, 30000.) {
                    strike(s, o, v, stats.burst(), Packet::Other)
                }
            }
            _ => {}
        }
    }
    fn leap(&mut self, s: &mut Sim, o: usize, team: usize) {
        let Some(j) = self.jump.take() else { return };
        let dt = s.tick().saturating_sub(j.start);
        let q = ray(
            j.from,
            dir(j.from, j.to),
            dist(j.from, j.to) * dt.min(10) as f64 / 10.,
        );
        let grid = terrain(s);
        if blocked(s, o, true) || !clear(&grid, q) || !s.entity_set_pos(o, q.0, q.1) {
            self.reset.cancel();
            self.body.action = None;
            trace!(s, o, "jump interrupted");
            return;
        }
        if dt < 10 {
            self.jump = Some(j);
            return;
        }
        let p = here(s, o);
        if dist(p, j.to) > 2500. {
            self.reset.cancel();
            return;
        }
        fx(s, o, "land", p);
        sfx(s, o, 4);
        let n = power(s, o).land();
        for v in foes(s, team, p, 25000.) {
            strike(s, o, v, n, Packet::Other);
            slow(s, v, 25, 120)
        }
        trace!(s, o, "land={:?} p={p:?}", j.throw);
        if let Some(id) = j.throw {
            self.award(s, o, id, true)
        }
    }
    fn blades(&mut self, s: &mut Sim, o: usize, team: usize) {
        let Some(mut b) = self.pair.take() else {
            return;
        };
        let t = s.tick();
        let p = here(s, o);
        if let Leg::Park(start) = b.leg {
            let age = t.saturating_sub(start);
            if dist(b.at, p) <= 8000. {
                self.catch(s, o, b.id);
                return;
            }
            let early = dist(b.at, p) > 110000.
                || (!blocked(s, o, false) && ai::recall(s, team, p, b.at, age));
            if !early && spin_due(age) {
                let victims = foes(s, team, b.at, 16000.);
                trace!(s, o, "spin={} age={age} count={}", b.id, victims.len());
                for v in victims {
                    strike(s, o, v, b.stats.spin(), Packet::Scythe);
                    slow(s, v, 30, 32)
                }
            }
            if early || age >= 120 {
                b.leg = Leg::Back;
                sfx(s, o, 2);
                trace!(s, o, "recall={} age={age}", b.id)
            }
        }
        match b.leg {
            Leg::Out(end) => {
                let d = dir(b.at, end);
                let len = dist(b.at, end).min(7000.);
                let mut contact = None;
                for j in 0..s.champion_count() {
                    let Some(e) = s.get_entity(s.champion_id_at(j)) else {
                        continue;
                    };
                    if !e.is_alive() || !e.is_targetable() || e.team() == team {
                        continue;
                    }
                    if let Some(x) = entry(b.at, d, len, e.pos(), 5000. + e.radius() as f64) {
                        if contact.is_none_or(|(a, _)| x < a) {
                            contact = Some((x, e.pos()))
                        }
                    }
                }
                let at_end = dist(b.at, end) <= 7000.;
                b.at = ray(b.at, d, len);
                if at_end || contact.is_some() {
                    if let Some((_, center)) = contact {
                        let after = ray(center, d, 5000.);
                        if clear(&terrain(s), after) && dist(p, after) < 90000. {
                            b.at = after
                        } else {
                            b.at = center
                        }
                    }
                    b.leg = Leg::Park(t);
                    let victims = foes(s, team, b.at, 16000.);
                    trace!(s, o, "park={} at={:?} count={}", b.id, b.at, victims.len());
                    for v in victims {
                        strike(s, o, v, b.stats.impact(), Packet::Scythe);
                        slow(s, v, 30, 32)
                    }
                } else if visible(s) {
                    fx(
                        s,
                        o,
                        &format!("flight_{}_{}", heading(d) / 2, ((t - b.born) % 12) * 9 / 12),
                        b.at,
                    )
                }
            }
            Leg::Back => {
                let d = dir(b.at, p);
                let gap = dist(b.at, p);
                let len = gap.min(10000.);
                let next = ray(b.at, d, len);
                if len > 1. {
                    for v in foes(s, team, b.at, 40000.) {
                        let Some(e) = s.get_entity(v) else { continue };
                        let q = e.pos();
                        if entry(b.at, d, len, q, 5000. + e.radius() as f64).is_none()
                            || !b.hits.insert(v)
                        {
                            continue;
                        }
                        let can_pull =
                            !matches!(e.kind(), Some(Kind::Epic | Kind::Serpen)) && !immune(s, v);
                        strike(s, o, v, b.stats.impact() / 2, Packet::Scythe);
                        let speed = ((dist(q, p) - 3000.).max(0.) / 4.).min(2000.) as usize;
                        let pull = can_pull && speed > 0 && alive(s, v) && {
                            let g = terrain(s);
                            (1..=4).all(|i| clear(&g, ray(q, dir(q, p), (speed * i) as f64)))
                                && s.checked_entity_pull(o, v, speed, 4)
                        };
                        if pull {
                            fx(s, o, &format!("pull_{}", heading(dir(q, p)) / 2), q)
                        }
                        trace!(s, o, "cross={} v={v} pull={pull}", b.id)
                    }
                }
                b.at = next;
                if gap <= 10000. {
                    self.catch(s, o, b.id);
                    return;
                }
                if visible(s) {
                    fx(
                        s,
                        o,
                        &format!("flight_{}_{}", heading(d) / 2, ((t - b.born) % 12) * 9 / 12),
                        b.at,
                    )
                }
            }
            _ => {}
        }
        if let Leg::Park(start) = b.leg {
            if visible(s) {
                fx(
                    s,
                    o,
                    &format!("park_{}", ((t - start) * 18 / 30) % 18),
                    b.at,
                )
            }
        }
        self.pair = Some(b)
    }
    fn step(&mut self, s: &mut Sim, o: usize) {
        let t = s.tick();
        let team = s.get_entity(o).unwrap().team();
        if t < self.last {
            receipts::discard(entity_key_ro(s, o));
            *self = Self::default();
        }
        self.last = t;
        if self.after_expiry.is_some_and(|u| t >= u) {
            trace!(s, o, "after expiry={:?}", s.get_entity(o).unwrap().hp());
            self.after_expiry = None
        }
        receipts::settle(s, o, self);
        if let Some((due, c, q)) = self.pending {
            if blocked(s, o, c == Cast::Jump) {
                self.pending = None;
                self.body.action = None;
            } else if due <= t {
                self.pending = None;
                self.cast(s, o, team, c, q)
            }
        }
        self.leap(s, o, team);
        self.blades(s, o, team);
        self.lava.retain(|&(due, p, n)| {
            if t < due {
                return true;
            }
            fx(s, o, "erupt", p);
            sfx(s, o, 6);
            let victims = foes(s, team, p, 13000.);
            trace!(s, o, "eruption={p:?} hits={} raw={n}", victims.len());
            for v in victims {
                strike(s, o, v, n, Packet::Lava)
            }
            false
        });
        if let Some((start, stats)) = self.form {
            let age = t.saturating_sub(start);
            if pulse_due(age) {
                let victims = foes(s, team, here(s, o), 30000.);
                trace!(s, o, "pulse={age} count={}", victims.len());
                for v in victims {
                    strike(s, o, v, stats.pulse(), Packet::Other)
                }
            }
            if age >= 540 {
                self.form = None;
                self.after_expiry = Some(t + 2);
                s.entity_remove_buff(o, AURA);
                let hp = s.get_entity(o).unwrap().hp();
                s.entity_remove_buff(o, FORM);
                // Force the host to refresh derived stats on removal before restoring
                // current HP. Keep intervening combat damage, cap only excess health.
                s.add_buff(o, &BuffV1::timed("mlbb_thamuz_refresh", 1));
                let new = s.get_entity(o).unwrap().hp();
                if hp.0 > 0 && new.1 > 0 && hp.0.min(new.1) != new.0 {
                    s.entity_set_hp(o, hp.0.min(new.1));
                }
                trace!(
                    s,
                    o,
                    "expire={hp:?} now={:?}",
                    s.get_entity(o).unwrap().hp()
                );
            }
        }
        if alive(s, o) {
            self.draw(s, o)
        }
    }
}
impl StableEffectType for Cast {
    fn expected_damage(&self, c: &StatV1) -> (usize, usize) {
        let a = Power::read(1, c.attack, c.hp);
        (
            match self {
                Self::Basic => c.attack,
                Self::Throw => a.impact(),
                Self::Jump => a.land(),
                Self::Inferno => a.burst(),
            },
            0,
        )
    }
    fn apply(&self, s: &mut Sim, _: u64, o: usize, input: InputTargetV1) {
        if !alive(s, o) || blocked(s, o, *self == Cast::Jump) {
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
        if a.legal(*self, t) {
            if *self == Cast::Basic {
                if let (Some(me), Some(v)) = (s.get_entity(o), s.get_entity(input.target_id)) {
                    if input.kind == InputTargetKindV1::Target.code()
                        && v.is_alive()
                        && v.is_targetable()
                        && me.team() != v.team()
                        && dist(p, q) <= 26000. + v.radius() as f64
                    {
                        let id = v.id();
                        let kind = v.kind();
                        let stats = power(s, o);
                        let armed = a.pair.is_none();
                        let charge = (armed && a.rage.ready > t).then_some(a.rage.serial);
                        a.body.pose(
                            if charge.is_some() { "cleave" } else { "strike" },
                            d,
                            t + 12,
                        );
                        line(s, o, 0);
                        sfx(s, o, 8);
                        let packet = if eligible(kind) {
                            Packet::Basic(armed, charge, q, stats)
                        } else {
                            Packet::Other
                        };
                        strike(s, o, id, stats.ad, packet);
                        trace!(s, o, "basic={id} armed={armed} ready={charge:?}");
                    }
                }
            } else {
                let (tag, delay, lock) = match self {
                    Self::Throw => ("skill", 7, 17),
                    Self::Jump => ("jump", 3, 23),
                    _ => ("ult", 7, 17),
                };
                a.busy = t + lock;
                a.pending = Some((t + delay, *self, q));
                a.body.pose(
                    tag,
                    if *self == Cast::Inferno { (0., 0.) } else { d },
                    t + lock,
                );
            }
        }
        commit(s, k, a)
    }
}
#[cfg(test)]
mod host_tests;

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
