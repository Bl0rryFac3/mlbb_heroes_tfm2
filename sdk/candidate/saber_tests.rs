use super::*;
use std::{ffi::c_void, mem::size_of, ptr};

struct Unit {
    pos: (u64, u64),
    health: usize,
    kind: EntityKindV1,
    buffs: Vec<BuffV1>,
    visible: bool,
}

impl Unit {
    fn new(pos: (u64, u64), kind: EntityKindV1) -> Self {
        Self {
            pos,
            health: 2000,
            kind,
            buffs: Vec::new(),
            visible: true,
        }
    }
}

struct Host {
    now: usize,
    units: Vec<Unit>,
    block: bool,
    immune: bool,
    origin: SimOriginKindV1,
    damage: Vec<(usize, usize, usize)>,
    refund: Vec<(u32, usize)>,
    clips: Vec<(usize, String)>,
    control: Vec<(usize, usize, u32, u64)>,
    sounds: Vec<String>,
    queued: Vec<String>,
}

impl Host {
    fn new() -> Self {
        Self {
            now: 0,
            units: vec![
                Unit::new((72_000, 72_000), EntityKindV1::Champion),
                Unit::new((91_000, 72_000), EntityKindV1::Champion),
            ],
            block: false,
            immune: false,
            origin: SimOriginKindV1::ClientMatchView,
            damage: Vec::new(),
            refund: Vec::new(),
            clips: Vec::new(),
            control: Vec::new(),
            sounds: Vec::new(),
            queued: Vec::new(),
        }
    }

    fn sim<T>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> T) -> T {
        let mut table: SimVtableV1 = unsafe { std::mem::zeroed() };
        table.size = size_of::<SimVtableV1>();
        table.tick = Some(tick);
        table.entity_count = Some(count);
        table.champion_count = table.entity_count;
        table.entity_at = Some(index);
        table.champion_id_at = Some(champion_id);
        table.entity_is_valid = Some(valid);
        table.entity_is_alive = Some(alive);
        table.entity_is_targetable = table.entity_is_alive;
        table.entity_team = Some(team);
        table.entity_pos = Some(position);
        table.entity_set_pos = Some(set_position);
        table.entity_kind = Some(kind);
        table.entity_hp = Some(health);
        table.entity_stat = Some(stat);
        table.entity_buff_count = Some(buff_count);
        table.entity_buff_at = Some(buff_at);
        table.entity_cc_count = Some(cc_count);
        table.entity_cc_at = Some(blocked_at);
        table.entity_stack_buff = Some(append_stack);
        table.entity_reduce_cooldown = Some(refund);
        table.is_visible = Some(visible);
        table.add_buff = Some(add_buff);
        table.entity_remove_buff = Some(remove_buff);
        table.deal_damage = Some(hurt);
        table.apply_cc = Some(animate);
        table.sim_origin = Some(origin);
        table.play_sfx = Some(sound);
        table.queue_effect = Some(queue);
        let mut context = SimCtxV1 {
            size: size_of::<SimCtxV1>(),
            state: ptr::from_mut(self).cast(),
            sim: &table,
            frame: ptr::null(),
        };
        f(&mut unsafe { StableSim::from_raw(&mut context).unwrap() })
    }
}

