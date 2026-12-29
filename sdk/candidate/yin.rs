//! Hero 51. The host owns a single champion throughout the duel. We keep
//! deadlines per simulation copy and never hold a mutex across a host call.
use crate::{
    domain::{self, DomainOps},
    duel_contacts::Scoped,
    EntityKey,
};
use mod_api_stable::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};
mod ai;
mod arena;
mod combat;
mod protect;
mod transit;
mod visual;
mod voice;
pub(crate) use arena::read_sites;
use arena::*;
use combat::*;
pub(crate) use transit::{after_producers, move_victim};
use visual::*;
type Point = (u64, u64);
type Dir = (f64, f64);
const ID: &str = "mlbb_yin";
const GUARD: &str = "mlbb_yin_guard";
const HASTE: &str = "mlbb_yin_momentum";
const ARMOR: &str = "mlbb_yin_lieh_defence";
const IMMUNE: &str = "mlbb_yin_frenzy";
const SLOTS: [SkillSlotV1; 2] = [SkillSlotV1::Skill, SkillSlotV1::Skill2];

#[derive(Clone, Copy, Default)]
struct State {
    visual: Body,
    voices: voice::Voices,
    landing: Option<(usize, Point, Point)>,
    reveal_refresh: bool,
    held_return: Option<(usize, Point)>,
    charge: usize,
    line: Option<(usize, Dir)>,
    dash: Option<Dash>,
    warning: Option<(usize, usize)>,
    duel: Option<Duel>,
    carry: usize,
    frenzy: Option<(usize, Dir)>,
    frenzy_heal: usize,
    cancel: bool,
    normal: [usize; 2],
    enhanced: [usize; 2],
    busy: usize,
    interrupted: bool,
}
impl State {
    fn lieh(&self) -> bool {
        self.duel.is_some() || self.carry > 0
    }
    fn clocks(&self) -> [usize; 2] {
        if self.lieh() {
            self.enhanced
        } else {
            self.normal
        }
    }
    fn clear_actions(&mut self, s: &mut StableSim, id: usize) {
        let key = crate::entity_key_ro(s, id);
        states().pending.remove(&key);
        self.line = None;
        self.dash = None;
        self.charge = 0;
        self.frenzy = None;
        self.busy = 0;
        self.cancel = false;
        self.visual.action = None;
        for key in [IMMUNE, HASTE, GUARD] {
            s.entity_remove_buff(id, key);
        }
    }
}
#[derive(Default)]
struct Store {
    watches: HashMap<EntityKey, transit::Watch>,
    pending: HashMap<EntityKey, Vec<Receipt>>,
    actors: HashMap<EntityKey, State>,
    kills: HashMap<EntityKey, (usize, usize)>,
}
static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);
fn states() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|p| p.into_inner())
}
fn trace(s: &StableSim, id: usize, what: impl std::fmt::Display) {
    if std::env::var_os("MLBB_YIN_TRACE").is_some() {
        crate::wlog(format!(
            "YIN {:?} t={} id={id} {what}",
            s.sim_origin().map(|v| v.kind),
            s.tick()
        ));
    }
}
fn alive(s: &StableSim, id: usize) -> bool {
    s.get_entity(id).is_some_and(|e| e.is_alive())
}
fn at(s: &StableSim, id: usize) -> Option<Point> {
    s.get_entity(id).map(|e| e.pos())
}
fn replace(s: &mut StableSim, id: usize, b: BuffV1) {
    s.entity_remove_buff(id, b.name());
    s.add_buff(id, &b);
}
fn has(s: &StableSim, id: usize, key: &str) -> bool {
    s.get_entity(id)
        .is_some_and(|e| (0..e.buff_count()).any(|i| e.buff_at(i).is_some_and(|b| b.name() == key)))
}
fn immune(s: &StableSim, id: usize) -> bool {
    s.get_entity(id)
        .is_none_or(|e| (0..e.buff_count()).any(|i| e.buff_at(i).is_some_and(|b| b.cc_immune)))
}
fn real(s: &StableSim, id: usize) -> bool {
    (0..s.player_count()).any(|i| {
        s.player_at(i)
            .and_then(|p| p.champion())
            .is_some_and(|e| e.id() == id)
    })
}
fn slot(s: &StableSim, id: usize, which: SkillSlotV1) -> usize {
    s.get_entity(id)
        .and_then(|e| e.cooldown(which))
        .map_or(0, |x| x.remaining)
}
fn shorten(s: &mut StableSim, id: usize, which: SkillSlotV1, to: usize) {
    let cut = slot(s, id, which).saturating_sub(to);
    if cut > 0 {
        s.entity_reduce_cooldown(id, which, cut);
    }
}
fn sync(s: &mut StableSim, id: usize, st: &State) {
    for (which, due) in SLOTS.into_iter().zip(st.clocks()) {
        shorten(s, id, which, due.saturating_sub(s.tick()));
    }
}
fn solo(s: &StableSim, id: usize) -> bool {
    let Some(me) = s.get_entity(id) else {
        return false;
    };
    !(0..s.player_count())
        .filter_map(|i| s.player_at(i)?.champion())
        .any(|p| {
            p.id() != id
                && p.is_alive()
                && p.team() == me.team()
                && domain::allow(s, id, p.id(), "ally")
                && dist(p.pos(), me.pos()) <= 70000.
        })
}
pub(crate) fn suppressed(s: &StableSim, id: usize) {
    if immune(s, id) {
        return;
    }
    let Some(e) = s.get_entity(id) else { return };
    let has_cc =
        |k: CcKindV1| (0..e.cc_count()).any(|i| e.cc_at(i).is_some_and(|c| c.kind == k.code()));
    if has_cc(CcKindV1::Stun) && has_cc(CcKindV1::Bind) {
        let key = crate::entity_key_ro(s, id);
        if let Some(st) = states().actors.get_mut(&key) {
            if st.warning.is_some() {
                st.interrupted = true;
            }
        }
    }
}
#[derive(Default)]
struct Yin {
    key: Option<EntityKey>,
}
impl StablePassive for Yin {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(Self::default())
    }
    fn on_spawn(&mut self, s: &mut StableSim, _: usize, id: usize) {
        let key = crate::entity_key(s, id);
        let mut st = State::default();
        st.visual.last = at(s, id).unwrap_or_default();
        st.visual.left = s.get_entity(id).is_some_and(|e| e.team() != 0);
        let mut m = states();
        if let Some(old) = self.key.replace(key) {
            m.actors.remove(&old);
            m.watches.remove(&old);
            m.pending.remove(&old);
            m.kills.remove(&old);
        }
        m.actors.insert(key, st);
        drop(m);
        trace(s, id, "spawn");
    }
    fn on_attack(&mut self, s: &mut StableSim, _: usize, id: usize, v: usize, amount: &mut usize) {
        // A pre-existing basic can resolve after entry. Use the owner-side
        // damage callback only for an actual neutral across the boundary.
        if neutral(s.get_entity(v).and_then(|e| e.kind())) && domain::inside(s, id) {
            *amount = 0;
            return;
        }
        record(s, id, v, *amount);
    }
    fn on_damaged(&mut self, s: &mut StableSim, _: usize, id: usize, _: usize, d: usize) {
        if d == 0 {
            return;
        }
        let k = crate::entity_key_ro(s, id);
        let t = s.tick();
        if let Some(st) = states().actors.get_mut(&k) {
            if st.busy <= t && st.frenzy.is_none() && st.warning.is_none() {
                st.visual.pose("hit", t, 9);
            }
        }
    }
    fn on_kill(&mut self, s: &mut StableSim, _: usize, id: usize, victim: usize) {
        let key = crate::entity_key_ro(s, id);
        let t = s.tick();
        states().kills.insert(key, (victim, t));
    }
    fn on_dead(&mut self, s: &mut StableSim, _: usize) {
        if let Some(k) = self.key {
            states().pending.remove(&k);
            let old = states().actors.get(&k).copied();
            if let Some(mut st) = old {
                let id = k.entity_id;
                let pos = at(s, id).unwrap_or(st.visual.last);
                death(s, id, pos, st.lieh(), st.visual.left);
                if st.duel.is_some() {
                    exit(s, id, &mut st, false);
                }
                st.clear_actions(s, id);
                st.reveal_refresh = false;
                st.held_return = None;
                st.landing = None;
                st.warning = None;
                st.carry = 0;
                st.voices = voice::Voices::default();
                states().actors.insert(k, st);
            }
            states().watches.remove(&k);
        }
    }
}
#[derive(Clone, Copy)]
struct Cast(usize);
impl StableEffectType for Cast {
    fn expected_damage(&self, x: &StatV1) -> (usize, usize) {
        (
            match self.0 {
                0 => x.attack,
                1 => 18 + x.attack * 140 / 100 + 65 + x.attack * 85 / 100,
                2 => 42 + x.attack * 50 / 100 + 52 + x.attack * 65 / 100,
                _ => 0,
            },
            0,
        )
    }
    fn apply(&self, s: &mut StableSim, _: u64, id: usize, aim: InputTargetV1) {
        if !alive(s, id) {
            return;
        }
        let k = crate::entity_key(s, id);
        let old = states().actors.get(&k).copied();
        let Some(mut st) = old else { return };
        if begin(s, id, &mut st, self.0, aim) {
            cue(s, id, self.0, &mut st);
            trace(s, id, format!("cast slot={} lieh={}", self.0, st.lieh()));
        }
        states().actors.insert(k, st);
    }
}
pub(crate) fn tick(s: &mut StableSim) {
    if states().actors.is_empty() {
        return;
    }
    let t = s.tick();
    for i in 0..s.player_count() {
        let Some(id) = s.player_at(i).and_then(|p| p.champion()).map(|e| e.id()) else {
            continue;
        };
        if s.get_entity(id).and_then(|e| e.name()).as_deref() != Some(ID) {
            continue;
        }
        let key = crate::entity_key_ro(s, id);
        let old = states().actors.get(&key).copied();
        let Some(mut st) = old else { continue };
        if s.is_end() {
            let mut m = states();
            m.actors.remove(&key);
            m.watches.remove(&key);
            m.pending.remove(&key);
            m.kills.remove(&key);
            continue;
        }
        if !alive(s, id) {
            if st.duel.is_some() {
                exit(s, id, &mut st, false);
                states().actors.insert(key, st);
            }
            continue;
        }
        update_arena(s, id, &mut st);
        settle(s, id, &mut st);
        update_combat(s, id, &mut st);
        if st.duel.is_some_and(|d| !alive(s, d.enemy)) {
            update_arena(s, id, &mut st);
        }
        if !alive(s, id) {
            continue;
        }
        if t % 6 == 0 || st.lieh() {
            sync(s, id, &st);
        }
        voice::pump(s, id, &mut st);
        draw(s, id, &mut st);
        states().actors.insert(key, st);
        if let Some(duel) = st.duel {
            transit::schedule(s, id, duel.start);
        }
    }
}
pub(crate) fn register(module: &mut StableMod) {
    transit::register(module);
    module.add_native_passive("mlbb_heroes:yin_passive", Yin::default());
    for (i, n) in ["basic", "skill", "skill2", "ult"].iter().enumerate() {
        module
            .scoped()
            .add_native_effect(format!("mlbb_heroes:yin_{n}"), Cast(i));
    }
    module.add_player_input_ai(ai::Ai);
    module.add_player_input_ai(protect::Protect);
}
