use super::*;
use std::{ffi::c_void, mem::size_of, ptr};

struct Unit {
    at: (u64, u64),
    hp: usize,
    kind: EntityKindV1,
    hidden: bool,
    buffs: Vec<BuffV1>,
    cc: Vec<CcV1>,
}

impl Unit {
    fn champion(x: u64, y: u64) -> Self {
        Self {
            at: (x, y),
            hp: 5_000,
            kind: EntityKindV1::Champion,
            hidden: false,
            buffs: vec![],
            cc: vec![],
        }
    }

    fn buff(&self, name: &str) -> Option<BuffV1> {
        self.buffs.iter().find(|b| b.name() == name).copied()
    }
}

struct Host {
    id: u64,
    now: usize,
    units: Vec<Unit>,
    attack: usize,
    origin: SimOriginKindV1,
    hits: Vec<(usize, usize, usize, u32)>,
    view: Vec<(usize, String, InputTargetV1)>,
    audio: Vec<String>,
    queued: Vec<String>,
    invisible: Vec<(usize, usize)>,
}

impl Host {
    fn new(id: u64) -> Self {
        Self {
            id,
            now: 0,
            units: vec![
                Unit::champion(72_000, 72_000),
                Unit::champion(99_000, 72_000),
            ],
            attack: 94,
            origin: SimOriginKindV1::ClientMatchView,
            hits: vec![],
            view: vec![],
            audio: vec![],
            queued: vec![],
            invisible: vec![],
        }
    }

    fn sim<T>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> T) -> T {
        let mut table: SimVtableV1 = unsafe { std::mem::zeroed() };
        table.size = size_of::<SimVtableV1>();
        table.tick = Some(tick);
        table.entity_count = Some(count);
        table.entity_at = Some(index);
        table.entity_is_valid = Some(valid);
        table.entity_is_alive = Some(alive);
        table.entity_is_targetable = Some(alive);
        table.entity_team = Some(team);
        table.entity_pos = Some(position);
        table.entity_kind = Some(kind);
        table.entity_hp = Some(health);
        table.entity_stat = Some(stat);
        table.entity_buff_count = Some(buff_count);
        table.entity_buff_at = Some(buff_at);
        table.entity_cc_count = Some(cc_count);
        table.entity_cc_at = Some(cc_at);
        table.entity_clear_cc = Some(clear_cc);
        table.apply_cc = Some(apply_cc);
        table.is_visible = Some(visible);
        table.add_buff = Some(add_buff);
        table.entity_remove_buff = Some(remove_buff);
        table.deal_damage = Some(hurt);
        table.sim_origin = Some(origin);
        table.play_sfx = Some(play_sound);
        table.queue_effect = Some(queue);
        table.play_view_effect = Some(view_effect);
        table.entity_set_invisible = Some(invisibility);
        let mut context = SimCtxV1 {
            size: size_of::<SimCtxV1>(),
            state: ptr::from_mut(self).cast(),
            sim: &table,
            frame: ptr::null(),
        };
        f(&mut unsafe { StableSim::from_raw(&mut context).unwrap() })
    }

    fn action(&mut self, action: Action, input: InputTargetV1) {
        self.sim(|sim| action.apply(sim, 0, 0, input));
    }

    fn advance(&mut self, to: usize) {
        while self.now < to {
            self.now += 1;
            self.sim(|sim| Passive.on_update(sim, 0, 0, 0));
        }
    }

    fn basic(&mut self, target: usize) {
        self.action(Action::Basic, InputTargetV1::target(target));
    }
}

