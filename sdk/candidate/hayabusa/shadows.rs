use super::*;

const COST: u8 = 25;
const DASH: f64 = 46_000.;
const DASH_TICKS: usize = 10;
const FLIGHT_TICKS: usize = 15;
const WINDOW: usize = 300;
const BASE_CD: usize = 960;
const SWAP_RANGE: f64 = 120_000.;
const SELECT_RANGE: f64 = 12_000.;
const SIDE: f64 = 42_000.;
const REACH: f64 = 58_000.;
const MIN_SPACING: f64 = 12_000.;

#[derive(Clone, Copy)]
struct Dash {
    origin: Point,
    dir: Point,
    length: f64,
    start: usize,
}

#[derive(Clone, Copy)]
struct Phantom {
    origin: Point,
    end: Point,
    drawn: Point,
    host: Option<usize>,
    starts: usize,
    lands: usize,
}

impl Phantom {
    fn ground(at: Point, now: usize) -> Self {
        Self {
            origin: at,
            end: at,
            drawn: at,
            host: None,
            starts: now,
            lands: now,
        }
    }

    fn at(self, sim: &StableSim<'_>, team: usize) -> Option<Point> {
        self.host.map_or(Some(self.drawn), |id| {
            enemy(sim.get_entity(id)?, team, false).map(|e| e.at)
        })
    }
}

#[derive(Default)]
pub(super) struct Field {
    pub(super) deadline: usize,
    expires: usize,
    started: usize,
    dash: Option<Dash>,
    phantoms: [Option<Phantom>; 4],
    request: Option<(usize, Point, usize)>,
    commit: Option<(usize, Point, usize)>,
    reconcile: Option<usize>,
    last_swap: Option<usize>,
}

fn approach(g: &Grid, from: Point, desired: Point) -> Option<Point> {
    let (nx, ny) = direction(desired, from).unwrap_or((1., 0.));
    [
        desired,
        along(desired, (nx, ny), 6_000.),
        along(desired, (-ny, nx), 6_000.),
        along(desired, (ny, -nx), 6_000.),
    ]
    .into_iter()
    .find(|&p| footing(g, p) && distance(from, p) <= SWAP_RANGE)
}

fn limited(g: &Grid, from: Point, dir: Point, reach: f64) -> Point {
    for step in 1..=(reach / 1_000.).ceil() as usize {
        let p = along(from, dir, (step as f64 * 1_000.).min(reach));
        if !footing(g, p) {
            return along(from, dir, ((step - 1) as f64 * 1_000.).min(reach));
        }
    }
    along(from, dir, reach)
}

fn phantom_landing(
    g: &Grid,
    at: Point,
    rear: Point,
    dir: Point,
    reach: f64,
    placed: &[Option<Phantom>; 4],
) -> Option<Point> {
    let desired = along(at, dir, reach);
    let side = (-dir.1, dir.0);
    let usable = |p: Point| {
        footing(g, p)
            && distance(at, p) >= MIN_SPACING
            && distance(rear, p) <= SWAP_RANGE - 9_000.
            && placed.iter().flatten().all(|other| distance(p, other.end) >= MIN_SPACING)
    };
    if usable(desired) {
        return Some(desired);
    }
    // A phantom travels straight to its resolved landing, even across solid cells.
    // Search bounded rings around the intended endpoint, preferring the far side.
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let along_side = |x: f64, y: f64| (dir.0 * x + side.0 * y, dir.1 * x + side.1 * y);
    let offsets = [
        dir, along_side(diagonal, diagonal), along_side(diagonal, -diagonal),
        side, (-side.0, -side.1), along_side(-diagonal, diagonal),
        along_side(-diagonal, -diagonal), (-dir.0, -dir.1),
    ];
    [4_000., 8_000., 12_000., 16_000.].into_iter()
        .flat_map(|radius| offsets.map(|offset| along(desired, offset, radius)))
        .find(|&p| usable(p))
}

fn crosses_wall(g: &Grid, from: Point, to: Point) -> bool {
    direction(from, to).is_some_and(|dir| distance(limited(g, from, dir, distance(from, to)), to) > 1.)
}