unsafe fn read<'a>(p: *const c_void) -> &'a Host {
    &*p.cast()
}
unsafe fn edit<'a>(p: *mut c_void) -> &'a mut Host {
    &mut *p.cast()
}
unsafe fn unit<'a>(p: *const c_void, id: EntityHandleV1) -> &'a Unit {
    &read(p).units[id.id().unwrap()]
}
unsafe extern "C" fn tick(p: *const c_void) -> usize {
    read(p).now
}
unsafe extern "C" fn count(p: *const c_void) -> usize {
    read(p).units.len()
}
unsafe extern "C" fn champion_id(_: *const c_void, i: usize) -> usize {
    i
}
unsafe extern "C" fn valid(p: *const c_void, h: EntityHandleV1) -> bool {
    h.id().is_some_and(|i| i < count(p))
}
unsafe extern "C" fn alive(p: *const c_void, h: EntityHandleV1) -> bool {
    unit(p, h).health > 0
}
unsafe extern "C" fn team(_: *const c_void, h: EntityHandleV1) -> usize {
    usize::from(h.id() != Some(0))
}
unsafe extern "C" fn kind(p: *const c_void, h: EntityHandleV1) -> u32 {
    unit(p, h).kind.code()
}
unsafe extern "C" fn buff_count(p: *const c_void, h: EntityHandleV1) -> usize {
    unit(p, h).buffs.len()
}
unsafe extern "C" fn cc_count(p: *const c_void, h: EntityHandleV1) -> usize {
    usize::from(h.id() == Some(0) && read(p).block)
}
unsafe extern "C" fn visible(p: *const c_void, _: usize, id: usize) -> bool {
    read(p).units[id].visible
}
unsafe extern "C" fn index(_: *const c_void, i: usize) -> EntityHandleV1 {
    EntityHandleV1::from_id(i)
}
unsafe extern "C" fn position(
    p: *const c_void,
    id: EntityHandleV1,
    x: *mut u64,
    y: *mut u64,
) -> bool {
    (*x, *y) = unit(p, id).pos;
    true
}
unsafe extern "C" fn set_position(p: *mut c_void, id: EntityHandleV1, x: u64, y: u64) -> bool {
    edit(p).units[id.id().unwrap()].pos = (x, y);
    true
}
unsafe extern "C" fn health(
    p: *const c_void,
    id: EntityHandleV1,
    hp: *mut usize,
    max: *mut usize,
) -> bool {
    (*hp, *max) = (unit(p, id).health, 2000);
    true
}
unsafe extern "C" fn stat(_: *const c_void, _: EntityHandleV1, out: *mut StatV1) -> bool {
    *out = StatV1 {
        attack: 96,
        hp: 2000,
        ..StatV1::default()
    };
    true
}
unsafe extern "C" fn buff_at(
    p: *const c_void,
    id: EntityHandleV1,
    i: usize,
    out: *mut BuffV1,
) -> bool {
    if let Some(value) = unit(p, id).buffs.get(i) {
        *out = *value;
        true
    } else {
        false
    }
}
unsafe extern "C" fn blocked_at(
    p: *const c_void,
    id: EntityHandleV1,
    i: usize,
    out: *mut CcV1,
) -> bool {
    if read(p).block && id.id() == Some(0) && i == 0 {
        *out = CcV1::stun(1);
        true
    } else {
        false
    }
}
unsafe extern "C" fn append_stack(
    p: *mut c_void,
    id: EntityHandleV1,
    value: *const BuffV1,
    cap: usize,
    refresh: u32,
) -> usize {
    let buffs = &mut edit(p).units[id.id().unwrap()].buffs;
    let mut count = 0;
    for buff in buffs.iter_mut().filter(|b| b.name() == (*value).name()) {
        count += 1;
        if refresh != 0 {
            buff.duration_tick = (*value).duration_tick;
        }
    }
    if count < cap {
        buffs.push(*value);
        count += 1;
    }
    count
}
unsafe extern "C" fn refund(p: *mut c_void, _: EntityHandleV1, slot: u32, ticks: usize) -> bool {
    edit(p).refund.push((slot, ticks));
    true
}
unsafe extern "C" fn add_buff(p: *mut c_void, id: usize, value: *const BuffV1) {
    edit(p).units[id].buffs.push(*value);
}
unsafe extern "C" fn remove_buff(
    p: *mut c_void,
    id: EntityHandleV1,
    name: *const u8,
    len: usize,
) -> usize {
    let buffs = &mut edit(p).units[id.id().unwrap()].buffs;
    let before = buffs.len();
    buffs.retain(|b| b.name().as_bytes() != std::slice::from_raw_parts(name, len));
    before - buffs.len()
}
unsafe extern "C" fn hurt(p: *mut c_void, _: usize, id: usize, raw: usize, _: usize, _: u32) {
    let h = edit(p);
    if !h.immune {
        h.units[id].health = h.units[id].health.saturating_sub(raw);
        h.damage.push((h.now, id, raw));
    }
}
unsafe extern "C" fn animate(p: *mut c_void, target: usize, value: *const CcV1) {
    let h = edit(p);
    if (*value).kind == CcKindV1::Animation.code() {
        h.clips.push((h.now, (*value).name().to_owned()));
    } else {
        h.control
            .push((h.now, target, (*value).kind, (*value).tick));
    }
}
unsafe extern "C" fn origin(p: *const c_void, out: *mut SimOriginV1) -> bool {
    *out = SimOriginV1 {
        kind: read(p).origin.code(),
        ..SimOriginV1::default()
    };
    true
}
unsafe extern "C" fn sound(
    p: *mut c_void,
    name: *const u8,
    len: usize,
    _: usize,
    _: *const InputTargetV1,
) -> bool {
    edit(p)
        .sounds
        .push(String::from_utf8_lossy(std::slice::from_raw_parts(name, len)).into_owned());
    true
}
unsafe extern "C" fn queue(
    p: *mut c_void,
    name: *const u8,
    len: usize,
    _: u32,
    _: usize,
    _: *const InputTargetV1,
    _: usize,
) -> bool {
    edit(p)
        .queued
        .push(String::from_utf8_lossy(std::slice::from_raw_parts(name, len)).into_owned());
    true
}

