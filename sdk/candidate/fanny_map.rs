//! Identifies the map from the tower placements the game supplied at creation.
use mod_api_stable::{GameModeKindV1, StableSim};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

type Position = (u64, u64);
type TowerLayout = Vec<Position>;

static LAYOUTS: LazyLock<Mutex<HashMap<u32, TowerLayout>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Capture the host's towers array. Empty or malformed input clears stale data
/// for this mode so an older layout cannot identify a different match.
pub(super) fn capture(mode: GameModeKindV1, raw: &str) -> bool {
    let layout = parse_layout(raw);
    let mut layouts = LAYOUTS.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(layout) = layout {
        layouts.insert(mode.code(), layout);
        true
    } else {
        layouts.remove(&mode.code());
        false
    }
}

pub(super) fn identify(sim: &StableSim<'_>) -> Option<GameModeKindV1> {
    identify_for(sim, false)
}

pub(super) fn cable_mode(sim: &StableSim<'_>) -> Option<GameModeKindV1> {
    identify_for(sim, true)
}

fn identify_for(sim: &StableSim<'_>, cable: bool) -> Option<GameModeKindV1> {
    let mut positions = (0..sim.tower_count())
        .map(|index| {
            sim.get_entity(sim.tower_id_at(index))
                .map(|tower| tower.pos())
        })
        .collect::<Option<TowerLayout>>()?;
    positions.sort_unstable();
    let layouts = LAYOUTS.lock().unwrap_or_else(|error| error.into_inner());
    if cable {
        match_cable_layout(&layouts, &positions)
    } else {
        identify_layout(&layouts, &positions)
    }
}

// Composition Test exposes only this lane's towers, and destroyed towers
// disappear from the live inventory. A unique surviving subset is stronger
// evidence than the positions of two champions who happen to be in mid.
fn match_cable_layout(
    layouts: &HashMap<u32, TowerLayout>,
    positions: &[Position],
) -> Option<GameModeKindV1> {
    if let Some(exact) = identify_layout(layouts, positions) {
        return Some(exact);
    }
    if positions.is_empty() {
        // Late 0.8 lane tests can lose every tower. Keep the only layout
        // supplied by the host. Never break a tie using HashMap order.
        return if layouts.len() == 1 {
            GameModeKindV1::from_code(*layouts.keys().next()?)
        } else {
            None
        };
    }
    let mut matches = layouts.iter().filter(|(_, layout)| {
        // Both lists are sorted. Each tower can satisfy only one position.
        let mut towers = layout.iter();
        positions.iter().all(|pos| towers.any(|t| t == pos))
    });
    let mode = GameModeKindV1::from_code(*matches.next()?.0)?;
    matches.next().is_none().then_some(mode)
}

fn identify_layout(
    layouts: &HashMap<u32, TowerLayout>,
    positions: &[Position],
) -> Option<GameModeKindV1> {
    if positions.is_empty() {
        return None;
    }
    let mut matching = layouts
        .iter()
        .filter(|(_, layout)| layout.as_slice() == positions);
    let mode = GameModeKindV1::from_code(*matching.next()?.0)?;
    matching.next().is_none().then_some(mode)
}

// The stable map document stores each tower type as an object whose pos field
// contains one [x, y] pair per team. Other fields describe its gameplay.
pub(super) fn parse_layout(raw: &str) -> Option<TowerLayout> {
    let mut json = TowerJson(raw);
    json.take('[')?;
    let mut positions = Vec::new();
    loop {
        json.take('{')?;
        let mut pair = None;
        loop {
            let field = json.string()?;
            json.take(':')?;
            if field == "pos" {
                if pair.is_some() {
                    return None;
                }
                json.take('[')?;
                let blue = json.position()?;
                json.take(',')?;
                let red = json.position()?;
                json.take(']')?;
                pair = Some([blue, red]);
            } else {
                json.skip_field_value()?;
            }
            if json.take('}').is_some() {
                break;
            }
            json.take(',')?;
        }
        positions.extend(pair?);
        if json.take(']').is_some() {
            break;
        }
        json.take(',')?;
    }
    if !json.0.trim().is_empty() {
        return None;
    }
    positions.sort_unstable();
    Some(positions)
}

struct TowerJson<'a>(&'a str);

impl<'a> TowerJson<'a> {
    fn take(&mut self, token: char) -> Option<()> {
        self.0 = self.0.trim_start().strip_prefix(token)?;
        Some(())
    }

