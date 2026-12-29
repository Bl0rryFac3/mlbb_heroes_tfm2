//! Presentation-only, scoped to one actor in one simulation. The ordinary
//! requests still go through play_voice. No delayed SDK effect or combat timer.
use super::*;

const ULT: usize = 0;
const PUNCH: usize = 1;
const KICK: usize = 2;
const NAMES: [&str; 3] = [
    "mlbb_yin_voice_ult",
    "mlbb_lieh_voice_skill",
    "mlbb_lieh_voice_skill2",
];
// The three casts can be 50 ticks apart in total. Give the ultimate at
// most 1.5 s to start, and allow for both preceding clips in a live combo.
const MAX_WAIT: [usize; 3] = [90, 240, 240];

#[derive(Default, Clone, Copy)]
pub(super) struct Voices {
    requested: [Option<usize>; 3],
    next: [usize; 3],
    wake: usize,
    seen: Option<usize>,
}

fn priority(slot: usize, lieh: bool) -> Option<usize> {
    match (slot, lieh) {
        (3, false) => Some(ULT),
        (1, true) => Some(PUNCH),
        (2, true) => Some(KICK),
        _ => None,
    }
}

impl Voices {
    fn observe(&mut self, now: usize) {
        if self.seen.is_some_and(|t| now < t || now - t > 1) {
            *self = Self::default();
        }
        self.seen = Some(now);
    }

    fn offer(&mut self, i: usize, now: usize) {
        if i == ULT {
            // A fresh real cast starts a new rotation, even after a failed pull.
            self.requested = [None; 3];
            self.wake = 0;
        }
        if now >= self.next[i] {
            self.requested[i].get_or_insert(now);
        }
    }

    fn due(&mut self, now: usize, warning: bool, lieh: bool) -> Option<usize> {
        for (i, at) in self.requested.iter_mut().enumerate() {
            if !(lieh || (i == ULT && warning))
                || at.is_some_and(|t| now.saturating_sub(t) > MAX_WAIT[i])
            {
                *at = None;
            }
        }
        if now < self.wake {
            return None;
        }
        (0..3)
            .filter(|&i| self.requested[i].is_some())
            .min_by_key(|&i| (i != ULT, self.requested[i], i))
    }

    // Defer only until a real channel vacancy. Do not reserve the channel,
    // restart a playing clip, or send a repeated native cast request.
    fn dispatch(&mut self, i: usize, now: usize, busy: Option<usize>) -> Option<usize> {
        if let Some(wait) = busy {
            self.wake = now.saturating_add(wait.max(1));
            return None;
        }
        let at = self.requested[i].take()?;
        self.next[i] = now.saturating_add(crate::audio::VOICE_ACTOR_COOLDOWN_TICKS);
        Some(at)
    }
}

pub(super) fn commit(s: &mut StableSim, id: usize, st: &mut State, slot: usize) {
    let Some(i) = priority(slot, st.lieh()) else {
        if st.voices.requested.iter().all(Option::is_none) {
            let line = match (slot, st.lieh()) {
                (0, true) => "mlbb_lieh_voice_basic",
                (0, false) => "mlbb_yin_voice_basic",
                (1, false) => "mlbb_yin_voice_skill",
                (2, false) => "mlbb_yin_voice_skill2",
                _ => return,
            };
            crate::audio::play_voice(s, id, line);
        }
        return;
    };
    let now = s.tick();
    st.voices.observe(now);
    st.voices.offer(i, now);
    pump(s, id, st);
}

