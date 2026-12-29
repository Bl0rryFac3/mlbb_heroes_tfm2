use super::*;
use std::{ffi::c_void, mem::size_of, ptr};

struct Unit {
    pos: (u64, u64),
    health: usize,
    shield: usize,
    radius: usize,
    kind: EntityKindV1,
    buffs: Vec<BuffV1>,
    visible: bool,
}

impl Unit {
    fn new(pos: (u64, u64), kind: EntityKindV1) -> Self {
        Self {
            pos,
            health: 2000,
            shield: 0,
            radius: 0,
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
    queued_damage: Vec<(usize, usize, usize)>,
    refund: Vec<(u32, usize)>,
    clips: Vec<(usize, String)>,
    control: Vec<(usize, usize, u32, u64)>,
    sounds: Vec<String>,
    queued: Vec<String>,
    visuals: Vec<String>,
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
            queued_damage: Vec::new(),
            refund: Vec::new(),
            clips: Vec::new(),
            control: Vec::new(),
            sounds: Vec::new(),
            queued: Vec::new(),
            visuals: Vec::new(),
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
        table.entity_shield = Some(shield);
        table.entity_radius = Some(radius);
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
        table.play_view_effect = Some(view_effect);
        table.queue_effect = Some(queue);
        let mut context = SimCtxV1 {
            size: size_of::<SimCtxV1>(),
            state: ptr::from_mut(self).cast(),
            sim: &table,
            frame: ptr::null(),
        };
        f(&mut unsafe { StableSim::from_raw(&mut context).unwrap() })
    }

    fn edit_state<T>(&mut self, f: impl FnOnce(&mut StableSim<'_>, &mut State) -> T) -> T {
        self.sim(|sim| {
            let key = entity_key(sim, 0);
            let mut state = take(key);
            let result = f(sim, &mut state);
            submit_strikes(sim, key, state);
            result
        })
    }

    fn step(&mut self, tick: usize) {
        self.now = tick;
        for (submitted, target, raw) in std::mem::take(&mut self.queued_damage) {
            if submitted >= tick {
                self.queued_damage.push((submitted, target, raw));
            } else if self.units[target].health > 0 {
                let mut damage = raw;
                self.sim(|sim| Passive.on_attack(sim, 0, 0, target, &mut damage));
                let unit = &mut self.units[target];
                let absorbed = unit.shield.min(damage);
                unit.shield -= absorbed;
                unit.health = unit.health.saturating_sub(damage - absorbed);
            }
        }
        self.sim(|sim| Passive.on_update(sim, 0, 0, 0));
    }

    fn bane(&self, index: usize) -> impl Iterator<Item = &BuffV1> {
        self.units[index]
            .buffs
            .iter()
            .filter(|buff| buff.name() == BANE)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.sim(|sim| take(entity_key_ro(sim, 0)));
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
unsafe extern "C" fn shield(p: *const c_void, id: EntityHandleV1) -> usize {
    unit(p, id).shield
}
unsafe extern "C" fn radius(p: *const c_void, id: EntityHandleV1) -> usize {
    unit(p, id).radius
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
        h.damage.push((h.now, id, raw));
        h.queued_damage.push((h.now, id, raw));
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
unsafe extern "C" fn view_effect(
    p: *mut c_void,
    name: *const u8,
    len: usize,
    _: usize,
    _: *const InputTargetV1,
    _: u64,
    _: u64,
    _: u64,
) -> bool {
    edit(p)
        .visuals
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
    h.edit_state(|_, state| state.orbit = Some(Orbit::new(0)));
    h.step(0);
    assert_eq!(h.units[1].health, 2000);
    assert_eq!(h.damage, [(0, 1, 31)]);
    h.step(1);
    assert_eq!(h.units[1].health, 1969);
    assert_eq!(h.units[2].health, 2000);
}

#[test]
fn orbit_reserves_two_hits_before_the_host_resolves_any_damage() {
    let mut h = Host::new();
    h.units[1].pos = (72_000, 72_000);
    h.units[1].radius = 30_000;
    h.units[1].shield = 100;
    h.edit_state(|_, state| state.orbit = Some(Orbit::new(0)));
    h.step(0);
    assert_eq!(h.damage, [(0, 1, 31); 2]);
    assert_eq!(h.units[1].shield, 100);
    h.step(1);
    assert_eq!(h.units[1].shield, 38);
    assert_eq!(h.units[1].health, 2000);
    assert_eq!(h.bane(1).count(), 2);
    for t in 2..120 {
        h.step(t);
    }
    assert_eq!(h.damage.len(), 2);
}

#[test]
fn missing_orbit_receipts_release_only_the_unspent_slots() {
    let mut h = Host::new();
    h.units[1].pos = (72_000, 72_000);
    h.units[1].radius = 30_000;
    h.immune = true;
    h.edit_state(|_, state| state.orbit = Some(Orbit::new(0)));
    h.step(0);
    h.immune = false;
    h.step(1);
    assert!(h.damage.is_empty());
    h.step(2);
    h.step(3);
    assert_eq!(h.damage, [(2, 1, 31); 2]);
    assert_eq!(h.bane(1).count(), 2);
}

#[test]
fn only_the_confirmed_basic_spends_a_blade_amid_other_same_tick_damage() {
    let mut h = Host::new();
    h.edit_state(|sim, state| {
        state.orbit = Some(Orbit::new(0));
        for kind in [
            HitKind::Charge,
            HitKind::Basic { empowered: true },
            HitKind::SwordSplash,
        ] {
            state.strikes.push(Strike::new(sim, 1, 31, kind));
        }
    });
    h.edit_state(|_, state| assert!(state.shots.is_empty()));
    h.step(1);
    h.edit_state(|_, state| {
        assert_eq!(
            state
                .orbit
                .as_ref()
                .unwrap()
                .live
                .iter()
                .filter(|&&live| live)
                .count(),
            4
        );
        assert_eq!(state.shots.len(), 1);
        assert!(state.pending_hits.is_empty());
    });
    assert_eq!(h.bane(1).count(), 3);
    assert_eq!(
        h.units[1]
            .buffs
            .iter()
            .filter(|b| b.name() == "mlbb_saber_charge_slow")
            .count(),
        1
    );
    assert!(h.refund.is_empty());
}

#[test]
fn orbit_visuals_include_lane_replay_without_requesting_headless_draws() {
    let mut h = Host::new();
    for origin in [
        SimOriginKindV1::Unknown,
        SimOriginKindV1::ClientMatchView,
        SimOriginKindV1::ClientSpectate,
        SimOriginKindV1::ClientReplay,
        SimOriginKindV1::ServerPresim,
        SimOriginKindV1::Tool,
    ] {
        h.origin = origin;
        h.sim(|sim| visual(sim, 0, "orbit_front_0", (72_000., 72_000.)));
    }
    assert_eq!(h.visuals, ["mlbb_saber_orbit_front_0"; 4]);
    assert!(h.sounds.is_empty());
}

#[test]
fn damage_receipt_caps_and_refreshes_bane_but_immunity_does_not() {
    let mut h = Host::new();
    fn charge_hit(h: &mut Host) {
        h.edit_state(|sim, state| state.strikes.push(Strike::new(sim, 1, 20, HitKind::Charge)));
        h.step(h.now + 1);
    }
    for _ in 0..6 {
        charge_hit(&mut h);
    }
    assert_eq!(h.bane(1).count(), 5);
    assert!(h.bane(1).all(|b| b.defence == -2 && b.duration_tick == 300));
    h.units[1]
        .buffs
        .iter_mut()
        .find(|b| b.name() == BANE)
        .unwrap()
        .duration_tick = 9;
    h.immune = true;
    charge_hit(&mut h);
    assert_eq!(h.bane(1).next().unwrap().duration_tick, 9);
    h.immune = false;
    charge_hit(&mut h);
    assert_eq!(h.bane(1).next().unwrap().duration_tick, 300);
}

#[test]
fn launched_sword_refunds_only_for_confirmed_primary_and_never_from_orbit() {
    let mut h = Host::new();
    h.units[1].pos = (102_000, 72_000);
    h.units
        .push(Unit::new((87_000, 72_000), EntityKindV1::Minion));
    h.edit_state(|_, state| state.orbit = Some(Orbit::new(0)));
    for t in 0..120 {
        h.step(t);
    }
    assert_eq!(h.damage.iter().filter(|(_, id, _)| *id == 1).count(), 2);
    assert!(h.refund.is_empty());
    h.units[1].pos = (108_000, 72_000);
    h.units[2].pos = (104_000, 72_000);
    h.edit_state(|sim, state| launch(sim, state, 0, 1, (108_000., 72_000.)));
    for t in 120..145 {
        h.step(t);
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
    h.edit_state(|sim, state| launch(sim, state, 0, 1, (108_000., 72_000.)));
    for t in 145..170 {
        h.step(t);
    }
    assert_eq!(h.refund.len(), 2);
}

#[test]
fn ultimate_clips_and_damage_share_ticks_and_interruption_cancels_both() {
    for stop in [None, Some(20), Some(36)] {
        let mut h = Host::new();
        h.edit_state(|_, state| {
            *state = field();
            state.ultimate = Some(Ultimate::new(0, 1));
        });
        for t in 1..45 {
            h.block = stop == Some(t);
            h.step(t);
        }
        let count = match stop {
            None => 3,
            Some(20) => 1,
            _ => 2,
        };
        assert_eq!(h.damage, [(8, 1, 64), (23, 1, 64), (40, 1, 125)][..count]);
        assert_eq!(h.control, [(9, 1, CcKindV1::Airborne.code(), 40)]);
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
    h.immune = true;
    h.edit_state(|_, state| {
        *state = field();
        state.ultimate = Some(Ultimate::new(0, 1));
    });
    h.step(8);
    h.step(9);
    assert!(h.control.is_empty());
}

#[test]
fn charge_stops_at_wall_and_armed_basic_uses_one_lunge() {
    let mut h = Host::new();
    h.units[0].pos = (42_000, 48_000);
    h.units[1].pos = (78_000, 48_000);
    h.edit_state(|_, state| {
        state.grid = Some(Arc::new(Grid::from_rows(&[".....", "..#..", "....."])));
        state.charge = Some(Charge {
            start: 0,
            aim: (1., 0.),
            length: 0.,
            elapsed: 0,
            duration: 0,
            hit: BTreeSet::new(),
        });
    });
    for t in 1..18 {
        h.step(t);
    }
    assert!(h.units[0].pos.0 < 60_000);
    assert!(h.damage.is_empty());
    assert_eq!(
        h.units[0]
            .buffs
            .iter()
            .find(|b| b.name() == EMPOWER)
            .unwrap()
            .range,
        13_000
    );

    h.units[0].pos = (72_000, 72_000);
    h.units[1].pos = (105_000, 72_000);
    let basic = Basic {
        start: h.now,
        target: 1,
        empowered: true,
    };
    h.edit_state(|_, state| {
        *state = field();
        state.basic = Some(basic);
    });
    for t in 1..=9 {
        h.step(basic.start + t);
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
        let live = context.code() == SimOriginKindV1::ClientMatchView.code();
        if live {
            assert!(h.queued.is_empty(), "audio must not consume a combat effect seed");
            assert!(h.units[0].buffs.is_empty(), "sound must not change the stat cache");
            h.now = 1;
            h.sim(audio::live_voice::tick);
            assert_eq!(h.sounds.len(), 1);
            h.now = 1000;
            h.sim(audio::live_voice::tick);
            h.sim(audio::live_voice::tick);
            assert_eq!(h.sounds, ["mlbb_saber_voice_basic","mlbb_vexana_voice_ult"]);
            assert!(h.queued.is_empty());
        } else {
            assert_eq!(h.queued, ["mlbb_heroes:audio_voice_vexana_ult"]);
        }
        for muted in [SimOriginKindV1::ServerPresim, SimOriginKindV1::Tool] {
            h.origin = muted;
            h.sim(|sim| {
                assert!(!audio::voice_in_match_view(sim));
                assert!(!audio::play_priority_voice(sim, 0, "mlbb_vexana_voice_ult"));
                assert!(!audio::play_priority_voice(sim, 0, "mlbb_saber_voice_ult"));
            });
        }
        assert_eq!(h.sounds.len(), if live { 2 } else { 1 });
        assert_eq!(h.queued.len(), if live { 0 } else { 1 });
    }
}

#[test]
fn triple_sweep_waits_for_a_retreating_target_at_the_cast_range_edge() {
    let mut h = Host::new();
    h.units[1].pos = (122_000, 72_000);
    h.edit_state(|_, state| {
        *state = field();
        state.ultimate = Some(Ultimate::new(0, 1));
    });
    for t in 1..50 {
        if h.control.is_empty() {
            h.units[1].pos.0 += 1_800;
        }
        h.step(t);
        if t == 8 {
            assert!(h.damage.is_empty());
            assert!(h.control.is_empty());
        }
    }
    assert_eq!(h.damage, [(9, 1, 64), (24, 1, 64), (41, 1, 125)]);
    assert_eq!(h.control, [(10, 1, CcKindV1::Airborne.code(), 40)]);
    assert_eq!(
        h.clips
            .iter()
            .filter(|(_, tag)| tag.starts_with("ult_hit"))
            .map(|(t, _)| *t)
            .collect::<Vec<_>>(),
        [9, 24, 41]
    );
    assert!(h.units[0].pos.0 <= 122_000);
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
        h.step(t);
    }
    assert_eq!(h.damage, [(8, 1, 64)]);
    assert_eq!(h.control, [(9, 1, CcKindV1::Airborne.code(), 40)]);
    assert!(h
        .clips
        .iter()
        .all(|(_, tag)| !matches!(tag.as_str(), "ult_hit2" | "ult_hit3")));
}

#[test]
fn jungle_basic_hits_at_the_monster_edge_without_extending_lane_reach() {
    for (kind, distance, should_hit) in [
        (EntityKindV1::Jungle, 39_584, true),
        (EntityKindV1::Jungle, 40_001, false),
        (EntityKindV1::Champion, 23_001, false),
        (EntityKindV1::Minion, 23_001, false),
    ] {
        let mut host = Host::new();
        host.units[1].kind = kind;
        host.units[1].radius = 15_000;
        host.units[1].pos = (72_000 + distance, 72_000);
        host.sim(|sim| Move::Basic.apply(sim, 0, 0, InputTargetV1::target(1)));
        for tick in 1..=9 {
            host.step(tick);
        }
        assert_eq!(host.units[1].health, if should_hit { 1904 } else { 2000 }, "{kind:?} at {distance}");
    }
}

#[test]
fn jungle_basic_rechecks_range_and_visibility_when_the_hit_is_due() {
    for hides in [false, true] {
        let mut host = Host::new();
        host.units[1].kind = EntityKindV1::Jungle;
        host.units[1].radius = 15_000;
        host.units[1].pos = (112_000, 72_000);
        host.sim(|sim| Move::Basic.apply(sim, 0, 0, InputTargetV1::target(1)));
        if hides {
            host.units[1].visible = false;
        } else {
            host.units[1].pos.0 += 1;
        }
        for tick in 1..=9 {
            host.step(tick);
        }
        assert_eq!(host.units[1].health, 2000);
    }
}

#[test]
fn live_and_server_sfx_gates_do_not_mutate_the_unit_or_queue_effects() {
    for origin in [SimOriginKindV1::ServerPresim, SimOriginKindV1::ClientMatchView] {
        let mut h = Host::new();
        let live = origin == SimOriginKindV1::ClientMatchView;
        h.origin = origin;
        for (tick, eligible) in [(10, true), (10, false), (24, false), (25, true)] {
            h.now = tick;
            h.sim(|s| {
                let target = InputTargetV1::target(0);
                assert_eq!(audio::play_throttled_sfx(s, 0, "sound", 42, &target), live && eligible);
            });
        }
        assert_eq!(h.sounds.len(), if live { 2 } else { 0 });
        assert!(h.queued.is_empty());
        assert!(h.units[0].buffs.is_empty());
    }
}

#[test]
fn yin_and_lieh_share_live_voice_time_without_touching_combat() {
    let mut h = Host::new();
    h.origin = SimOriginKindV1::ClientMatchView;
    h.now = 100;
    h.sim(|s| {
        assert!(audio::play_priority_voice(s, 0, "mlbb_yin_voice_ult"));
        assert_eq!(audio::global_voice_remaining(s), Some(111));
    });
    h.now = 210;
    h.sim(|s| assert_eq!(audio::global_voice_remaining(s), Some(1)));
    h.now = 211;
    h.sim(|s| {
        assert_eq!(audio::global_voice_remaining(s), None);
        assert!(audio::play_priority_voice(s, 0, "mlbb_lieh_voice_skill"));
        assert_eq!(audio::global_voice_remaining(s), Some(105));
    });
    assert!(h.units[0].buffs.is_empty());
    assert!(h.queued.is_empty());
    assert_eq!(h.sounds, ["mlbb_yin_voice_ult", "mlbb_lieh_voice_skill"]);
}