fn field() -> State {
    State {
        grid: Some(Arc::new(Grid::from_rows(&["......."; 6]))),
        ..State::default()
    }
}

#[test]
fn one_slot_per_launch_and_no_sixth_sword() {
    let mut ring = Orbit::new(20);
    let at = (72_000., 72_000.);
    let origins: Vec<_> = (0..5)
        .map(|_| ring.spend(20, at, (91_000., 72_000.)).unwrap())
        .collect();
    assert_eq!(origins[0], (102_000., 72_000.));
    assert!(origins
        .iter()
        .enumerate()
        .all(|(i, p)| !origins[..i].contains(p)));
    assert_eq!(ring.spend(20, at, at), None);
    assert_eq!(Orbit::new(20).spend(260, at, at), None);
}

#[test]
fn the_wider_orbit_hits_at_its_render_position_and_misses_inside_the_ring() {
    let mut h = Host::new();
    h.units[1].pos = (102_000, 72_000);
    h.units
        .push(Unit::new((92_000, 72_000), EntityKindV1::Champion));
    let mut ring = Orbit::new(0);
    h.sim(|sim| assert!(tick_orbit(sim, 0, &mut ring, (72_000., 72_000.))));
    assert_eq!(h.damage, [(0, 1, 31)]);
    assert_eq!(ring.contacts.get(&1), Some(&1));
    assert!(!ring.contacts.contains_key(&2));
}

#[test]
fn damage_receipt_caps_and_refreshes_bane_but_immunity_does_not() {
    let mut h = Host::new();
    for _ in 0..6 {
        h.sim(|sim| assert!(physical(sim, 0, 1, 20, AttackTypeV1::Skill)));
    }
    assert_eq!(h.units[1].buffs.len(), 5);
    assert!(h.units[1]
        .buffs
        .iter()
        .all(|b| b.defence == -2 && b.duration_tick == 300));
    h.units[1].buffs[0].duration_tick = 9;
    h.immune = true;
    h.sim(|sim| assert!(!physical(sim, 0, 1, 20, AttackTypeV1::Skill)));
    assert_eq!(h.units[1].buffs[0].duration_tick, 9);
    h.immune = false;
    h.sim(|sim| assert!(physical(sim, 0, 1, 20, AttackTypeV1::Skill)));
    assert_eq!(h.units[1].buffs[0].duration_tick, 300);
}

#[test]
fn launched_sword_refunds_only_for_confirmed_primary_and_never_from_orbit() {
    let mut h = Host::new();
    h.units[1].pos = (102_000, 72_000);
    h.units
        .push(Unit::new((87_000, 72_000), EntityKindV1::Minion));
    let mut state = field();
    let mut orbit = Orbit::new(0);
    for t in 0..120 {
        h.now = t;
        h.sim(|sim| assert!(tick_orbit(sim, 0, &mut orbit, (72_000., 72_000.))));
    }
    assert_eq!(orbit.contacts.get(&1), Some(&2));
    assert!(h.refund.is_empty());
    state.orbit = Some(orbit);
    h.units[1].pos = (108_000, 72_000);
    h.units[2].pos = (104_000, 72_000);
    h.sim(|sim| launch(sim, &mut state, 0, 1, (108_000., 72_000.)));
    let mut sword = state.shots.pop().unwrap();
    for t in 120..145 {
        h.now = t;
        if !h.sim(|sim| tick_sword(sim, 0, &mut sword)) {
            break;
        }
    }
    assert_eq!(
        h.refund,
        [
            (SkillSlotV1::Skill.code(), 15),
            (SkillSlotV1::Skill2.code(), 30)
        ]
    );
    assert_eq!(
        h.damage
            .iter()
            .filter(|(_, id, raw)| *id == 2 && *raw == 17)
            .count(),
        1
    );
    h.immune = true;
    h.sim(|sim| launch(sim, &mut state, 0, 1, (108_000., 72_000.)));
    let mut sword = state.shots.pop().unwrap();
    h.now += 1;
    for _ in 0..24 {
        if !h.sim(|sim| tick_sword(sim, 0, &mut sword)) {
            break;
        }
        h.now += 1;
    }
    assert_eq!(h.refund.len(), 2);
}