unsafe fn read<'a>(p: *const c_void) -> &'a Host {
    &*p.cast()
}
unsafe fn edit<'a>(p: *mut c_void) -> &'a mut Host {
    &mut *p.cast()
}
unsafe fn unit<'a>(p: *const c_void, h: EntityHandleV1) -> &'a Unit {
    &read(p).units[h.id().unwrap()]
}
unsafe extern "C" fn tick(p: *const c_void) -> usize {
    read(p).now
}
unsafe extern "C" fn count(p: *const c_void) -> usize {
    read(p).units.len()
}
unsafe extern "C" fn index(_: *const c_void, i: usize) -> EntityHandleV1 {
    EntityHandleV1::from_id(i)
}
unsafe extern "C" fn valid(p: *const c_void, h: EntityHandleV1) -> bool {
    h.id().is_some_and(|i| i < count(p))
}
unsafe extern "C" fn alive(p: *const c_void, h: EntityHandleV1) -> bool {
    unit(p, h).hp > 0
}
unsafe extern "C" fn team(_: *const c_void, h: EntityHandleV1) -> usize {
    usize::from(h.id() != Some(0))
}
unsafe extern "C" fn kind(p: *const c_void, h: EntityHandleV1) -> u32 {
    unit(p, h).kind.code()
}
unsafe extern "C" fn position(
    p: *const c_void,
    h: EntityHandleV1,
    x: *mut u64,
    y: *mut u64,
) -> bool {
    (*x, *y) = unit(p, h).at;
    true
}
unsafe extern "C" fn health(
    p: *const c_void,
    h: EntityHandleV1,
    hp: *mut usize,
    max: *mut usize,
) -> bool {
    (*hp, *max) = (unit(p, h).hp, 5_000);
    true
}
unsafe extern "C" fn stat(p: *const c_void, _: EntityHandleV1, out: *mut StatV1) -> bool {
    *out = StatV1 {
        attack: read(p).attack,
        hp: 5_000,
        ..StatV1::default()
    };
    true
}
unsafe extern "C" fn buff_count(p: *const c_void, h: EntityHandleV1) -> usize {
    unit(p, h).buffs.len()
}
unsafe extern "C" fn buff_at(
    p: *const c_void,
    h: EntityHandleV1,
    i: usize,
    out: *mut BuffV1,
) -> bool {
    let Some(value) = unit(p, h).buffs.get(i) else {
        return false;
    };
    *out = *value;
    true
}
unsafe extern "C" fn cc_count(p: *const c_void, h: EntityHandleV1) -> usize {
    unit(p, h).cc.len()
}
unsafe extern "C" fn cc_at(p: *const c_void, h: EntityHandleV1, i: usize, out: *mut CcV1) -> bool {
    let Some(value) = unit(p, h).cc.get(i) else {
        return false;
    };
    *out = *value;
    true
}
unsafe extern "C" fn clear_cc(p: *mut c_void, h: EntityHandleV1) -> usize {
    let cc = &mut edit(p).units[h.id().unwrap()].cc;
    let length = cc.len();
    cc.clear();
    length
}
unsafe extern "C" fn apply_cc(p: *mut c_void, id: usize, cc: *const CcV1) {
    edit(p).units[id].cc.push(*cc);
}
unsafe extern "C" fn visible(p: *const c_void, _: usize, id: usize) -> bool {
    !read(p).units[id].hidden
}
unsafe extern "C" fn add_buff(p: *mut c_void, id: usize, buff: *const BuffV1) {
    edit(p).units[id].buffs.push(*buff);
}
unsafe extern "C" fn remove_buff(
    p: *mut c_void,
    h: EntityHandleV1,
    name: *const u8,
    len: usize,
) -> usize {
    let name = std::slice::from_raw_parts(name, len);
    let buffs = &mut edit(p).units[h.id().unwrap()].buffs;
    let length = buffs.len();
    buffs.retain(|buff| buff.name().as_bytes() != name);
    length - buffs.len()
}
unsafe extern "C" fn hurt(p: *mut c_void, _: usize, id: usize, amount: usize, _: usize, kind: u32) {
    let host = edit(p);
    host.units[id].hp = host.units[id].hp.saturating_sub(amount);
    host.hits.push((host.now, id, amount, kind));
}
unsafe extern "C" fn origin(p: *const c_void, out: *mut SimOriginV1) -> bool {
    *out = SimOriginV1 {
        kind: read(p).origin.code(),
        match_id: read(p).id,
        ..SimOriginV1::default()
    };
    true
}
unsafe fn name(n: *const u8, len: usize) -> String {
    String::from_utf8_lossy(std::slice::from_raw_parts(n, len)).into_owned()
}
unsafe extern "C" fn play_sound(
    p: *mut c_void,
    n: *const u8,
    len: usize,
    _: usize,
    _: *const InputTargetV1,
) -> bool {
    edit(p).audio.push(name(n, len));
    true
}
unsafe extern "C" fn queue(
    p: *mut c_void,
    n: *const u8,
    len: usize,
    _: u32,
    _: usize,
    _: *const InputTargetV1,
    _: usize,
) -> bool {
    edit(p).queued.push(name(n, len));
    true
}
unsafe extern "C" fn view_effect(
    p: *mut c_void,
    n: *const u8,
    len: usize,
    _: usize,
    input: *const InputTargetV1,
    _: u64,
    _: u64,
    _: u64,
) -> bool {
    let h = edit(p);
    h.view.push((h.now, name(n, len), *input));
    true
}
unsafe extern "C" fn invisibility(p: *mut c_void, h: EntityHandleV1, ticks: usize) -> bool {
    let host = edit(p);
    assert_eq!(h.id(), Some(0));
    host.invisible.push((host.now, ticks));
    true
}

