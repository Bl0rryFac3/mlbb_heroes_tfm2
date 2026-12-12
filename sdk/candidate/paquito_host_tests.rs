//! Exercise the real effect and passive calls with a host-owned cooldown clock.
use super::*;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

struct Fixture {
    now: usize,
    match_id: u64,
    deadlines: [usize; 3],
    chosen: Skill,
    locked: bool,
    queued: Vec<InputTargetV1>,
    spends: Vec<usize>,
}

impl Fixture {
    fn run<T>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> T) -> T {
        let mut table: SimVtableV1 = unsafe { std::mem::zeroed() };
        table.size = size_of::<SimVtableV1>();
        table.tick = Some(tick);
        table.sim_origin = Some(origin);
        table.entity_is_valid = Some(valid);
        table.entity_is_alive = Some(valid);
        table.entity_is_targetable = Some(valid);
        table.entity_pos = Some(position);
        table.entity_cooldown = Some(cooldown);
        table.entity_reduce_cooldown = Some(refund);
        table.queue_effect = Some(queue);
        let mut ctx = SimCtxV1 {
            size: size_of::<SimCtxV1>(),
            sim: &table,
            frame: ptr::null(),
            state: ptr::from_mut(self).cast(),
        };
        f(&mut unsafe { StableSim::from_raw(&mut ctx).unwrap() })
    }
}

unsafe extern "C" fn tick(p: *const c_void) -> usize {
    (*(p as *const Fixture)).now
}

unsafe extern "C" fn origin(p: *const c_void, out: *mut SimOriginV1) -> bool {
    *out = SimOriginV1 {
        match_id: (*(p as *const Fixture)).match_id,
        kind: SimOriginKindV1::ServerPresim.code(),
        ..SimOriginV1::default()
    };
    true
}

unsafe extern "C" fn valid(_: *const c_void, handle: EntityHandleV1) -> bool {
    handle.id() == Some(0)
}

unsafe extern "C" fn position(
    _: *const c_void,
    _: EntityHandleV1,
    x: *mut u64,
    y: *mut u64,
) -> bool {
    *x = 450_000;
    *y = 520_000;
    true
}

unsafe extern "C" fn cooldown(
    p: *const c_void,
    _: EntityHandleV1,
    slot: u32,
    out: *mut CooldownV1,
) -> bool {
    let host = &*(p as *const Fixture);
    let Some(index) = [Skill::Punch, Skill::Jab, Skill::Knockout]
        .iter()
        .position(|s| s.slot().code() == slot)
    else {
        return false;
    };
    let remaining = host.deadlines[index].saturating_sub(host.now);
    *out = CooldownV1 {
        remaining,
        unlocked: !host.locked,
        charges: usize::from(remaining == 0),
        max_charges: 1,
        ..CooldownV1::default()
    };
    true
}

unsafe extern "C" fn refund(p: *mut c_void, _: EntityHandleV1, _: u32, ticks: usize) -> bool {
    (*(p as *mut Fixture)).spends.push(ticks);
    true
}

unsafe extern "C" fn queue(
    p: *mut c_void,
    name: *const u8,
    len: usize,
    _: u32,
    _: usize,
    aim: *const InputTargetV1,
    _: usize,
) -> bool {
    let host = &mut *(p as *mut Fixture);
    let name = std::str::from_utf8(std::slice::from_raw_parts(name, len)).unwrap_or("");
    if name != format!("mlbb_heroes:paquito_enhanced_{}", host.chosen.name()) {
        return false;
    }
    host.queued.push(*aim);
    true
}

#[test]
fn all_three_enhanced_slots_dispatch_once_and_preserve_native_deadlines() {
    static MATCH: AtomicU64 = AtomicU64::new(1);
    for skill in [Skill::Jab, Skill::Punch, Skill::Knockout] {
        for cooling in [true, false] {
            let deadlines = if cooling { [453, 420, 1130] } else { [0, 0, 0] };
            let mut host = Fixture {
                now: 100,
                match_id: MATCH.fetch_add(1, Ordering::Relaxed),
                deadlines,
                chosen: skill,
                locked: false,
                queued: Vec::new(),
                spends: Vec::new(),
            };
            let mut passive = Passive::default();
            let aim = InputTargetV1::pos(478_000, 520_000);
            let key = host.run(|sim| {
                let key = crate::entity_key_ro(sim, 0);
                states().insert(
                    key,
                    State {
                        stance: Stance(3),
                        intent: Some(Intent {
                            tick: 100,
                            skill,
                            aim,
                        }),
                        ..State::default()
                    },
                );
                passive.on_update(sim, 0, 0, 0);
                key
            });
            assert_eq!(host.queued, vec![aim]);
            host.now += 1;
            host.run(|sim| {
                let expected = sim.get_entity(0).unwrap().cooldown(skill.slot()).unwrap();
                let effect = Start(skill, true);
                effect.apply(sim, 0, 0, aim);
                effect.apply(sim, 0, 0, aim);
                let actual = sim.get_entity(0).unwrap().cooldown(skill.slot()).unwrap();
                assert_eq!(expected.remaining, actual.remaining);
                assert_eq!(expected.charges, actual.charges);
            });
            let state = states().remove(&key).unwrap();
            assert!(!state.stance.ready());
            assert!(state.cast.unwrap().enhanced);
            assert!(state.queued.is_none());
            assert!(host.spends.is_empty());
        }
    }
}