#[test]
fn ultimate_clips_and_damage_share_ticks_and_interruption_cancels_both() {
    for stop in [None, Some(20), Some(36)] {
        let mut h = Host::new();
        let mut state = field();
        let mut ult = Ultimate::new(0, 1);
        for t in 1..45 {
            h.now = t;
            h.block = stop == Some(t);
            if !h.sim(|sim| ultimate_tick(sim, &mut state, 0, &mut ult)) {
                break;
            }
        }
        let count = match stop {
            None => 3,
            Some(20) => 1,
            _ => 2,
        };
        assert_eq!(h.damage, [(8, 1, 64), (23, 1, 64), (40, 1, 125)][..count]);
        assert_eq!(h.control, [(8, 1, CcKindV1::Airborne.code(), 40)]);
        assert_eq!(
            h.clips
                .iter()
                .filter(|(_, s)| s.starts_with("ult_hit"))
                .map(|(t, _)| *t)
                .collect::<Vec<_>>(),
            [8, 23, 40][..count]
        );
    }
}

#[test]
fn an_unconfirmed_first_cut_does_not_apply_the_hold() {
    let mut h = Host::new();
    let mut state = field();
    let mut ult = Ultimate::new(0, 1);
    h.now = 8;
    h.immune = true;
    h.sim(|sim| assert!(ultimate_tick(sim, &mut state, 0, &mut ult)));
    assert!(h.control.is_empty());
}

#[test]
fn charge_stops_at_wall_and_armed_basic_uses_one_lunge() {
    let mut h = Host::new();
    h.units[0].pos = (42_000, 48_000);
    h.units[1].pos = (78_000, 48_000);
    let mut state = State {
        grid: Some(Arc::new(Grid::from_rows(&[".....", "..#..", "....."]))),
        ..State::default()
    };
    let mut dash = Charge {
        start: 0,
        aim: (1., 0.),
        length: 0.,
        elapsed: 0,
        duration: 0,
        hit: BTreeSet::new(),
    };
    for t in 1..18 {
        h.now = t;
        let (x, y) = h.units[0].pos;
        if !h.sim(|sim| charge_tick(sim, &mut state, 0, &mut dash, (x as f64, y as f64))) {
            break;
        }
    }
    assert!(h.units[0].pos.0 < 60_000);
    assert!(h.damage.is_empty());
    assert_eq!(h.units[0].buffs[0].range, 13_000);

    let mut state = field();
    h.units[0].pos = (72_000, 72_000);
    h.units[1].pos = (105_000, 72_000);
    let basic = Basic {
        start: h.now,
        target: 1,
        empowered: true,
    };
    for t in 1..=8 {
        h.now = basic.start + t;
        let (x, y) = h.units[0].pos;
        h.sim(|sim| {
            assert_eq!(
                basic_tick(sim, &mut state, 0, basic, (x as f64, y as f64)),
                t < 8
            )
        });
    }
    assert_eq!(h.units[0].pos, (85_000, 72_000));
    assert_eq!(h.damage.last().map(|hit| hit.2), Some(169));
    assert!(h.units[0].buffs.iter().all(|b| b.name() != EMPOWER));
    assert!(h.units[1]
        .buffs
        .iter()
        .any(|b| b.move_speed_mult == -30 && b.duration_tick == 42));
}

