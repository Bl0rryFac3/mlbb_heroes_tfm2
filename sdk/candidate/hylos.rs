//! Hylos. Timers live in the simulation. Display effects never decide hits.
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
const HERO: &str = "mlbb_hylos";
const RING: &str = "mlbb_hylos_ring";
const READY: &str = "mlbb_hylos_ready";
const SPRINT: &str = "mlbb_hylos_sprint";
const STATS: StatV1 = StatV1 {
    hp: 960,
    attack: 85,
    defence: 36,
    magic_resistance: 28,
    move_speed: 1020,
    hp_regen: 8,
    magic_power: 0,
    stack: 0,
    crit_chance: 0,
};
const GROWTH: StatV1 = StatV1 {
    hp: 115,
    attack: 4,
    defence: 5,
    magic_resistance: 3,
    move_speed: 0,
    hp_regen: 0,
    magic_power: 0,
    stack: 0,
    crit_chance: 0,
};
const VOICES: [&str; 4] = [
    "mlbb_hylos_voice_basic",
    "mlbb_hylos_voice_skill",
    "mlbb_hylos_voice_skill2",
    "mlbb_hylos_voice_ult",
];
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MLBB_HYLOS_TRACE").is_some());
macro_rules! trace{($s:expr,$o:expr,$($t:tt)*)=>{if *TRACE{crate::wlog(format!("[HYLOS] view={} t={} o={} {}",$s.sim_origin().map_or(99,|a|a.kind),$s.tick(),$o,format_args!($($t)*)))}}}
fn line(s: &mut Sim, o: usize, n: usize) {
    if audio::voice_sim_is_audible(s) {
        let ok = audio::play_voice(s, o, VOICES[n]);
        trace!(s, o, "line={} accepted={ok}", n);
    }
}
fn sfx(s: &mut Sim, o: usize, n: usize) {
    if audio::voice_sim_is_audible(s) {
        let sounds = [
            "mlbb_aldous_atk_hit",
            "mlbb_atlas_ejection",
            "mlbb_gusion_sfx_s2_recall",
            "mlbb_atlas_reunion",
        ];
        audio::play_throttled_sfx(s, o, sounds[n], 4600 + n, &InputTargetV1::target(o));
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
            &format!("mlbb_hylos_{name}"),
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
fn targets<'s>(s: &'s Sim, team: usize, p: Point) -> impl Iterator<Item = usize> + 's {
    (0..s.entity_count()).filter_map(move |j| {
        let e = s.entity_at(j)?;
        (e.team() != team
            && eligible(e.kind())
            && e.is_alive()
            && e.is_targetable()
            && distance(p, e.pos()) <= 36000 * 36000)
            .then(|| e.id())
    })
}
#[derive(Default)]
struct State {
    arm: usize,
    skip_ai_toggle: Option<usize>,
    clock: Clock,
    marks: BTreeMap<usize, Stack>,
    road: Option<Field>,
    prev: BTreeMap<usize, Point>,
    marker: String,
    road_tag: String,
    last_cast: [Option<usize>; 4],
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
impl State {
    fn disarm(&mut self, s: &mut Sim, o: usize) {
        self.arm = 0;
        s.entity_remove_buff(o, READY);
        // Removing a speed modifier alone leaves the engine's derived stat cached.
        if s.entity_remove_buff(o, SPRINT) != 0 && s.sim_origin().is_some_and(|origin|
            matches!(SimOriginKindV1::from_code(origin.kind), Some(SimOriginKindV1::ServerPresim | SimOriginKindV1::ClientMatchView))) {
            s.add_buff(o, &BuffV1::timed("mlbb_hylos_sprint_refresh", 1));
        }
    }
    fn arm(&mut self, s: &mut Sim, o: usize) {
        self.arm = s.tick() + 180;
        replace(s, o, BuffV1::timed(READY, 180));
        change_speed(s, o, SPRINT, 50, 7);
        line(s, o, 1);
        trace!(s, o, "armed until={}", self.arm);
    }
    fn basic(&mut self, s: &mut Sim, o: usize, v: usize) {
        let (Some(me), Some(e)) = (s.get_entity(o), s.get_entity(v)) else {
            return;
        };
        if me.team() == e.team() || !e.is_alive() || !e.is_targetable() {
            return;
        }
        let (q, kind, ad, l, ap) = (
            e.pos(),
            e.kind(),
            me.stat().attack,
            me.level(),
            me.stat().magic_power,
        );
        if self.arm > s.tick() && eligible(kind) && has(s, o, READY) {
            self.disarm(s, o);
            let raw = staff(l, ap);
            s.checked_deal_damage(o, v, 0, raw, AttackTypeV1::BaseAttack);
            fx(s, o, "impact", q);
            sfx(s, o, 1);
            let cc = mobile(kind) && !immune(s, v);
            if cc {
                s.checked_entity_knockback(o, v, 1200, 5);
                s.checked_apply_cc(o, v, &CcV1::stun(48));
                fx(s, o, "stun", q);
            }
            trace!(s, o, "empowered target={v} raw={raw} cc={cc}");
        } else {
            s.checked_deal_damage(o, v, ad, 0, AttackTypeV1::BaseAttack);
            line(s, o, 0);
            fx(s, o, "contact", q);
            sfx(s, o, 0);
            trace!(s, o, "basic target={v} raw={ad}");
        }
    }
    fn off(&mut self, s: &mut Sim, o: usize, safety: bool) {
        self.clock.stop(s.tick(), safety);
        s.entity_remove_buff(o, RING);
        if safety {
            sfx(s, o, 2)
        }
        trace!(s, o, "ring off safety={safety}");
    }
    fn pulse(&mut self, s: &mut Sim, o: usize, start: bool) {
        let t = s.tick();
        let Some(me) = s.get_entity(o) else { return };
        let (p, team, (hp, m), l, ap) = (
            me.pos(),
            me.team(),
            me.hp(),
            me.level(),
            me.stat().magic_power,
        );
        if !self.clock.pulse(t) {
            return;
        }
        let list: Vec<_> = targets(s, team, p).collect();
        let left = match bill(hp, m, l, list.len()) {
            Bill::Pay(x) => x,
            Bill::Stop => {
                trace!(s, o, "cutoff hp={hp}/{m}");
                self.off(s, o, true);
                return;
            }
            Bill::Empty => {
                if start {
                    self.off(s, o, false)
                }
                return;
            }
        };
        if !s.entity_set_hp(o, left) {
            self.off(s, o, true);
            return;
        }
        self.clock.last = t;
        if start {
            replace(s, o, BuffV1::named(RING));
            fx(s, o, "open", p);
            line(s, o, 2);
        }
        fx(s, o, "pulse", p);
        trace!(
            s,
            o,
            "ring hp={hp}->{left}/{m} level={l} count={}",
            list.len()
        );
        for i in list {
            let Some(e) = s.get_entity(i) else { continue };
            let kind = e.kind();
            let raw = if kind == Some(Kind::Summon) {
                Stack::default().strike(t, l, ap)
            } else {
                if self.marks.contains_key(&i) && !has(s, i, &self.marker) {
                    self.marks.remove(&i);
                }
                let stack = self.marks.entry(i).or_default();
                let raw = stack.strike(t, l, ap);
                let n = stack.count as i32;
                let mut b = BuffV1::timed(&self.marker, 150);
                if mobile(kind) && !immune(s, i) {
                    b.attack_speed_mult = -4 * n;
                    b.move_speed_mult = -3 * n;
                }
                replace(s, i, b);
                trace!(s, o, "pulse v={i} stacks={n} raw={raw}");
                raw
            };
            s.checked_deal_damage(o, i, 0, raw, AttackTypeV1::Skill);
        }
    }
    fn toggle(&mut self, s: &mut Sim, o: usize) {
        let t = s.tick();
        if self.skip_ai_toggle.is_some_and(|deadline| t <= deadline) {
            trace!(s, o, "ignored redundant stock toggle");
            return;
        }
        if t < self.clock.lock {
            return;
        }
        if self.clock.due.is_some() {
            trace!(s, o, "toggle off by cast");
            self.off(s, o, false)
        } else if self.clock.begin(t) {
            self.pulse(s, o, true)
        }
    }
    fn update_ring(&mut self, s: &mut Sim, o: usize) {
        let t = s.tick();
        if self.clock.due.is_some() {
            if t % 5 == 0 {
                let Some(e) = s.get_entity(o) else { return };
                if targets(s, e.team(), e.pos()).next().is_some() {
                    self.clock.last = t
                } else if t >= self.clock.last + 45 {
                    self.off(s, o, false)
                }
            }
            self.pulse(s, o, false);
        }
        if self.marks.is_empty() || t % 6 != 0 {
            return;
        }
        let show = visible(s);
        let team = s.get_entity(o).map(|e| e.team()).unwrap_or(0);
        self.marks.retain(|&i, st| {
            if st.until <= t || !alive(s, i) || !has(s, i, &self.marker) {
                return false;
            }
            if show && s.is_visible(team, i) {
                if let Some(e) = s.get_entity(i) {
                    let p = e.pos();
                    fx(
                        s,
                        o,
                        ["", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8"][st.count],
                        p,
                    );
                }
            }
            true
        });
    }

    // Some host actions are resubmitted after the initial commit. Keep the
    // first field, its orientation, entry tags and heal schedule intact.
    fn begin_road(&mut self, p: Point, q: Point, now: usize) -> Option<usize> {
        if self
            .road
            .as_ref()
            .is_some_and(|f| now.saturating_sub(f.start) <= 360)
        {
            return None;
        }
        let f = Field::new(p, q, now)?;
        let side = f.side;
        self.road = Some(f);
        self.prev.clear();
        Some(side)
    }
    fn pathway(&mut self, s: &mut Sim, o: usize, q: Point) {
        let Some(e) = s.get_entity(o) else { return };
        let p = e.pos();
        let Some(side) = self.begin_road(p, q, s.tick()) else {
            trace!(s, o, "ignored duplicate or empty path");
            return;
        };
        fx(s, o, &format!("road_{side}"), p);
        line(s, o, 3);
        trace!(s, o, "path anchor={p:?} side={side}");
        self.road_step(s, o, true);
    }
    fn road_step(&mut self, s: &mut Sim, o: usize, opening: bool) {
        let Some(mut f) = self.road else { return };
        let t = s.tick();
        let age = t.saturating_sub(f.start);
        if age > 360 {
            self.road = None;
            self.prev.clear();
            return;
        }
        if !opening && (age == 0 || age % 6 != 0) {
            return;
        }
        let Some(me) = s.get_entity(o) else { return };
        let team = me.team();
        let loc = me.pos();
        if f.heal(t) && f.contains(loc) {
            let (hp, m) = me.hp();
            let n = m * 3 / 100;
            s.checked_heal(o, o, n);
            fx(s, o, "heal", loc);
            trace!(
                s,
                o,
                "heal tick={age} request={n} before={hp} after={}",
                s.get_entity(o).unwrap().hp().0
            );
        }
        if age < 360 {
            for j in 0..s.champion_count() {
                let v = s.champion_id_at(j);
                if v == o {
                    continue;
                }
                let Some(e) = s.get_entity(v) else { continue };
                if !e.is_alive() {
                    self.prev.remove(&v);
                    continue;
                }
                let p = e.pos();
                let same = e.team() == team;
                let prev = self.prev.insert(v, p);
                if !f.contains(p) {
                    continue;
                }
                if same {
                    if prev.is_some_and(|a| f.forward(a, p, 6)) {
                        change_speed(s, v, &self.road_tag, 35, 6);
                        if age % 60 == 0 {
                            trace!(s, o, "forward ally={v}");
                        }
                    }
                } else if e.is_targetable() && !immune(s, v) {
                    let entry = format!("{}_entry", self.road_tag);
                    if opening {
                        replace(s, v, BuffV1::timed(&entry, 60));
                    }
                    let rate = if opening || age < 60 && has(s, v, &entry) {
                        50
                    } else {
                        20
                    };
                    // Keep only the stronger movement penalty. Ring's attack penalty stays intact.
                    let prior = self
                        .marks
                        .get(&v)
                        .filter(|m| m.until > t && has(s, v, &self.marker))
                        .map_or(0, |m| m.count as i32 * 3);
                    change_speed(s, v, &self.road_tag, -(rate - prior).max(0), 6);
                    if age % 60 == 0 {
                        trace!(s, o, "slow enemy={v} pct={} age={age}", rate.max(prior));
                    }
                }
            }
        }
        self.road = if age < 360 { Some(f) } else { None };
    }
    fn step(&mut self, s: &mut Sim, o: usize) {
        let t = s.tick();
        if self.arm > 0 {
            if t >= self.arm || !has(s, o, READY) {
                self.disarm(s, o)
            } else if (self.arm - t) % 6 == 0 {
                change_speed(s, o, SPRINT, speed(self.arm - t), 7)
            }
        }
        self.road_step(s, o, false);
        self.update_ring(s, o);
    }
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
        if let Some(old) = self.key.replace(k) {
            states().remove(&old);
        }
        states().insert(
            k,
            State {
                marker: format!("hylos_rings_{o}"),
                road_tag: format!("hylos_path_{o}"),
                ..Default::default()
            },
        );
        trace!(
            s,
            o,
            "spawn {:?}",
            s.get_entity(o).map(|e| (e.hp(), e.level(), e.team()))
        );
    }
    fn on_dead(&mut self, s: &mut Sim, _: usize) {
        if let Some(k) = self.key.take() {
            if let Some(mut a) = take(k) {
                a.disarm(s, k.entity_id);
                s.entity_remove_buff(k.entity_id, RING);
                for i in a.marks.keys() {
                    s.entity_remove_buff(*i, &a.marker);
                }
            }
        }
    }
    fn on_update(&mut self, s: &mut Sim, _: u64, _: usize, o: usize) {
        let k = entity_key_ro(s, o);
        if let Some(mut a) = take(k) {
            if alive(s, o) && !s.is_end() {
                a.step(s, o);
                commit(s, k, a);
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Cast {
    Basic,
    Order,
    Ring,
    Path,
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
            Self::Order => (0, staff(1, c.magic_power)),
            Self::Ring => (0, 30 + c.magic_power / 5),
            Self::Path => (0, 0),
        }
    }
    fn expected_heal(&self, c: &StatV1) -> usize {
        if *self == Self::Path {
            c.hp * 9 / 100
        } else {
            0
        }
    }
    fn apply(&self, s: &mut Sim, _: u64, o: usize, input: InputTargetV1) {
        let Some(e) = s.get_entity(o) else { return };
        if !e.is_alive() || !e.is_targetable() {
            return;
        }
        let p = e.pos();
        let t = s.tick();
        let k = entity_key_ro(s, o);
        let Some(mut a) = take(k) else { return };
        let slot = *self as usize;
        if a.last_cast[slot] != Some(t) {
            a.last_cast[slot] = Some(t);
            match self {
                Self::Basic => {
                    if input.kind == InputTargetKindV1::Target.code() {
                        a.basic(s, o, input.target_id)
                    }
                }
                Self::Order => a.arm(s, o),
                Self::Ring => a.toggle(s, o),
                Self::Path => {
                    let q = if input.kind == InputTargetKindV1::Target.code() {
                        s.get_entity(input.target_id).map_or(p, |u| u.pos())
                    } else if input.kind == InputTargetKindV1::Dir.code() {
                        (
                            p.0.saturating_add_signed(input.dir_x),
                            p.1.saturating_add_signed(input.dir_y),
                        )
                    } else {
                        (input.x, input.y)
                    };
                    a.pathway(s, o, q)
                }
            }
        }
        commit(s, k, a);
    }
}
fn useful(s: &Sim, o: usize, st: &State) -> bool {
    let Some(e) = s.get_entity(o) else {
        return false;
    };
    let (hp, m) = e.hp();
    if st.clock.due.is_some()
        || s.tick() < st.clock.lock
        || !restart(hp, m, st.clock.stopped)
        || !matches!(bill(hp, m, e.level(), 1), Bill::Pay(_))
    {
        return false;
    }
    let mut n = 0;
    for v in targets(s, e.team(), e.pos()) {
        let Some(u) = s.get_entity(v) else { continue };
        if !s.is_visible(e.team(), v) {
            continue;
        }
        if u.is_champion() {
            return true;
        }
        n += 1;
        if hp * 100 > m * 40 && (n >= 2 || u.hp().0 > e.stat().attack * 2) {
            return true;
        }
    }
    false
}
impl StableAction for Cast {
    fn clone_box(&self) -> Box<dyn StableAction> {
        Box::new(*self)
    }
    fn action_name(&self) -> String {
        self.name().into()
    }
    fn duration(&self) -> usize {
        [25, 12, 12, 24][*self as usize]
    }
    fn cooltime(&self, _: &StatV1, _: usize) -> usize {
        [70, 540, 60, 2160][*self as usize]
    }
    fn cancelable(&self) -> bool {
        *self == Self::Basic
    }
    fn can_use_with_move(&self) -> bool {
        matches!(self, Self::Order | Self::Ring)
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
            range: [24000, 56000, 36000, 100000][*self as usize],
            growth_range: 0,
            start_timing: [12, 1, 1, 9][*self as usize],
            casting: [
                CastingTypeV1::Targeting,
                CastingTypeV1::None,
                CastingTypeV1::None,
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
        if *self != Self::Ring {
            return true;
        }
        let k = entity_key_ro(s, o);
        states().get(&k).is_some_and(|a| useful(s, o, a))
    }
}
struct Ai;
impl StablePlayerAi for Ai {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_hylos_engage".into()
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
            let want_ring = ready(SkillSlotV1::Skill2) && Cast::Ring.can_activate(&s, o);
            // A data-based action can bypass StableAction::can_activate. Only suppress
            // an actual redundant stock S2, never an explicit direct toggle.
            if !want_ring && base.is_some_and(|x| x.kind == InputKindV1::Skill2.code()) {
                if let Some(a) = states().get_mut(&entity_key_ro(&s, o)) {
                    a.skip_ai_toggle = Some(s.tick() + 2);
                }
            }
            let want_staff = ready(SkillSlotV1::Skill);
            let want_road = ready(SkillSlotV1::Ult);
            if !want_ring
                && base.is_some_and(|x| x.kind == InputKindV1::Skill2.code())
                && ready(SkillSlotV1::Attack)
            {
                let p = e.pos();
                let vict = targets(&s, e.team(), p)
                    .filter_map(|i| {
                        let u = s.get_entity(i)?;
                        let d = distance(p, u.pos());
                        (d <= 24000u64.pow(2) && s.is_visible(e.team(), i)).then_some((
                            !u.is_champion(),
                            d,
                            i,
                        ))
                    })
                    .min();
                if let Some((_, _, v)) = vict {
                    return Some(InputV1::action(
                        InputKindV1::Attack,
                        InputTargetV1::target(v),
                    ));
                }
            }
            if !want_ring && !want_staff && !want_road {
                return None;
            }
            let p = e.pos();
            let team = e.team();
            let (hp, max) = e.hp();
            let mut aim = None;
            let mut near = u64::MAX;
            let mut allies = 0;
            for j in 0..s.champion_count() {
                let id = s.champion_id_at(j);
                if id == o {
                    continue;
                }
                let Some(u) = s.get_entity(id) else { continue };
                if !u.is_alive() {
                    continue;
                }
                let d = distance(p, u.pos());
                if u.team() == team {
                    if d <= 80000u64.pow(2) {
                        allies += 1
                    }
                    continue;
                }
                if u.is_targetable() && d < near && d <= 100000u64.pow(2) && s.is_visible(team, id)
                {
                    near = d;
                    aim = Some(u.pos())
                }
            }
            let mut path = None;
            if let Some(q) = aim {
                if want_road && (allies > 0 || hp * 2 <= max || near <= 40000u64.pow(2)) {
                    let dest = base
                        .filter(|x| x.kind == InputKindV1::Move.code() && hp * 100 < max * 40)
                        .map(|x| (x.x, x.y))
                        .filter(|&v| distance(v, q) > near && distance(v, p) > 4000u64.pow(2))
                        .unwrap_or(q);
                    path = Some(InputV1::action(
                        InputKindV1::Ult,
                        InputTargetV1::pos(dest.0, dest.1),
                    ));
                }
            }
            let order = (want_staff && near <= 56000u64.pow(2))
                .then(|| InputV1::action(InputKindV1::Skill, InputTargetV1::default()));
            let ring =
                want_ring.then(|| InputV1::action(InputKindV1::Skill2, InputTargetV1::default()));
            [path, order, ring]
        };
        choices.into_iter().flatten().find(|i| c.is_valid_input(i))
    }
}
pub(crate) fn register(m: &mut StableMod) {
    m.add_champion(Hylos);
    for cast in [Cast::Basic, Cast::Order, Cast::Ring, Cast::Path] {
        m.scoped().add_native_effect(&format!("mlbb_heroes:hylos_{}", cast.name()), cast);
    }
    m.add_native_passive("mlbb_heroes:hylos_passive", Passive::default());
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
struct Hylos;
impl StableChampion for Hylos {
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
            ChampionTagV1::Cc,
            ChampionTagV1::Heal,
            ChampionTagV1::Tank,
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
        Box::new(Cast::Order)
    }
    fn skill2(&self) -> Box<dyn StableAction> {
        Box::new(Cast::Ring)
    }
    fn ult(&self) -> Option<Box<dyn StableAction>> {
        Some(Box::new(Cast::Path))
    }
    fn passive(&self) -> Option<Box<dyn StablePassive>> {
        Some(Box::new(Passive::default()))
    }
    fn lane_prior(&self) -> Option<Vec<(LaneV1, usize)>> {
        Some(vec![
            (LaneV1::Support, 100),
            (LaneV1::Top, 25),
            (LaneV1::Jungle, 5),
            (LaneV1::Mid, 5),
            (LaneV1::Bottom, 5),
        ])
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    #[test]
    fn pathway_resubmission_at_five_ticks_keeps_first_heading_and_six_heals() {
        let mut a = State::default();
        let p = (252887, 707119);
        let q = (302887, 657119);
        assert_eq!(a.begin_road(p, p, 12011), None);
        assert_eq!(a.begin_road(p, (302887, 707119), 12012), Some(0));
        assert_eq!(a.begin_road(p, q, 12017), None);
        assert_eq!(a.road.as_ref().unwrap().side, 0);
        let times: Vec<_> = (12012..=12380)
            .filter(|&t| a.road.as_mut().unwrap().heal(t))
            .collect();
        assert_eq!(times, [12072, 12132, 12192, 12252, 12312, 12372]);
        assert_eq!(a.begin_road(p, q, 12012 + 2160), Some(14));
    }
    #[test]
    fn cooldowns_ranges_and_commits_match_tracks() {
        for (slot, cd, range, lock, at) in [
            (Cast::Basic, 70, 24000, 25, 12),
            (Cast::Order, 540, 56000, 12, 1),
            (Cast::Ring, 60, 36000, 12, 1),
            (Cast::Path, 2160, 100000, 24, 9),
        ] {
            let ef = slot.effect().unwrap();
            assert_eq!(slot.cooltime(&STATS, 1), cd);
            assert_eq!(ef.range, range);
            assert_eq!(slot.duration(), lock);
            assert_eq!(ef.start_timing, at);
            assert!(at < lock);
        }
    }
    #[test]
    fn target_kinds() {
        for k in [
            Kind::Champion,
            Kind::Minion,
            Kind::Summon,
            Kind::Epic,
            Kind::Serpen,
            Kind::Jungle,
        ] {
            assert!(eligible(Some(k)))
        }
        assert!(!eligible(None));
        assert!(!mobile(Some(Kind::Epic)));
        assert!(!mobile(Some(Kind::Serpen)));
        assert!(mobile(Some(Kind::Champion)));
    }
    #[test]
    fn no_discount_from_growth_only() {
        for l in 1..=12 {
            assert_eq!(price(l, STATS.hp + (l - 1) * GROWTH.hp), 9 + l);
        }
    }
    #[test]
    fn fixed_anchor_all_headings() {
        let p = (500000u64, 500000u64);
        for i in 0..16 {
            let angle = i as f64 * std::f64::consts::PI / 8.;
            let q = (
                (p.0 as f64 + angle.cos() * 60000.) as u64,
                (p.1 as f64 + angle.sin() * 60000.) as u64,
            );
            let f = Field::new(p, q, 30).unwrap();
            assert_eq!(f.side, i);
            assert!(f.contains(q));
            assert_eq!(f.center, p);
            assert!(f.forward(p, q, 6));
            assert!(!f.forward(q, p, 6));
        }
    }
    #[test]
    fn exact_radius() {
        let p = (50000, 50000);
        for d in [35999, 36000, 36001] {
            assert_eq!(distance(p, (50000 - d, 50000)) <= 36000 * 36000, d <= 36000)
        }
    }
    #[test]
    fn paid_hits_across_cast_and_update() {
        let mut state = State::default();
        assert!(state.clock.begin(100));
        let mut paid = 0;
        for t in 100..580 {
            for _ in 0..2 {
                if state.clock.pulse(t) {
                    paid += 1
                }
            }
        }
        assert_eq!(paid, 8);
        state.clock.stop(580, false);
        assert!(!state.clock.pulse(580));
        assert!(!state.clock.begin(581));
        assert!(state.clock.begin(640));
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