    fn string(&mut self) -> Option<&'a str> {
        self.take('"')?;
        let mut escaped = false;
        for (index, ch) in self.0.char_indices() {
            if ch == '"' && !escaped {
                let value = &self.0[..index];
                self.0 = &self.0[index + 1..];
                return Some(value);
            }
            escaped = ch == '\\' && !escaped;
        }
        None
    }

    fn coordinate(&mut self) -> Option<u64> {
        self.0 = self.0.trim_start();
        let digits = self.0.bytes().take_while(u8::is_ascii_digit).count();
        let value = self.0[..digits].parse().ok()?;
        self.0 = &self.0[digits..];
        Some(value)
    }

    fn position(&mut self) -> Option<Position> {
        self.take('[')?;
        let x = self.coordinate()?;
        self.take(',')?;
        let y = self.coordinate()?;
        self.take(']')?;
        Some((x, y))
    }

    // Skip the host's other fields, respecting nested containers and strings.
    // The host has already serialized and validated the enclosing JSON.
    fn skip_field_value(&mut self) -> Option<()> {
        self.0 = self.0.trim_start();
        let mut depth = 0usize;
        let mut string = false;
        let mut escaped = false;
        for (index, ch) in self.0.char_indices() {
            if string {
                match ch {
                    '"' if !escaped => string = false,
                    _ => escaped = ch == '\\' && !escaped,
                }
                continue;
            }
            match ch {
                '"' => string = true,
                '[' | '{' => depth += 1,
                '}' | ',' if depth == 0 && index > 0 => {
                    self.0 = &self.0[index..];
                    return Some(());
                }
                ']' | '}' => depth = depth.checked_sub(1)?,
                _ => {}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sorted_positions_from_both_teams_and_each_tower() {
        let raw = r#"[{"tier":"Twin","pos":[[90,80],[15,70]],"metadata":{"flags":[true,"x,}"]}},
                      {"pos":[[30,10],[2,60]],"tier":1}]"#;
        assert_eq!(
            parse_layout(raw),
            Some(vec![(2, 60), (15, 70), (30, 10), (90, 80)])
        );
    }

    #[test]
    fn malformed_or_empty_layout_supplies_no_map_evidence() {
        for raw in [
            "[]",
            r#"[{"pos":[[1,2]]}]"#,
            r#"[{"pos":[[1,2],[3,4],[5,6]]}]"#,
            r#"[{"pos":[[1,2],[3,4]]},{"tier":1}]"#,
        ] {
            assert!(parse_layout(raw).is_none(), "{raw}");
        }
    }

    #[test]
    fn cable_matches_a_live_lane_after_towers_fall_without_guessing_ties() {
        let moba = GameModeKindV1::Moba;
        let lane = GameModeKindV1::SingleLane;
        let a = (240_000, 720_000);
        let b = (592_000, 368_000);
        let c = (720_000, 240_000);
        let mut maps = HashMap::from([(moba.code(), vec![a, (368_000, 592_000), b, c])]);
        assert_eq!(match_cable_layout(&maps, &[a,b,c]), Some(moba));
        assert_eq!(match_cable_layout(&maps, &[a]), Some(moba));
        assert_eq!(identify_layout(&maps, &[a,b,c]), None);
        assert_eq!(match_cable_layout(&maps, &[]), Some(moba));
        assert_eq!(match_cable_layout(&maps, &[a,a]), None);
        assert_eq!(match_cable_layout(&maps, &[a,(777_000, 4)]), None);
        maps.insert(lane.code(), vec![a,b]);
        assert_eq!(match_cable_layout(&maps, &[]), None);
        assert_eq!(match_cable_layout(&maps, &[a]), None);
        assert_eq!(match_cable_layout(&maps, &[a,b]), Some(lane));
        assert_eq!(match_cable_layout(&maps, &[a,c]), Some(moba));
    }

    #[test]
    fn requires_one_mode_with_the_complete_exact_tower_inventory() {
        let moba = GameModeKindV1::Moba.code();
        let single_lane = GameModeKindV1::SingleLane.code();
        let positions = vec![(2, 60), (15, 70)];
        let mut layouts = HashMap::from([(moba, positions.clone())]);
        assert_eq!(
            identify_layout(&layouts, &positions).map(|mode| mode.code()),
            Some(moba)
        );
        assert!(identify_layout(&layouts, &positions[..1]).is_none());
        assert!(identify_layout(&layouts, &[(2, 60), (15, 71)]).is_none());
        assert!(identify_layout(&layouts, &[]).is_none());
        layouts.insert(single_lane, positions.clone());
        assert!(identify_layout(&layouts, &positions).is_none());
    }
}