#[test]
fn shared_audio_gate_drops_basic_overlap_and_never_queues_headless_priority() {
    for context in [
        SimOriginKindV1::ClientMatchView,
        SimOriginKindV1::ClientReplay,
        SimOriginKindV1::ClientSpectate,
    ] {
        let mut h = Host::new();
        h.origin = context;
        h.sim(|sim| {
            assert!(audio::voice_in_match_view(sim));
            assert!(audio::play_voice(sim, 0, "mlbb_saber_voice_basic"));
            assert!(!audio::play_voice(sim, 0, "mlbb_saber_voice_basic"));
            assert!(audio::play_priority_voice(sim, 0, "mlbb_vexana_voice_ult"));
        });
        assert_eq!(h.sounds, ["mlbb_saber_voice_basic"]);
        assert_eq!(h.queued, ["mlbb_heroes:audio_voice_vexana_ult"]);
        for muted in [SimOriginKindV1::ServerPresim, SimOriginKindV1::Tool] {
            h.origin = muted;
            h.sim(|sim| {
                assert!(!audio::voice_in_match_view(sim));
                assert!(!audio::play_priority_voice(sim, 0, "mlbb_vexana_voice_ult"));
                assert!(!audio::play_priority_voice(sim, 0, "mlbb_saber_voice_ult"));
            });
        }
        assert_eq!(h.sounds.len(), 1);
        assert_eq!(h.queued.len(), 1);
    }
}

#[test]
fn triple_sweep_waits_for_a_retreating_target_at_the_cast_range_edge() {
    let mut h = Host::new();
    h.units[1].pos = (122_000, 72_000);
    let mut state = field();
    let mut ult = Ultimate::new(0, 1);
    for t in 1..50 {
        h.now = t;
        if h.control.is_empty() {
            h.units[1].pos.0 += 1_800;
        }
        if !h.sim(|sim| ultimate_tick(sim, &mut state, 0, &mut ult)) {
            break;
        }
        if t == 8 {
            assert!(h.damage.is_empty());
            assert!(h.control.is_empty());
        }
    }
    assert_eq!(h.damage, [(9, 1, 64), (24, 1, 64), (41, 1, 125)]);
    assert_eq!(h.control, [(9, 1, CcKindV1::Airborne.code(), 40)]);
    assert_eq!(
        h.clips
            .iter()
            .filter(|(_, tag)| tag.starts_with("ult_hit"))
            .map(|(t, _)| *t)
            .collect::<Vec<_>>(),
        [9, 24, 41]
    );
    assert!(ult.traveled <= ULT_RANGE);
}

#[test]
fn triple_sweep_times_out_without_a_hit_through_a_wall() {
    let mut h = Host::new();
    h.units[0].pos = (52_000, 48_000);
    h.units[1].pos = (101_000, 48_000);
    let mut state = State {
        grid: Some(Arc::new(Grid::from_rows(&[".....", "..#..", "....."]))),
        ..State::default()
    };
    let mut ult = Ultimate::new(0, 1);
    for t in 1..=ULT_APPROACH_LIMIT {
        h.now = t;
        let active = h.sim(|sim| ultimate_tick(sim, &mut state, 0, &mut ult));
        assert_eq!(active, t != ULT_APPROACH_LIMIT);
    }
    assert!(h.units[0].pos.0 < 64_000);
    assert!(h.damage.is_empty());
    assert!(h.control.is_empty());
    assert!(h.clips.iter().all(|(_, tag)| !tag.starts_with("ult_hit")));
}

#[test]
fn orbit_and_launched_sword_have_the_lower_damage_budget() {
    for (ad, orbit, launched, total) in [(96, 31, 35, 237), (173, 42, 49, 329)] {
        assert_eq!(orbit_damage(ad), orbit);
        assert_eq!(launched_damage(ad), launched);
        assert_eq!(2 * orbit_damage(ad) + 5 * launched_damage(ad), total);
    }
}

#[test]
fn native_triple_sweep_cancels_if_its_original_target_disappears_after_contact() {
    let mut h = Host::new();
    h.units
        .push(Unit::new((92_000, 72_000), EntityKindV1::Champion));
    let mut saber = Passive;
    h.sim(|sim| {
        saber.on_spawn(sim, 0, 0);
        let key = entity_key_ro(sim, 0);
        let mut state = take(key);
        state.grid = field().grid;
        save(key, state);
        Move::Ultimate.apply(sim, 0, 0, InputTargetV1::target(1));
    });
    for t in 1..=45 {
        h.now = t;
        if t == 12 {
            h.units[1].visible = false;
        }
        h.sim(|sim| saber.on_update(sim, 0, 0, 0));
    }
    assert_eq!(h.damage, [(8, 1, 64)]);
    assert_eq!(h.control, [(8, 1, CcKindV1::Airborne.code(), 40)]);
    assert!(h
        .clips
        .iter()
        .all(|(_, tag)| !matches!(tag.as_str(), "ult_hit2" | "ult_hit3")));
}