fn place(g: &Grid, dash: Dash, at: Point, now: usize) -> [Option<Phantom>; 4] {
    let side = (-dash.dir.1, dash.dir.0);
    let mut result = [
        footing(g, dash.origin).then(|| Phantom::ground(dash.origin, now)),
        None,
        None,
        None,
    ];
    for (i, dir, reach) in [
        (1, dash.dir, REACH),
        (2, side, SIDE),
        (3, (-side.0, -side.1), SIDE),
    ] {
        if let Some(end) = phantom_landing(g, at, dash.origin, dir, reach, &result) {
            result[i] = Some(Phantom {
                origin: at,
                end,
                drawn: at,
                host: None,
                starts: now,
                lands: now + FLIGHT_TICKS,
            });
        }
    }
    result
}

fn swap_position(
    sim: &StableSim<'_>,
    s: &State,
    i: usize,
    actor: Point,
    team: usize,
    grid: &Grid,
) -> Option<(Point, Point)> {
    let p = s.shadow.phantoms.get(i)?.as_ref()?;
    if sim.tick() < p.lands || sim.tick() >= s.shadow.expires {
        return None;
    }
    let at = p.at(sim, team)?;
    // The rear shadow is a fixed safe point. An attached shadow may need a
    // small adjustment to place Hayabusa beside its host.
    let dest = if p.host.is_some() {
        approach(grid, actor, at)?
    } else {
        (distance(actor, at) <= SWAP_RANGE && footing(grid, at)).then_some(at)?
    };
    Some((at, dest))
}

pub(super) fn cast(
    sim: &mut StableSim<'_>,
    owner: usize,
    s: &mut State,
    from: Point,
    team: usize,
    ad: usize,
    input: InputTargetV1,
) {
    let now = sim.tick();
    if now < s.shadow.deadline || s.shadow.dash.is_some() {
        let Some((slot, submitted, opened)) = s.shadow.commit.take() else {
            return;
        };
        s.shadow.reconcile = Some(now + 1);
        if now > opened + 18
            || now < s.swap_after
            || granger::blocked(sim, owner, true)
            || InputTargetKindV1::from_code(input.kind) != Some(InputTargetKindV1::Pos)
            || distance(submitted, destination(input)) > SELECT_RANGE
        {
            return;
        }
        let grid = granger::ground(sim);
        let Some((_, at)) = swap_position(sim, s, slot, from, team, &grid) else {
            return;
        };
        if !safe(sim, team, from, at) || !move_to(sim, owner, at) {
            return;
        }
        let Some(shadow) = s.shadow.phantoms[slot].take() else {
            return;
        };
        let before = cooldown(sim, owner, S1).map(|cd| cd.remaining);
        sim.entity_reduce_cooldown(owner, S1, 60);
        let after = cooldown(sim, owner, S1).map(|cd| cd.remaining);
        s.shadow.last_swap = Some(now);
        let after_r = s.swap_after > 0;
        if slot == 0 {
            s.swap_after = 0;
        }
        view(sim, owner, "swap", from);
        view(sim, owner, "swap", at);
        sun::animate(sim, owner, "shadow_arrival", 12);
        sound(sim, owner, 4382, "mlbb_gusion_sfx_s1_recast", at);
        if let Some(host) = shadow
            .host
            .and_then(|id| enemy(sim.get_entity(id)?, team, false))
        {
            strike(sim, owner, s, host, 40 + ad * 30 / 100, Hit::Skill);
        }
        trace(sim, owner, format_args!("s2_swap slot={slot} attached={:?} from={from:?} at={at:?} deadline={} s1={before:?}->{after:?} after_r={after_r} crosses_wall={}", shadow.host, s.shadow.deadline, *TRACE && crosses_wall(&grid, from, at)));
        return;
    }

    let Some(dir) = aim(sim, from, input) else {
        return;
    };
    let grid = granger::ground(sim);
    let reach = distance(from, limited(&grid, from, dir, DASH));
    if s.energy < COST || reach < 5_000. || granger::blocked(sim, owner, true) {
        trace(
            sim,
            owner,
            format_args!(
                "s2_rejected reach={reach:.0} energy={} cc={}",
                s.energy,
                granger::blocked(sim, owner, true)
            ),
        );
        return;
    }
    let cd = cooldown(sim, owner, S2)
        .map(|cd| {
            if cd.remaining == 0 {
                cd.cooltime
            } else {
                cd.remaining
            }
        })
        .filter(|cd| *cd > 0)
        .unwrap_or(BASE_CD);
    s.energy -= COST;
    s.swap_after = 0;
    s.shadow = Field {
        deadline: now + cd,
        expires: now + WINDOW,
        started: now,
        dash: Some(Dash {
            origin: from,
            dir,
            length: reach,
            start: now,
        }),
        ..Field::default()
    };
    sound(sim, owner, 4387, "mlbb_gusion_sfx_ult_recast", from);
    trace(
        sim,
        owner,
        format_args!(
            "s2_out from={from:?} dir={dir:?} deadline={} energy={}",
            s.shadow.deadline, s.energy
        ),
    );
}