#[test]
fn fifth_primary_gives_maximum_stacks_and_the_sixth_fires_one_shadow() {
    let mut h = Host::new(101);
    for _ in 0..5 {
        h.basic(1);
        h.advance(h.now + 20);
    }
    assert_eq!(h.hits.len(), 5);
    assert_eq!(
        h.units[0]
            .buff("mlbb_miya_stacks_5")
            .unwrap()
            .attack_speed_mult,
        20
    );
    h.basic(1);
    h.advance(120);
    assert_eq!(
        h.hits[5..]
            .iter()
            .map(|hit| (hit.2, hit.3))
            .collect::<Vec<_>>(),
        [
            (94, AttackTypeV1::BaseAttack.code()),
            (28, AttackTypeV1::Skill.code())
        ]
    );
    h.advance(345);
    assert!(h.units[0].buff("mlbb_miya_stacks_5").is_none());
}

#[test]
fn moon_arrow_has_two_distinct_secondaries_and_one_basic_attack_receipt() {
    let mut h = Host::new(102);
    h.units.push(Unit::champion(102_000, 68_000));
    h.units.push(Unit::champion(102_000, 76_000));
    h.units.push(Unit::champion(102_000, 74_000));
    h.units[4].hidden = true;
    h.action(Action::MoonArrow, InputTargetV1::default());
    h.advance(1);
    h.basic(1);
    h.advance(20);
    assert_eq!(
        h.hits
            .iter()
            .map(|hit| (hit.1, hit.2, hit.3))
            .collect::<Vec<_>>(),
        [
            (1, 100, AttackTypeV1::BaseAttack.code()),
            (2, 30, AttackTypeV1::Skill.code()),
            (3, 30, AttackTypeV1::Skill.code())
        ]
    );
    assert!(h.units[0].buff("mlbb_miya_stacks_1").is_some());
    assert!(h.units[0].buff("mlbb_miya_stacks_2").is_none());
}

#[test]
fn an_arrow_does_not_damage_a_new_unit_that_reuses_the_target_id() {
    let mut h = Host::new(103);
    h.basic(1);
    h.units[1] = Unit::champion(99_000, 72_000);
    h.advance(20);
    assert!(h.hits.is_empty());
    assert!(h.units[0].buff("mlbb_miya_stacks_1").is_none());
    h.units[1].kind = EntityKindV1::Tower;
    h.basic(1);
    h.advance(40);
    assert_eq!(h.hits.len(), 1);
    assert!(h.units[0].buff("mlbb_miya_stacks_1").is_none());
}

