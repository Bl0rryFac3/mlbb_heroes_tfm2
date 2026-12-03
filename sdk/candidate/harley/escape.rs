use super::*;
use crate::{distance, granger, sun, Grid};

const BLINK: f64 = 36_000.;
const WINDOW: usize = 210;
const COOLDOWN: usize = 660;
const RUN_TIME: usize = 90;
const SPEED: &str = "mlbb_harley_escape_speed";
const SLOT: SkillSlotV1 = SkillSlotV1::Skill2;

struct Hat {
    at: Point,
    expires: usize,
    open_at: Option<usize>,
}

#[derive(Default)]
pub(super) struct Escape {
    hat: Option<Hat>,
    ready_at: usize,
    reconcile_at: Option<usize>,
    haste_since: Option<usize>,
}

impl Escape {
    pub(super) fn active(&self, now: usize) -> bool {
        self.hat.is_some()
            || self.ready_at > now
            || self.reconcile_at.is_some()
            || self.haste_since.is_some()
    }

    pub(super) fn deadline(&self) -> usize {
        self.ready_at
    }

    pub(super) fn restore(&mut self, deadline: usize) {
        self.ready_at = deadline;
    }

    pub(super) fn clear_hat(&mut self) {
        self.hat = None;
        self.haste_since = None;
    }
}

fn destination(grid: &Grid, from: Point, dir: Point, length: f64) -> Option<Point> {
    (0..=(length / 1_000.) as usize)
        .map(|n| shift(from, dir, length - n as f64 * 1_000.))
        .find(|&(x, y)| !grid.solid(x, y) && distance(from, (x, y)) >= 3_000.)
}

pub(super) fn safe(sim: &StableSim<'_>, team: usize, from: Point, to: Point) -> bool {
    (0..sim.tower_count())
        .filter_map(|i| sim.get_entity(sim.tower_id_at(i)))
        .filter(|tower| tower.team() != team && tower.is_alive())
        .all(|tower| distance(to, point(&tower)) + 1. >= distance(from, point(&tower)).min(54_000.))
}

fn teleport(sim: &mut StableSim<'_>, owner: usize, at: Point) -> bool {
    sim.entity_set_pos(owner, world_u64(at.0), world_u64(at.1))
}

fn haste(sim: &mut StableSim<'_>, owner: usize, age: usize) {
    sim.entity_remove_buff(owner, SPEED);
    if age < RUN_TIME {
        let mut buff = BuffV1::timed(SPEED, 10.min(RUN_TIME - age));
        buff.move_speed_mult = (30 * (RUN_TIME - age) / RUN_TIME) as i32;
        sim.add_buff(owner, &buff);
    }
}

pub(super) fn cast(sim: &mut StableSim<'_>, owner: usize, input: InputTargetV1) {
    let Some(actor) = sim.get_entity(owner).filter(|e| e.is_alive()) else {
        return;
    };
    let from = point(&actor);
    let now = sim.tick();
    let key = entity_key(sim, owner);
    let mut escape = std::mem::take(&mut states().entry(key).or_default().escape);
    if now < escape.ready_at {
        if let Some(hat) = escape.hat.as_mut().filter(|hat| now < hat.expires) {
            if !granger::blocked(sim, owner, true)
                && !granger::ground(sim).solid(hat.at.0, hat.at.1)
                && teleport(sim, owner, hat.at)
            {
                sun::animate(sim, owner, "skill2_return", 16);
                view(sim, owner, "mlbb_harley_smoke", from);
                view(sim, owner, "mlbb_harley_smoke", hat.at);
                sound(sim, owner, "mlbb_gusion_sfx_s1_recast", 4003, pos(hat.at));
                trace(
                    sim,
                    owner,
                    format_args!("escape_return at={:?} ready={}", hat.at, escape.ready_at),
                );
                escape.hat = None;
                escape.reconcile_at = Some(now + 1);
            } else {
                hat.open_at = Some(now + 1);
            }
        } else {
            escape.hat = None;
            escape.reconcile_at = Some(now + 1);
        }
    } else if !granger::blocked(sim, owner, true) {
        escape.hat = None;
        if let Some(dir) = aim(sim, from, input) {
            let reach = if input.kind == InputTargetKindV1::Pos.code() {
                distance(from, (input.x as f64, input.y as f64)).min(BLINK)
            } else {
                BLINK
            };
            if let Some(to) = destination(&granger::ground(sim), from, dir, reach) {
                let cd = sim
                    .get_entity(owner)
                    .and_then(|e| e.cooldown(SLOT))
                    .map(|cd| {
                        if cd.remaining == 0 {
                            cd.cooltime
                        } else {
                            cd.remaining
                        }
                    })
                    .filter(|cd| *cd > 0)
                    .unwrap_or(COOLDOWN);
                if teleport(sim, owner, to) {
                    // The host starts the cooldown when committing this action.
                    escape.ready_at = now + cd;
                    escape.hat = Some(Hat {
                        at: from,
                        expires: (now + WINDOW).min(escape.ready_at),
                        open_at: Some(now + 1),
                    });
                    escape.haste_since = Some(now);
                    haste(sim, owner, 0);
                    view(sim, owner, "mlbb_harley_smoke", from);
                    view(sim, owner, "mlbb_harley_smoke", to);
                    combat_voice(sim, owner, "skill2", "mlbb_gusion_sfx_ult_recast", 4002, pos(to));
                    trace(
                        sim,
                        owner,
                        format_args!(
                            "escape_out hat={from:?} to={to:?} ready={}",
                            escape.ready_at
                        ),
                    );
                }
            }
        }
    }
    states().entry(key).or_default().escape = escape;
}