fn advance_dash(
    sim: &mut StableSim<'_>,
    owner: usize,
    s: &mut State,
    at: Point,
    team: usize,
    now: usize,
) {
    let Some(dash) = s.shadow.dash else {
        return;
    };
    if granger::blocked(sim, owner, true) {
        s.shadow.dash = None;
        return;
    }
    let grid = granger::ground(sim);
    let t = now.saturating_sub(dash.start).min(DASH_TICKS);
    let wanted = along(
        dash.origin,
        dash.dir,
        dash.length * t as f64 / DASH_TICKS as f64,
    );
    let next = direction(at, wanted).map_or(at, |dir| {
        limited(&grid, at, dir, distance(at, wanted).min(9_000.))
    });
    let collision = first_champion(sim, team, at, next, 10_000.);
    let end = collision.map_or(next, |(t, _)| lerp(at, next, t));
    if !move_to(sim, owner, end) {
        s.shadow.dash = None;
        return;
    }
    if collision.is_some() || t >= DASH_TICKS || distance(next, wanted) > 3_000. {
        s.shadow.dash = None;
        s.shadow.phantoms = place(&grid, dash, end, now);
        if *TRACE {
            for (slot, phantom) in s.shadow.phantoms.iter().enumerate() {
                if let Some(p) = phantom {
                    trace(sim, owner, format_args!("s2_phantom slot={slot} from={:?} at={:?} lands={} crosses_wall={}", p.origin, p.end, p.lands, crosses_wall(&grid, p.origin, p.end)));
                }
            }
        }
        trace(
            sim,
            owner,
            format_args!(
                "s2_end at={end:?} contact={:?} shadows={}",
                collision.map(|(_, e)| e.id),
                s.shadow.phantoms.iter().flatten().count()
            ),
        );
    }
}

fn fly(sim: &mut StableSim<'_>, owner: usize, s: &mut State, team: usize, now: usize) {
    let Some(actor) = sim.get_entity(owner) else {
        return;
    };
    let ad = actor.stat().attack;
    for i in 1..4 {
        let Some(mut p) = s.shadow.phantoms[i] else {
            continue;
        };
        if p.host.is_some() {
            if p.at(sim, team).is_none() {
                s.shadow.phantoms[i] = None;
            }
            continue;
        }
        if now > p.lands {
            continue;
        }
        let t = (now.saturating_sub(p.starts) as f64 / FLIGHT_TICKS as f64).clamp(0., 1.);
        let next = lerp(p.origin, p.end, t);
        if let Some((_, enemy)) = first_champion(sim, team, p.drawn, next, 10_000.) {
            if s.shadow
                .phantoms
                .iter()
                .flatten()
                .all(|o| o.host != Some(enemy.id))
            {
                p.host = Some(enemy.id);
                p.lands = now;
                p.drawn = enemy.at;
                strike(sim, owner, s, enemy, 40 + ad * 30 / 100, Hit::Skill);
                if sim.get_entity(enemy.id).is_some_and(|e| e.is_alive()) {
                    slow(sim, enemy.id, "mlbb_hayabusa_shadow_slow", 35, 90);
                }
                trace(
                    sim,
                    owner,
                    format_args!("s2_attach slot={i} target={} at={:?}", enemy.id, enemy.at),
                );
            }
        }
        if p.host.is_none() {
            p.drawn = next;
        }
        s.shadow.phantoms[i] = Some(p);
    }
}

