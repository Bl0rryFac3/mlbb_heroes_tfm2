//! Optional, compiled into the caller. No changes to the host ABI.
//! Only the neutral/marked-champion pairing has a different damage rule.
use crate::{EntityKindV1, StableSim};
type Point = (u64, u64);
fn neutral(k: Option<EntityKindV1>) -> bool {
    matches!(
        k,
        Some(EntityKindV1::Jungle | EntityKindV1::Epic | EntityKindV1::Serpen)
    )
}
fn marker(name: &str, duration: usize) -> bool {
    duration > 0
        && name.strip_prefix("mlbb_yin_duel_").is_some_and(|s| {
            !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()) && s.parse::<usize>().is_ok()
        })
}
// Keep an ordinary camp move, including walks, legal. Check a jump into the
// immediate fight, even for peers that do not know the map or arena grid.
fn intrusion(old: Point, to: Point, p: Point) -> bool {
    let close = |q: Point| q.0.abs_diff(p.0) <= 72000 && q.1.abs_diff(p.1) <= 45000;
    !close(old) && close(to) && old.0.abs_diff(to.0).max(old.1.abs_diff(to.1)) > 8000
}
impl StableSim<'_> {
    fn yin_marked(&self, id: usize) -> bool {
        let Some(e) = self.get_entity(id) else {
            return false;
        };
        e.is_champion()
            && (0..e.buff_count()).any(|j| {
                e.buff_at(j)
                    .is_some_and(|b| marker(b.name(), b.duration_tick))
            })
    }
    /// Test at the point of effect, before consuming charges or spawning any
    /// follow-up effects. This rule is only for monster / duelist damage.
    pub fn yin_allows_damage(&self, from: usize, to: usize) -> bool {
        if from == to {
            return true;
        }
        if neutral(self.get_entity(from).and_then(|e| e.kind())) {
            return !self.yin_marked(to);
        }
        !neutral(self.get_entity(to).and_then(|e| e.kind())) || !self.yin_marked(from)
    }
    /// Reject sudden entries next to either active fighter before the host write.
    pub fn yin_allows_neutral_move(&self, id: usize, x: u64, y: u64) -> bool {
        let Some(m) = self.get_entity(id) else {
            return true;
        };
        if !neutral(m.kind()) || !m.is_alive() {
            return true;
        }
        let old = m.pos();
        for i in 0..self.player_count() {
            let Some(e) = self.player_at(i).and_then(|p| p.champion()) else {
                continue;
            };
            if e.is_alive() && intrusion(old, (x, y), e.pos()) && self.yin_marked(e.id()) {
                return false;
            }
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_live_reserved_tokens() {
        assert!(marker("mlbb_yin_duel_4", 1));
        for s in [
            "mlbb_yin_duel_",
            "mlbb_yin_duel_x",
            "mlbb_yin_duel_-1",
            "mlbb_yin_lieh_defence",
            "other",
        ] {
            assert!(!marker(s, 480))
        }
        assert!(!marker("mlbb_yin_duel_0", 0))
    }
    #[test]
    fn only_neutral_bodies() {
        use EntityKindV1::*;
        for k in [Jungle, Epic, Serpen] {
            assert!(neutral(Some(k)))
        }
        for k in [Champion, Summon, Minion] {
            assert!(!neutral(Some(k)))
        }
        assert!(!neutral(None))
    }
    #[test]
    fn walks_and_safe_moves_remain_legal() {
        let p = (320000, 640000);
        let far = (550000, 180000);
        assert!(intrusion(far, p, p));
        assert!(!intrusion(far, (500000, 430000), p));
        assert!(!intrusion((392700, 640000), (391900, 640000), p));
        assert!(!intrusion((344000, 640000), p, p));
        assert!(intrusion(far, (270000, 620000), p))
    }
}