pub(super) fn update(sim: &mut StableSim<'_>, owner: usize, escape: &mut Escape) {
    let now = sim.tick();
    if escape.reconcile_at.is_some_and(|at| now >= at) {
        if let Some(cd) = sim.get_entity(owner).and_then(|e| e.cooldown(SLOT)) {
            let remain = escape.ready_at.saturating_sub(now);
            if cd.remaining > remain {
                sim.entity_reduce_cooldown(owner, SLOT, cd.remaining - remain);
            }
        }
        escape.reconcile_at = None;
    }
    if !sim.get_entity(owner).is_some_and(|actor| actor.is_alive()) {
        escape.clear_hat();
        return;
    }
    if escape.hat.as_ref().is_some_and(|hat| now >= hat.expires) {
        escape.hat = None;
        trace(
            sim,
            owner,
            format_args!("escape_expired ready={}", escape.ready_at),
        );
    }
    if let Some(hat) = escape.hat.as_mut() {
        if hat.open_at.is_some_and(|open| now >= open) {
            if !sim.entity_reduce_cooldown(owner, SLOT, usize::MAX) {
                trace(sim, owner, format_args!("escape_host_has_no_recast"));
                escape.hat = None;
            } else {
                hat.open_at = None;
            }
        }
        if let Some(hat) = &escape.hat {
            // Short persistent cels leave no stale hat after a return.
            if now % 3 == 0 {
                view(
                    sim,
                    owner,
                    &format!("mlbb_harley_hat_{}", (now / 8) % 5),
                    hat.at,
                );
            }
        }
    }
    if let Some(start) = escape.haste_since {
        let age = now.saturating_sub(start);
        if age >= RUN_TIME {
            escape.haste_since = None;
        } else if age % 10 == 0 {
            haste(sim, owner, age);
        }
    }
}

pub(super) fn ai_destination(
    sim: &StableSim<'_>,
    key: EntityKey,
    team: usize,
    at: Point,
    toward: Point,
    retreat: bool,
) -> Option<Point> {
    let now = sim.tick();
    let mut dir = direction(at, toward)?;
    {
        let guard = states();
        if let Some(escape) = guard
            .get(&key)
            .map(|s| &s.escape)
            .filter(|s| now < s.ready_at)
        {
            let hat = escape
                .hat
                .as_ref()
                .filter(|hat| hat.expires > now && hat.open_at.is_none())?;
            if !safe(sim, team, at, hat.at) || !retreat && hat.expires - now > 24 {
                return None;
            }
            // The host range-checks the recast input even though the effect
            // always returns to the actual hat.
            return Some(direction(at, hat.at).map_or(at, |dir| {
                shift(at, dir, distance(at, hat.at).min(BLINK - 500.))
            }));
        }
    }
    if !retreat && distance(at, toward) <= 62_000. {
        return None;
    }
    if retreat {
        dir = (-dir.0, -dir.1);
    }
    let to = destination(&granger::ground(sim), at, dir, BLINK)?;
    safe(sim, team, at, to).then_some(to)
}
