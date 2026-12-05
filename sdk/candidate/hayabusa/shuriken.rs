use super::*;
use std::collections::{HashMap, HashSet};

pub(super) const COST: u8 = 30;
const OUT: usize = 18;
const BACK: usize = 15;
const REACH: f64 = 70_000.;
const RADIUS: f64 = 9_000.;

struct Blade {
    at: Point,
    end: Point,
    direction: Point,
    outbound: HashSet<usize>,
    returning: HashSet<usize>,
}

pub(super) struct Flight {
    start: usize,
    blades: [Blade; 3],
    origin: Point,
    ad: usize,
    hits: HashMap<usize, usize>,
}

pub(super) fn cast(
    sim: &mut StableSim<'_>,
    owner: usize,
    s: &mut State,
    from: Point,
    ad: usize,
    input: InputTargetV1,
) {
    let Some(dir) = aim(sim, from, input) else {
        return;
    };
    if s.energy < COST || granger::blocked(sim, owner, false) {
        return;
    }
    s.energy -= COST;
    let origin = along(from, dir, 6_000.);
    let blades = [-0.23, 0., 0.23].map(|angle| {
        let direction = rotate(dir, angle);
        Blade {
            at: origin,
            end: along(origin, direction, REACH),
            direction,
            outbound: HashSet::new(),
            returning: HashSet::new(),
        }
    });
    s.blades.push(Flight {
        start: sim.tick(),
        blades,
        origin,
        ad,
        hits: HashMap::new(),
    });
    sound(sim, owner, 4381, "mlbb_gusion_sfx_s2_throw", from);
    trace(
        sim,
        owner,
        format_args!("s1_release from={origin:?} energy={}", s.energy),
    );
}

pub(super) fn falloff(raw: usize, first: bool, jungle: bool) -> usize {
    if first {
        raw
    } else {
        raw * if jungle { 50 } else { 30 } / 100
    }
}

pub(super) fn step(sim: &mut StableSim<'_>, owner: usize, s: &mut State, at: Point, team: usize) {
    if s.blades.is_empty() {
        return;
    }
    let now = sim.tick();
    let mut flights = std::mem::take(&mut s.blades);
    for flight in &mut flights {
        let age = now.saturating_sub(flight.start);
        if age > OUT + BACK {
            continue;
        }
        let back = age > OUT;
        for (i, b) in flight.blades.iter_mut().enumerate() {
            let next = if back {
                lerp(b.at, at, 1. / (OUT + BACK + 1 - age) as f64)
            } else {
                let len = distance(flight.origin, b.end) * age as f64 / OUT as f64;
                along(flight.origin, b.direction, len)
            };
            let receipts = if back {
                &mut b.returning
            } else {
                &mut b.outbound
            };
            let mut landing: Vec<_> = targets(sim, team)
                .filter(|e| !receipts.contains(&e.id))
                .filter_map(|e| crossing(e.at, b.at, next, RADIUS).map(|t| (t, e.id)))
                .collect();
            landing.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (_, id) in landing {
                let Some(enemy) = sim.get_entity(id).and_then(|e| enemy(e, team, false)) else {
                    continue;
                };
                receipts.insert(id);
                let times = flight.hits.entry(id).or_default();
                let dmg = falloff(72 + flight.ad * 60 / 100, *times == 0, camp(enemy.kind));
                *times += 1;
                strike(sim, owner, s, enemy, dmg, Hit::Shuriken);
                if enemy.kind == EntityKindV1::Champion || back && *times == 2 {
                    trace(
                        sim,
                        owner,
                        format_args!(
                            "s1_contact blade={i} return={back} target={id} n={times} energy={}",
                            s.energy
                        ),
                    );
                }
            }
            b.at = next;
            if pure_art(sim) {
                view(sim, owner, &format!("shuriken_{}", (age / 2 + i) % 5), next);
            }
        }
    }
    flights.retain(|f| now < f.start + OUT + BACK);
    s.blades = flights;
}