#[test]
fn eclipse_locks_ground_snapshots_attack_and_separates_impact_from_shards() {
    let mut h = Host::new(104);
    h.units.push(Unit::champion(100_000, 72_000));
    h.units.push(Unit::champion(125_000, 72_000));
    h.units.push(Unit::champion(133_000, 72_000));
    h.action(Action::Eclipse, InputTargetV1::target(1));
    h.units[1].at = (99_000, 102_000);
    h.attack = 200;
    h.advance(32);
    assert_eq!(h.hits, [(32, 2, 127, AttackTypeV1::Skill.code())]);
    assert_eq!(h.units[2].cc[0].kind, CcKindV1::Bind.code());
    assert_eq!(h.units[2].cc[0].tick, 48);
    assert_eq!(h.units[2].buff(ROOT).unwrap().duration_tick, 48);
    h.units[2].cc.clear();
    h.advance(45);
    assert!(h.units[2].buff(ROOT).is_none());
    assert_eq!(
        h.hits[1..]
            .iter()
            .map(|hit| (hit.1, hit.2))
            .collect::<Vec<_>>(),
        [(3, 33)]
    );
    assert_eq!(h.units[3].buff(SLOW).unwrap().move_speed_mult, -25);
    assert_eq!(h.units[3].buff(SLOW).unwrap().duration_tick, 72);
}

#[test]
fn conceal_ignores_an_inflight_hit_and_early_release_reveals_only_once() {
    let mut h = Host::new(105);
    h.basic(1);
    h.units[0].cc.push(CcV1::stun(20));
    h.action(Action::HiddenMoonlight, InputTargetV1::default());
    assert!(h.units[0].cc.is_empty());
    h.advance(4);
    assert!(h.units[0].buff(CONCEAL).is_some());
    assert!(h.units[0].buff("mlbb_miya_stacks_5").is_none());
    h.basic(1);
    assert!(h.units[0].buff(CONCEAL).is_none());
    assert!(h.units[0].buff("mlbb_miya_stacks_5").is_some());
    h.advance(20);
    assert_eq!(
        h.view.iter().filter(|e| e.1 == "mlbb_miya_reveal").count(),
        1
    );
    assert!(h
        .invisible
        .iter()
        .all(|&(tick, duration)| tick <= 4 && duration <= 2));
}

#[test]
fn eclipse_windup_is_cancelled_and_headless_actions_never_request_audio() {
    let mut h = Host::new(106);
    h.origin = SimOriginKindV1::ServerPresim;
    h.action(Action::Eclipse, InputTargetV1::pos(99_000, 72_000));
    h.units[0].cc.push(CcV1::stun(20));
    h.advance(2);
    h.units[0].cc.clear();
    h.advance(50);
    assert!(h.hits.is_empty());
    h.basic(1);
    h.action(Action::HiddenMoonlight, InputTargetV1::default());
    h.advance(160);
    assert!(!h.hits.is_empty());
    assert!(h.audio.is_empty() && h.queued.is_empty() && h.view.is_empty());
    assert!(h.units[0].buff("mlbb_miya_stacks_5").is_some());
}

#[test]
fn match_spectate_and_replay_emit_one_basic_voice_for_a_full_volley() {
    for (index, origin) in [
        SimOriginKindV1::ClientMatchView,
        SimOriginKindV1::ClientSpectate,
        SimOriginKindV1::ClientReplay,
    ]
    .into_iter()
    .enumerate()
    {
        let mut h = Host::new(110 + index as u64);
        h.origin = origin;
        h.units.push(Unit::champion(102_000, 68_000));
        h.units.push(Unit::champion(102_000, 76_000));
        h.sim(|sim| {
            let key = entity_key(sim, 0);
            let mut state = take(key);
            set_stacks(sim, &mut state, 0, 5);
            state.moon_arrow_until = WINDOW;
            save(key, state);
        });
        h.basic(1);
        h.advance(24);
        assert_eq!(h.hits.len(), 4);
        assert_eq!(h.audio, ["mlbb_miya_voice_basic"]);
        assert!(h.queued.is_empty());
    }
}

#[test]
fn eclipse_warning_and_damage_stop_if_owner_dies_during_the_descent() {
    let mut h = Host::new(120);
    h.action(Action::Eclipse, InputTargetV1::pos(99_000, 72_000));
    h.advance(25);
    assert!(h.view.iter().any(|event| event.1 == "mlbb_miya_fall_0"));
    let effects = h.view.len();
    h.units[0].hp = 0;
    h.advance(50);
    assert_eq!(h.view.len(), effects);
    assert!(h.hits.is_empty());
}
