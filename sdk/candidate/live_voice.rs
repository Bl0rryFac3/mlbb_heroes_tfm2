// The live viewer must not submit extra effects to the simulation. The game
// assigns an RNG sample to each effect, even when it only plays a sound.
// Buffs used as voice gates can also refresh cached combat stats on one side.
// Store those gates and deferred requests together on the viewer's thread.
use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct Channel {
    scope: Option<crate::SimScope>,
    tick: usize,
    busy_until: usize,
    actor: HashMap<usize, usize>,
    sounds: HashMap<(usize, usize), usize>,
    retries: HashMap<(usize, &'static str), usize>,
    pending: Vec<(usize, usize, &'static str)>,
}
impl Channel {
    fn observe(&mut self, scope: crate::SimScope, now: usize) {
        if self.scope != Some(scope) || self.tick > now {
            *self = Self {
                scope: Some(scope),
                ..Default::default()
            };
        }
        self.tick = now;
    }
    fn arm(&mut self, entity: usize, duration: usize) {
        self.actor.retain(|_, end| *end > self.tick);
        self.actor
            .insert(entity, self.tick.saturating_add(VOICE_ACTOR_COOLDOWN_TICKS));
        self.busy_until = self.tick.saturating_add(duration);
    }
    fn sound(&mut self, entity: usize, cue: usize) -> bool {
        self.sounds.retain(|_, end| *end > self.tick);
        if self.sounds.contains_key(&(entity, cue)) {
            return false;
        }
        self.sounds.insert(
            (entity, cue),
            self.tick.saturating_add(SFX_DUPLICATE_WINDOW_TICKS),
        );
        true
    }
    fn take_slot(&mut self, entity: usize, suffix: &'static str) -> bool {
        self.retries.retain(|_, end| *end > self.tick);
        if self.retries.contains_key(&(entity, suffix)) {
            return false;
        }
        self.retries.insert(
            (entity, suffix),
            self.tick.saturating_add(VOICE_RETRY_MARK_TICKS),
        );
        true
    }
    fn defer(&mut self, entity: usize, suffix: &'static str, delay: usize) -> bool {
        if self
            .pending
            .iter()
            .any(|&(_, e, s)| e == entity && s == suffix)
        {
            return false;
        }
        self.pending
            .push((self.tick.saturating_add(delay.max(1)), entity, suffix));
        true
    }
    fn due(&mut self) -> Vec<(usize, &'static str)> {
        let mut due = vec![];
        self.pending.retain(|&(deadline, entity, suffix)| {
            if self.tick < deadline {
                return true;
            }
            due.push((entity, suffix));
            false
        });
        due
    }
}
thread_local! { static CHANNEL: RefCell<Channel> = RefCell::default(); }
pub(super) fn active(sim: &StableSim<'_>) -> bool {
    sim.sim_origin()
        .is_some_and(|o| o.kind == SimOriginKindV1::ClientMatchView.code())
}
fn with<R>(sim: &StableSim<'_>, f: impl FnOnce(&mut Channel) -> R) -> R {
    CHANNEL.with(|cell| {
        let mut channel = cell.borrow_mut();
        channel.observe(crate::SimScope::of(sim), sim.tick());
        f(&mut channel)
    })
}
pub(super) fn remaining(sim: &StableSim<'_>) -> Option<usize> {
    with(sim, |c| {
        (c.busy_until > c.tick).then(|| c.busy_until - c.tick)
    })
}
pub(super) fn locked(sim: &StableSim<'_>, id: usize) -> bool {
    with(sim, |c| c.actor.get(&id).is_some_and(|end| *end > c.tick))
}
pub(super) fn arm(sim: &StableSim<'_>, id: usize, line: &str) {
    // A path clip can outlive its actor. Its own playback gate still applies,
    // but it must not leave a phantom simulation lock on a missing champion.
    if sim.get_entity(id).is_some() {
        with(sim, |c| c.arm(id, voice_lock_ticks(line)));
    }
}
pub(super) fn release(sim: &StableSim<'_>, id: usize) {
    with(sim, |c| {
        c.actor.remove(&id);
        c.busy_until = 0;
    });
}
pub(super) fn sound(sim: &StableSim<'_>, id: usize, cue: usize) -> bool {
    with(sim, |c| c.sound(id, cue))
}
pub(super) fn slot(sim: &StableSim<'_>, id: usize, suffix: &'static str) -> bool {
    with(sim, |c| c.take_slot(id, suffix))
}
pub(super) fn defer(sim: &StableSim<'_>, id: usize, suffix: &'static str, delay: usize) -> bool {
    with(sim, |c| c.defer(id, suffix, delay))
}
pub(crate) fn tick(sim: &mut StableSim<'_>) {
    if !active(sim) {
        return;
    }
    if sim.is_end() {
        CHANNEL.with(|c| *c.borrow_mut() = Channel::default());
        return;
    }
    // Release the borrow before dispatch. A priority cue can request one retry.
    for (id, suffix) in with(sim, Channel::due) {
        if sim.get_entity(id).is_none() {
            continue;
        }
        if let Some(&(suffix, line, priority, bypass_actor_gate)) =
            VOICE_CUES.iter().find(|v| v.0 == suffix)
        {
            VoiceCue {
                suffix,
                line,
                priority,
                bypass_actor_gate,
            }
            .apply(sim, 0, id, InputTargetV1::target(id));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeat_sounds_are_limited_per_entity_and_cue() {
        let mut c = Channel::default();
        let s = crate::SimScope::default();
        c.observe(s, 40);
        assert!(c.sound(7, 2));
        assert!(!c.sound(7, 2));
        assert!(c.sound(8, 2));
        assert!(c.sound(7, 3));
        c.observe(s, 54);
        assert!(!c.sound(7, 2));
        c.observe(s, 55);
        assert!(c.sound(7, 2));
    }
    #[test]
    fn tick_gates_deduplicate_and_expire() {
        let mut c = Channel::default();
        let s = crate::SimScope::default();
        c.observe(s, 10);
        c.arm(3, 90);
        assert_eq!(c.busy_until, 100);
        assert!(c.take_slot(3, "x"));
        assert!(!c.take_slot(3, "x"));
        assert!(c.defer(3, "x", 91));
        assert!(!c.defer(3, "x", 91));
        assert!(c.defer(5, "y", 91));
        c.observe(s, 100);
        assert!(c.due().is_empty());
        c.observe(s, 101);
        assert_eq!(c.due(), vec![(3, "x"), (5, "y")]);
        assert!(c.due().is_empty());
        c.observe(s, 610);
        assert!(c.take_slot(3, "x"));
    }
    #[test]
    fn matches_and_rewinds_drop_stale_audio() {
        let mut c = Channel::default();
        let mut s = crate::SimScope::default();
        c.observe(s, 10);
        c.defer(3, "y", 1);
        c.arm(3, 90);
        c.observe(s, 2);
        assert!(c.pending.is_empty());
        assert_eq!(c.busy_until, 0);
        c.defer(4, "x", 5);
        s.match_id = 9;
        c.observe(s, 7);
        assert!(c.due().is_empty());
    }
}
