//! Single sampled body, in the same view pipeline as X.Borg. Body and
//! abortable tells last only one sample. They cannot finish a cancelled cast.
use super::*;
#[derive(Clone, Copy, Default)]
pub(super) struct Body {
    pub last: Point,
    pub left: bool,
    pub action: Option<(&'static str, usize, usize)>,
    pub next: usize,
}
impl Body {
    pub fn pose(&mut self, key: &'static str, t: usize, len: usize) {
        self.action = Some((key, t, len));
        self.next = t;
    }
}
pub(super) fn visible(s: &StableSim) -> bool {
    s.sim_origin()
        .and_then(|o| SimOriginKindV1::from_code(o.kind))
        != Some(SimOriginKindV1::ServerPresim)
}
pub(super) fn cue(s: &mut StableSim, id: usize, n: usize, st: &mut State) {
    if crate::audio::voice_sim_is_audible(s) {
        // Only committed actions generate voice requests. Effects remain on the cast tick.
        voice::commit(s, id, st, n);
        let snd = [
            "mlbb_aldous_atk_hit",
            "mlbb_gusion_sfx_s1_recast",
            "mlbb_gusion_sfx_ult_recast",
            "mlbb_harley_sfx_ring_pulse",
        ][n];
        crate::audio::play_throttled_sfx(s, id, snd, 5150 + n, &InputTargetV1::target(id));
    }
}
fn show(s: &mut StableSim, id: usize, key: &str, p: Point) {
    if visible(s) {
        s.play_view_effect(
            &format!("mlbb_yin_{key}"),
            id,
            &InputTargetV1::pos(p.0, p.1),
            0,
            0,
            0,
        );
    }
}
fn side(left: bool) -> &'static str {
    if left {
        "l"
    } else {
        "r"
    }
}
pub(super) fn fx(s: &mut StableSim, id: usize, n: usize, p: Point, left: bool) {
    show(s, id, &format!("fx{n}_{}", side(left)), p);
}
pub(super) fn sample(s: &mut StableSim, id: usize, n: usize, p: Point, left: bool, f: usize) {
    show(s, id, &format!("fx{n}_{}_{f}", side(left)), p);
}
pub(super) fn death(s: &mut StableSim, id: usize, p: Point, lieh: bool, left: bool) {
    show(
        s,
        id,
        &format!("{}_dead_{}", if lieh { "lieh" } else { "yin" }, side(left)),
        p,
    );
}
fn frame(name: &str, lieh: bool, elapsed: usize, len: usize) -> usize {
    match name {
        "attack" => {
            if elapsed < 8 {
                elapsed * 6 / 8
            } else {
                6 + ((elapsed - 8) * 7 / 12).min(6)
            }
        }
        "run" => elapsed * 13 / len,
        "skill" if !lieh => (elapsed / 2).min(2) * 3,
        "skill" => {
            let prev = HITS.iter().copied().rev().find(|&h| elapsed >= h);
            let next = HITS.iter().copied().find(|&h| h > elapsed);
            match (prev, next) {
                (None, _) => elapsed * 6 / 12,
                (Some(p), _) if elapsed - p <= 2 => 6,
                (Some(p), Some(n)) => {
                    if elapsed - p < 5 {
                        7
                    } else {
                        ((elapsed - p - 5) * 6 / (n - p - 5)).min(5)
                    }
                }
                _ => {
                    if elapsed < 128 {
                        7
                    } else {
                        8
                    }
                }
            }
        }
        _ => elapsed * 9 / len,
    }
}
pub(super) fn draw(s: &mut StableSim, id: usize, st: &mut State) {
    let t = s.tick();
    if st.reveal_refresh || !visible(s) || t < st.visual.next {
        return;
    }
    let Some(p) = at(s, id) else { return };
    let moving = dist(st.visual.last, p) > 100.;
    let lieh = st.lieh();
    let (name, dt, len) = if let Some((name, start, len)) = st
        .visual
        .action
        .filter(|&(_, start, len)| t >= start && t < start + len)
    {
        (name, t - start, len)
    } else if moving {
        if p.0 != st.visual.last.0 {
            st.visual.left = p.0 < st.visual.last.0;
        }
        let len = if lieh { 20 } else { 24 };
        ("run", t % len, len)
    } else {
        let len = if lieh { 42 } else { 48 };
        ("idle", t % len, len)
    };
    let left = st.visual.left;
    let f = frame(name, lieh, dt, len);
    let actor = if lieh { "lieh" } else { "yin" };
    show(s, id, &format!("{actor}_{name}_{}_{f}", side(left)), p);
    if t % 4 == 0 && solo(s, id) {
        sample(s, id, 2, p, false, t / 4 % 9);
    }
    if t < st.charge {
        let hand = (
            if left {
                p.0.saturating_sub(11000)
            } else {
                p.0 + 11000
            },
            p.1.saturating_sub(21000),
        );
        sample(s, id, 3, hand, left, t / 2 % 9);
    }
    st.visual.last = p;
    st.visual.next = t + 2;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contact_frames() {
        assert_eq!(frame("attack", false, 8, 20), 6);
        for hit in HITS {
            assert_eq!(frame("skill", true, hit, 132), 6);
        }
        for n in 0..132 {
            assert!(frame("skill", true, n, 132) < 9);
        }
    }
}
