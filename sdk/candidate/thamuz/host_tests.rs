//! Stable ABI mock for two owners using the same local throw number.
use super::*;
use std::{ffi::c_void, mem::size_of, ptr};
#[derive(Default)]
struct Clock {
    left: [usize; 2],
    refunds: Vec<(usize, u32, usize)>,
}
unsafe extern "C" fn read(
    p: *const c_void,
    h: EntityHandleV1,
    slot: u32,
    out: *mut CooldownV1,
) -> bool {
    if slot != SkillSlotV1::Skill.code() {
        return false;
    }
    let Some(i) = h.id().filter(|&i| i < 2) else {
        return false;
    };
    *out = CooldownV1 {
        remaining: (&*(p as *const Clock)).left[i],
        unlocked: true,
        ..Default::default()
    };
    true
}
unsafe extern "C" fn refund(p: *mut c_void, h: EntityHandleV1, slot: u32, n: usize) -> bool {
    let Some(i) = h.id().filter(|&i| i < 2) else {
        return false;
    };
    let host = &mut *(p as *mut Clock);
    host.refunds.push((i, slot, n));
    host.left[i] = host.left[i].saturating_sub(n);
    true
}
impl Clock {
    fn run(&mut self, f: impl FnOnce(&mut Sim)) {
        let mut vt: SimVtableV1 = unsafe { std::mem::zeroed() };
        vt.size = size_of::<SimVtableV1>();
        vt.entity_is_valid = Some(valid);
        vt.entity_cooldown = Some(read);
        vt.entity_reduce_cooldown = Some(refund);
        let mut ctx = SimCtxV1 {
            size: size_of::<SimCtxV1>(),
            sim: &vt,
            frame: ptr::null(),
            state: ptr::from_mut(self).cast(),
        };
        f(&mut unsafe { StableSim::from_raw(&mut ctx).unwrap() })
    }
}
#[test]
fn paired_catches_are_local_and_spend_only_current_cooldown() {
    let (mut a, mut b) = (State::default(), State::default());
    let mut host = Clock {
        left: [213, 197],
        ..Default::default()
    };
    a.reset.lift(Some(81));
    b.reset.lift(Some(81));
    host.run(|s| {
        a.award(s, 0, 81, true);
        b.award(s, 1, 81, false);
        a.award(s, 0, 80, false);
    });
    assert!(host.refunds.is_empty());
    host.left[0] -= 3;
    host.run(|s| {
        b.award(s, 1, 81, true);
        a.award(s, 0, 81, false);
        a.award(s, 0, 81, true);
        b.award(s, 1, 81, false);
    });
    let slot = SkillSlotV1::Skill.code();
    assert_eq!(host.refunds, [(1, slot, 197), (0, slot, 210)]);
}
#[test]
fn interrupted_landing_denies_refund_but_preserves_catch() {
    let mut a = State::default();
    let mut host = Clock {
        left: [259, 130],
        ..Default::default()
    };
    a.reset.lift(Some(3));
    a.rage.catch(120, 3);
    host.run(|s| {
        a.award(s, 0, 3, false);
        a.reset.cancel();
        a.award(s, 0, 3, true);
    });
    assert_eq!(a.rage.ready, 300);
    assert!(host.refunds.is_empty());
}
unsafe extern "C" fn valid(_: *const c_void, h: EntityHandleV1) -> bool {
    h.id().is_some_and(|i| i < 2)
}