pub(super) fn step(sim: &mut StableSim<'_>, owner: usize, s: &mut State, at: Point, team: usize) {
    let now = sim.tick();
    if s.shadow.reconcile.is_some_and(|tick| now >= tick) {
        if let Some(cd) = cooldown(sim, owner, S2) {
            let remain = s.shadow.deadline.saturating_sub(now);
            if cd.remaining > remain {
                sim.entity_reduce_cooldown(owner, S2, cd.remaining - remain);
            }
        }
        s.shadow.reconcile = None;
    }
    if s.shadow.expires == 0 {
        return;
    }
    if now >= s.shadow.expires {
        s.shadow.phantoms = [None; 4];
        s.shadow.request = None;
        s.shadow.commit = None;
        s.shadow.expires = 0;
        s.swap_after = 0;
        trace(
            sim,
            owner,
            format_args!("s2_expire deadline={}", s.shadow.deadline),
        );
        return;
    }
    advance_dash(sim, owner, s, at, team, now);
    fly(sim, owner, s, team, now);

    if let Some((i, _, requested)) = s.shadow.request.take() {
        if now <= requested + 8
            && now >= s.swap_after
            && s.ult.is_none()
            && !granger::blocked(sim, owner, true)
            && !s.shadow.last_swap.is_some_and(|last| now < last + 13)
        {
            let grid = granger::ground(sim);
            if let Some((shown, to)) = swap_position(sim, s, i, at, team, &grid) {
                if safe(sim, team, at, to) && sim.entity_reduce_cooldown(owner, S2, usize::MAX) {
                    s.shadow.commit = Some((i, shown, now));
                }
            }
        }
    }
    if s.shadow.commit.is_some_and(|(_, _, open)| now > open + 18) {
        s.shadow.commit = None;
    }
    if pure_art(sim) && now % 4 == 0 {
        for (slot, p) in s.shadow.phantoms.iter().enumerate() {
            if let Some(p) = p {
                if let Some(at) = p.at(sim, team) {
                    let fx = if slot == 0 {
                        "rear"
                    } else if p.host.is_some() {
                        "attached"
                    } else if p.end.0 < p.origin.0 {
                        "phantom_left"
                    } else {
                        "phantom_right"
                    };
                    view(sim, owner, fx, at);
                }
            }
        }
    }
}

fn choose_swap(
    sim: &StableSim<'_>,
    owner: usize,
    team: usize,
    from: Point,
    foe: Option<Enemy>,
    s: &State,
    low: bool,
) -> Option<(usize, Point)> {
    let now = sim.tick();
    if s.shadow.expires <= now
        || s.shadow.dash.is_some()
        || granger::blocked(sim, owner, true)
        || s.shadow.last_swap.is_some_and(|last| now < last + 13)
    {
        return None;
    }
    let grid = granger::ground(sim);
    let exit = s.swap_after > 0 || low && foe.is_some_and(|e| distance(from, e.at) < 56_000.);
    if exit {
        if let Some((shown, to)) = swap_position(sim, s, 0, from, team, &grid) {
            if distance(from, to) >= 8_000. && safe(sim, team, from, to) {
                return Some((0, shown));
            }
        }
        return None;
    }

    let foe = foe?;
    let rear = swap_position(sim, s, 0, from, team, &grid)?.1;
    let gap = distance(from, foe.at);
    let s1 = cooldown(sim, owner, S1).map_or(0, |cd| cd.remaining);
    (1..4)
        .filter_map(|i| {
            let p = s.shadow.phantoms[i]?;
            let (shown, to) = swap_position(sim, s, i, from, team, &grid)?;
            let land_gap = distance(to, foe.at);
            let attack = p.host == Some(foe.id) && (gap > 15_000. || s1 > 25);
            let flank = gap > 28_000. && land_gap + 16_000. < gap && land_gap < 29_000.;
            if (!attack && !flank) || distance(from, to) < 6_000. || !safe(sim, team, from, to)
                || distance(to, rear) > SWAP_RANGE - 9_000. || !safe(sim, team, to, rear)
            {
                return None;
            }
            Some((i, shown, land_gap, attack))
        })
        .min_by(|a, b| b.3.cmp(&a.3).then(a.2.total_cmp(&b.2)))
        .map(|(i, p, _, _)| (i, p))
}