pub(super) fn pump(s: &mut StableSim, id: usize, st: &mut State) {
    let now = s.tick();
    let lieh = st.lieh();
    let state = &mut st.voices;
    state.observe(now);
    let Some(i) = state.due(now, st.warning.is_some(), lieh) else {
        return;
    };
    if !crate::audio::voice_sim_is_audible(s) {
        *state = Voices::default();
        return;
    }
    let busy = crate::audio::global_voice_remaining(s);
    if let Some(at) = state.dispatch(i, now, busy) {
        let played = crate::audio::play_priority_voice(s, id, NAMES[i]);
        if std::env::var_os("MLBB_YIN_TRACE").is_some() {
            crate::wlog(format!(
                "YVOICE t={now} id={id} line={} cast={at} played={played}",
                NAMES[i]
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::voice_lock_ticks;

    #[test]
    fn routine_cues_stay_routine() {
        for s in 0..=2 {
            assert_eq!(priority(s, false), None);
        }
        assert_eq!(priority(0, true), None);
        assert_eq!(priority(1, true), Some(PUNCH));
        assert_eq!(priority(2, true), Some(KICK));
        assert_eq!(priority(3, false), Some(ULT));
    }

    #[test]
    fn recorded_lane_and_team_casts_fit_the_channel_in_order() {
        // Replay the actual commitment times, including a busy global gate.
        for (ult, kick, punch, busy) in [
            (8526usize, 8558, 8576, 0usize),
            (5928, 5960, 5978, 0),
            (19328, 19392, 19410, 31),
            (33076, 33108, 33126, 64),
        ] {
            let mut v = Voices::default();
            let mut free = ult + busy;
            let mut played = vec![];
            for t in ult..=ult + 450 {
                v.observe(t);
                if t == ult {
                    v.offer(ULT, t);
                }
                if t == kick {
                    v.offer(KICK, t);
                }
                if t == punch {
                    v.offer(PUNCH, t);
                }
                if let Some(i) = v.due(t, t < ult + 30, t >= ult + 30) {
                    let wait = if t < free { Some(free - t) } else { None };
                    if v.dispatch(i, t, wait).is_some() {
                        assert!(t >= free);
                        free = t + voice_lock_ticks(NAMES[i]);
                        played.push(i);
                    }
                }
            }
            assert_eq!(played, [ULT, KICK, PUNCH]);
        }
    }

    #[test]
    fn same_skill_cannot_spam_or_extend_the_pending_line() {
        let mut v = Voices::default();
        v.offer(PUNCH, 12);
        v.offer(PUNCH, 13);
        assert_eq!(v.dispatch(PUNCH, 25, None), Some(12));
        assert_eq!(v.dispatch(PUNCH, 25, None), None);
        v.offer(PUNCH, 27);
        assert_eq!(v.due(27, false, true), None);
        v.offer(PUNCH, 326);
        assert_eq!(v.due(326, false, true), Some(PUNCH));
    }

    #[test]
    fn a_failed_pull_or_expired_form_discards_the_waiting_voice() {
        for i in [ULT, KICK, PUNCH] {
            let mut v = Voices::default();
            v.offer(i, 0);
            assert_eq!(v.dispatch(i, 0, Some(55)), None);
            assert_eq!(v.due(20, false, false), None);
            assert_eq!(v.due(56, false, true), None);
        }
    }

    #[test]
    fn stale_casts_and_rewinds_cannot_replay_or_leak_to_another_actor() {
        for i in [ULT, KICK, PUNCH] {
            for t in [9, 12, 999] {
                let mut v = Voices::default();
                v.observe(10);
                v.offer(i, 10);
                v.observe(t);
                assert!(v.due(t, true, true).is_none());
            }
            let mut v = Voices::default();
            v.offer(i, 10);
            assert!(v.due(11 + MAX_WAIT[i], true, true).is_none());
        }
        let mut first = Voices::default();
        first.offer(ULT, 42);
        let mut other = Voices::default();
        assert_eq!(other.due(42, true, false), None);
        assert_eq!(first.due(42, true, false), Some(ULT));
    }

    #[test]
    fn shipped_lengths_match_the_shared_gate() {
        for (i, bytes) in [
            (
                ULT,
                include_bytes!("../../../sound/sfx/mlbb_heroes_clip_mlbb_yin_voice_ult.wav")
                    .as_slice(),
            ),
            (
                KICK,
                include_bytes!("../../../sound/sfx/mlbb_heroes_clip_mlbb_lieh_voice_skill2.wav")
                    .as_slice(),
            ),
            (
                PUNCH,
                include_bytes!("../../../sound/sfx/mlbb_heroes_clip_mlbb_lieh_voice_skill.wav")
                    .as_slice(),
            ),
        ] {
            assert_eq!(&bytes[..4], b"RIFF");
            let rate = u32::from_le_bytes(bytes[28..32].try_into().unwrap()) as usize;
            assert_eq!(&bytes[36..40], b"data");
            assert_eq!(
                voice_lock_ticks(NAMES[i]),
                ((bytes.len() - 44) * 60).div_ceil(rate)
            );
        }
    }
}