pub(super) struct HayabusaAi;
impl StablePlayerAi for HayabusaAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "mlbb_hayabusa_shadow_ai".to_owned()
    }
    fn priority(&self) -> i32 {
        100
    }
    fn matches(&self, init: &StableAiInit) -> bool {
        matches!(
            init.champion_name.to_ascii_lowercase().as_str(),
            "hayabusa" | ID
        )
    }

    fn think(&mut self, ctx: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let fallback = base.filter(|a| {
            !matches!(
                InputKindV1::from_code(a.kind),
                Some(InputKindV1::Skill | InputKindV1::Skill2 | InputKindV1::Ult)
            )
        });
        let player = ctx.player_id();
        let sim = ctx.sim()?;
        let actor = sim.get_player(player)?.champion()?;
        let (owner, from, team) = (actor.id(), point(&actor), actor.team());
        if !actor.is_alive() || granger::blocked(&sim, owner, false) {
            return fallback;
        }
        let now = sim.tick();
        let key = entity_key_ro(&sim, owner);
        let foe = champions(&sim, team)
            .filter(|e| distance(from, e.at) <= 96_000. && scorable(&sim, team, *e))
            .min_by(|a, b| {
                distance(from, a.at)
                    .total_cmp(&distance(from, b.at))
                    .then(a.id.cmp(&b.id))
            });
        let low = actor.hp().0.saturating_mul(100) < actor.hp().1.saturating_mul(35);
        let proposal = {
            let mut all = states();
            let Some(s) = all.get_mut(&key) else {
                return fallback;
            };
            if s.ult.is_some() || s.shadow.dash.is_some() {
                return Some(InputV1::move_to(world_u64(from.0), world_u64(from.1)));
            }
            if let Some((_, at, _)) = s.shadow.commit {
                if ready(&sim, owner, S2) {
                    Some(InputV1::action(InputKindV1::Skill2, pos(at)))
                } else {
                    fallback
                }
            } else {
                let have_exit = s.shadow.expires > now + R_EXIT_BUDGET
                    && s.shadow.phantoms[0].is_some_and(|rear| {
                        distance(from, rear.end) <= SWAP_RANGE - 9_000. && safe(&sim, team, from, rear.end)
                    });
                if s.swap_after > 0 && now < s.swap_after {
                    return Some(InputV1::move_to(world_u64(from.0), world_u64(from.1)));
                }
                if s.shadow.request.is_none() {
                    if let Some((i, p)) = choose_swap(&sim, owner, team, from, foe, s, low) {
                        s.shadow.request = Some((i, p, now));
                        trace(
                            &sim,
                            owner,
                            format_args!("ai_swap slot={i} after_r={}", s.swap_after > 0),
                        );
                        return Some(InputV1::move_to(world_u64(from.0), world_u64(from.1)));
                    }
                }
                let r_target = foe.filter(|e| {
                    distance(from, e.at) <= RADIUS - 3_000.
                        && have_exit
                        && !low
                        && (s.casts[Cast::Shuriken as usize]
                            .is_some_and(|tick| tick >= s.shadow.started)
                            || !ready(&sim, owner, S1)
                            || s.energy < shuriken::COST)
                        && !granger::blocked(&sim, owner, true)
                        && s.marks.get(&e.id).is_some_and(|m| {
                            let marks = m.count(now);
                            marks >= 2
                                && (marks >= 3
                                    || e.hp <= 155
                                    || targets(&sim, team)
                                        .filter(|near| distance(from, near.at) < RADIUS)
                                        .count()
                                        <= 3)
                        })
                });
                let farm = fallback.and_then(|a| {
                    if a.target.kind != InputTargetKindV1::Target.code() {
                        return None;
                    }
                    enemy(sim.get_entity(a.target.target_id)?, team, false)
                });
                let poke = foe.or(farm).filter(|e| distance(from, e.at) <= 61_000.);
                if let Some(e) = r_target.filter(|_| ready(&sim, owner, SkillSlotV1::Ult)) {
                    Some(InputV1::action(InputKindV1::Ult, pos(e.at)))
                } else if let Some(e) = foe.filter(|e| {
                    let gap = distance(from, e.at);
                    !low && s.energy >= COST + shuriken::COST
                        && now >= s.shadow.deadline
                        && s.shadow.expires == 0
                        && ready(&sim, owner, S2)
                        && !granger::blocked(&sim, owner, true)
                        && (28_000. ..=78_000.).contains(&gap)
                        && safe(&sim, team, from, e.at)
                        && direction(from, e.at).is_some_and(|dir| {
                            let grid = granger::ground(&sim);
                            let end = limited(&grid, from, dir, DASH);
                            distance(from, end) >= 15_000. && distance(end, e.at) < 53_000.
                        })
                }) {
                    let action = InputV1::action(InputKindV1::Skill2, pos(e.at));
                    trace(
                        &sim,
                        owner,
                        format_args!("ai_s2 target={} at={:?}", e.id, e.at),
                    );
                    Some(action)
                } else if let Some(e) =
                    poke.filter(|_| ready(&sim, owner, S1) && s.energy >= shuriken::COST)
                {
                    Some(InputV1::action(InputKindV1::Skill, pos(e.at)))
                } else {
                    fallback
                }
            }
        };
        proposal.filter(|a| ctx.is_valid_input(a)).or(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_nodes_keep_exact_departure_and_unique_sides() {
        let g = Grid::from_rows(&["..............."; 15]);
        let from = (176_000., 176_000.);
        let to = (216_000., 176_000.);
        let dash = Dash {
            origin: from,
            dir: (1., 0.),
            length: 40_000.,
            start: 1,
        };
        let nodes = place(&g, dash, to, 11).map(Option::unwrap);
        assert_eq!(nodes[0].end, from);
        assert_eq!(nodes[1].end, (274_000., 176_000.));
        assert_eq!(nodes[2].end, (216_000., 218_000.));
        assert_eq!(nodes[3].end, (216_000., 134_000.));
        assert!(nodes.iter().all(|p| footing(&g, p.end)));
        let reverse = Dash { origin: (to.0 + 40_000., to.1), dir: (-1., 0.), ..dash };
        let mirrored = place(&g, reverse, to, 11).map(Option::unwrap);
        for (right, left) in nodes.iter().zip(mirrored.iter()) {
            assert_eq!(left.end, (2. * to.0 - right.end.0, 2. * to.1 - right.end.1));
        }
    }

    #[test]
    fn selected_swap_preserves_the_other_nodes_and_native_clocks() {
        let mut host = crate::hanzo::tests::Host::new();
        let from = (400_000., 500_000.);
        host.set_unit_position(1, (400_000, 500_000));
        let anchor = host.sim(|sim| {
            let grid = granger::ground(sim);
            [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)]
                .into_iter()
                .map(|dir| along(from, dir, 26_000.))
                .find(|&p| footing(&grid, p))
                .expect("legal test shadow")
        });
        let mut s = State::default();
        host.now = 100;
        host.set_test_skill2_clock(960, 960);
        host.set_test_skill1_remaining(174);
        s.shadow.deadline = 900;
        s.shadow.expires = 300;
        s.shadow.phantoms[0] = Some(Phantom::ground(anchor, 25));
        s.shadow.phantoms[2] = Some(Phantom::ground((176_000., 228_000.), 40));
        s.shadow.commit = Some((0, anchor, 99));
        s.swap_after = 98;
        host.sim(|sim| {
            cast(sim, 1, &mut s, from, 0, 90, pos(anchor));
            assert_eq!(point(&sim.get_entity(1).unwrap()), anchor);
            assert_eq!(cooldown(sim, 1, S1).unwrap().remaining, 114);
        });
        assert!(s.shadow.phantoms[0].is_none());
        assert!(s.shadow.phantoms[2].is_some());
        assert_eq!(s.shadow.deadline, 900);
        assert_eq!(s.swap_after, 0);
        host.now = 101;
        host.sim(|sim| {
            step(sim, 1, &mut s, anchor, 0);
            assert_eq!(cooldown(sim, 1, S2).unwrap().remaining, 799);
        });
    }

    #[test]
    fn blocked_dash_stops_but_forward_phantom_crosses_the_wall() {
        let g = Grid::from_rows(&[".......#......."; 15]);
        let origin = (207_000., 176_000.);
        let end = limited(&g, origin, (1., 0.), DASH);
        assert!(footing(&g, end));
        assert!(end.0 < 224_000.);
        let dash = Dash {
            origin,
            dir: (1., 0.),
            length: distance(origin, end),
            start: 1,
        };
        let nodes = place(&g, dash, end, 11);
        assert_eq!(nodes[0].unwrap().end, origin);
        let forward = nodes[1].unwrap();
        assert!(forward.end.0 > 256_000.);
        assert!(crosses_wall(&g, forward.origin, forward.end));
        assert!(nodes.into_iter().flatten().all(|p| footing(&g, p.end)));
    }

    #[test]
    fn landing_moves_to_nearby_floor_or_omits_node_in_thick_wall() {
        let at = (186_000., 176_000.);
        let open_after_wall = Grid::from_rows(&[".......#......."; 15]);
        let wall = Grid::from_rows(&["......####....."; 15]);
        let landing = phantom_landing(&open_after_wall, at, at, (1., 0.), REACH, &[None; 4]).unwrap();
        assert!(footing(&open_after_wall, landing));
        assert!(distance(landing, (244_000., 176_000.)) <= 16_000.);
        assert!(phantom_landing(&wall, at, at, (1., 0.), REACH, &[None; 4]).is_none());
    }
}
