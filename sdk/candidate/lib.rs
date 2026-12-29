//! Stable-ABI native gameplay for the multi-hero MLBB Heroes pack.
//!
//! Lancelot is registered in `lancelot.rs`; his visual timelines and skill geometry remain data-driven.

mod yin;
mod duel_contacts;
mod domain;
mod domain_data;
mod alpha;
mod angela;
mod benedetta;
mod fredrinn;
mod clint;
mod faramis;
mod eudora;
mod fanny_flight;
mod fanny_camp;
mod fanny_walk;
mod fanny_map;
mod julian;
mod popol_probe;
mod popol_menu;
mod granger;
mod lesley;
mod layla;
mod moskov;
mod harley;
mod hayabusa;
mod paquito;
mod barats;
mod hylos;
mod helcurt;
mod novaria;
mod alice;
mod thamuz;
mod nolan;
mod roger;
mod minotaur;
mod saber;
mod miya;
mod nana;
mod valir;
mod hanzo;
mod atlas;
mod yu_zhong;
mod argus;
mod arlott;
mod audio;
mod balmond;
mod belerick;
mod cecilion;
mod draft_preview;
mod johnson;
mod chou;
#[cfg(all(target_os = "windows", target_env = "msvc"))]
mod crt_shim;
mod estes;
mod franco;
mod gord;
mod gusion;
mod hanabi;
mod karrie;
mod lancelot;
mod obsidia;
mod sun;
mod uranus;
mod xborg;
mod vexana;
mod zhask;

pub mod maps;

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use mod_api_stable::*;

const MOD_ID: &str = "mlbb_heroes";

// All distances are TFM2 world units. 60 ticks = one simulation second.
const CELL: f64 = 32_000.0;
const CABLE_RANGE: f64 = 165_000.0; // Reaches across MOBA wall clusters (median gap 91k, max 145k) and lane outer walls.
const CABLE_SPEED: f64 = 5_200.0; // Fast pro-Fanny cable flight speed.
const TARGET_PASS_BUFFER: f64 = FLIGHT_TORNADO_RADIUS;
const TARGET_PASS_BONUS: f64 = 65_000.0;
const WALL_GAP: f64 = 1_000.0;
const WALL_STANDOFF: f64 = 14_000.0;
const WALL_SWING_PAST: f64 = 28_000.0;
const WALL_STEP: f64 = 1_000.0;
const WALL_MIN: f64 = 8_000.0;
const RAY_DIRS: usize = 72;

const CABLE_CHAIN: &str = "mlbb_fanny_cable_chain";
const CABLE_IMPACT_EFFECT: &str = "mlbb_heroes:cable_impact";
const CABLE_DRAW_EFFECT: &str = "mlbb_heroes:cable_draw";
const FLYING: &str = "mlbb_fanny_flying";

// Stock target acquisition may look farther than a single physical hook can travel.
const SKILL2_RANGE: f64 = 1_350_000.0;
const TOWER_DANGER_RADIUS: f64 = 52_000.0;
const ESCAPE_ROUTE_RADIUS: f64 = 180_000.0;
const PREY_1: &str = "mlbb_fanny_prey_1";
const PREY_2: &str = "mlbb_fanny_prey_2";
const HEAL_COOLDOWN_BUFF: &str = "mlbb_fanny_heal_cd";
const HEAL_COOLDOWN_TICKS: usize = 45; // 0.75s ICD on 4.5%..6.5% Max HP heal
const MAX_CABLE_CHARGES: usize = 10;
const CABLE_REGEN_TICKS: usize = 95; // +1 cable charge every ~1.58s when not flying.
const CHAIN_WINDOW: usize = 150; // 2.5 seconds recast chain window.
const MARK_DURATION: usize = 300; // 5 seconds.
const FLIGHT_TORNADO_RADIUS: f64 = 34_000.0;
const FLIGHT_TORNADO_FLAT: usize = 48;
const FLIGHT_TORNADO_AD: usize = 85;
const FLIGHT_TORNADO_COOLDOWN: usize = 8;
const SPIN_DECAY_WINDOW_TICKS: usize = 180; // 3.0s window for consecutive spin decay
const ULT_RANGE: f64 = 65_000.0;
const ULT_CONTACT: f64 = 10_000.0;
const ULT_SPEED: f64 = 8_500.0;
const ULT_FLAT_DAMAGE: usize = 105;
const ULT_BASE_AD_RATIO: usize = 120;
const ULT_MARK_AD_RATIO: usize = 25;

// 5v5 map outer lane boundaries act as solid outer walls so Fanny can cable along
// Top and Bottom lanes just like in MLBB.
const MOBA_BOUNDS: (f64, f64, f64, f64) = (56_000.0, 56_000.0, 904_000.0, 904_000.0);
const MODES: [GameModeKindV1; 3] = [
    GameModeKindV1::Moba,
    GameModeKindV1::SingleLane,
    GameModeKindV1::DeathMatch,
];

static LOG_LOCK: Mutex<()> = Mutex::new(());

fn log_path() -> PathBuf {
    if let Some(path) = std::env::var_os("MLBB_FANNY_WALL_LOG") {
        return PathBuf::from(path);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let dir = PathBuf::from(appdata)
            .join("TeamSamoyed")
            .join("TeamfightManager2")
            .join("data");
        let _ = std::fs::create_dir_all(&dir);
        if dir.is_dir() {
            return dir.join("mlbb_heroes.log");
        }
    }
    PathBuf::from("mlbb_heroes.log")
}

static LOG_PATH: LazyLock<PathBuf> = LazyLock::new(log_path);

fn wlog(message: impl AsRef<str>) {
    let _guard = LOG_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&*LOG_PATH)
    {
        let _ = writeln!(file, "{}", message.as_ref());
        let _ = file.flush();
    }
}

fn sim_head(sim: &StableSim<'_>, caster_id: usize) -> String {
    let origin = sim.sim_origin().unwrap_or_default();
    let kind = match SimOriginKindV1::from_code(origin.kind) {
        Some(SimOriginKindV1::ServerPresim) => "presim",
        Some(SimOriginKindV1::ClientMatchView) => "view",
        Some(SimOriginKindV1::ClientSpectate) => "spectate",
        Some(SimOriginKindV1::ClientReplay) => "replay",
        Some(SimOriginKindV1::Tool) => "tool",
        _ => "unknown",
    };
    let match_id = if origin.match_id == SimOriginV1::NONE {
        "-".to_string()
    } else {
        origin.match_id.to_string()
    };
    let set_index = if origin.set_index == SimOriginV1::NONE {
        "-".to_string()
    } else {
        origin.set_index.to_string()
    };
    format!(
        "[{kind} m={match_id} s={set_index}] t={} fanny#{caster_id}",
        sim.tick()
    )
}

/// `cells[y][x]`, with nonzero values marking collision walls.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub cells: Vec<Vec<i64>>,
    pub bounds: Option<(f64, f64, f64, f64)>,
}

impl Grid {
    pub fn from_rows(rows: &[&str]) -> Self {
        Self {
            cells: rows
                .iter()
                .map(|row| row.chars().map(|ch| i64::from(ch == '#')).collect())
                .collect(),
            bounds: None,
        }
    }

    pub fn builtin(mode: GameModeKindV1) -> Self {
        let rows = match mode {
            GameModeKindV1::Moba => &maps::MOBA,
            GameModeKindV1::SingleLane => &maps::SINGLE_LANE,
            GameModeKindV1::DeathMatch => &maps::DEATH_MATCH,
        };
        let mut grid = Self::from_rows(rows);
        if mode == GameModeKindV1::Moba {
            grid.bounds = Some(MOBA_BOUNDS);
        }
        grid
    }

    pub fn is_wall(&self, x: f64, y: f64) -> bool {
        if x < 0.0 || y < 0.0 {
            return true;
        }
        let (cx, cy) = ((x / CELL) as usize, (y / CELL) as usize);
        self.cells
            .get(cy)
            .and_then(|row| row.get(cx))
            .is_none_or(|value| *value != 0)
    }

    pub fn beyond_edge(&self, x: f64, y: f64) -> bool {
        self.bounds
            .is_some_and(|(x0, y0, x1, y1)| x < x0 || y < y0 || x > x1 || y > y1)
    }

    pub fn solid(&self, x: f64, y: f64) -> bool {
        self.is_wall(x, y) || self.beyond_edge(x, y)
    }

    pub fn on_map(&self, x: f64, y: f64) -> bool {
        let width = self.cells.iter().map(Vec::len).max().unwrap_or(0) as f64;
        x >= 0.0 && y >= 0.0 && x < width * CELL && y < self.cells.len() as f64 * CELL
    }

    pub fn wall_count(&self) -> usize {
        self.cells
            .iter()
            .flatten()
            .filter(|cell| **cell != 0)
            .count()
    }
}

/// Parse the game's `walls` JSON field (an integer 2-D array) without bringing
/// a JSON dependency across the native ABI boundary.
pub fn parse_int_grid(json: &str) -> Option<Grid> {
    let mut parser = GridParser {
        bytes: json.as_bytes(),
        index: 0,
    };
    parser.whitespace();
    parser.eat(b'[')?;
    let mut rows = Vec::new();
    loop {
        parser.whitespace();
        if parser.peek()? == b']' {
            break;
        }
        parser.eat(b'[')?;
        let mut row = Vec::new();
        loop {
            parser.whitespace();
            if parser.peek()? == b']' {
                parser.index += 1;
                break;
            }
            row.push(parser.number()?);
            parser.whitespace();
            if parser.peek() == Some(b',') {
                parser.index += 1;
            } else if parser.peek() != Some(b']') {
                return None;
            }
        }
        rows.push(row);
        parser.whitespace();
        if parser.peek() == Some(b',') {
            parser.index += 1;
        } else if parser.peek() != Some(b']') {
            return None;
        }
    }
    (!rows.is_empty()).then_some(Grid {
        cells: rows,
        bounds: None,
    })
}

struct GridParser<'a> {
    bytes: &'a [u8],
    index: usize,
}

impl GridParser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.index).copied()
    }

    fn whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.index += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> Option<()> {
        (self.peek()? == byte).then(|| self.index += 1)
    }

    fn number(&mut self) -> Option<i64> {
        let start = self.index;
        while matches!(
            self.peek(),
            Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        ) {
            self.index += 1;
        }
        if start == self.index {
            return None;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.index]).ok()?;
        text.parse::<i64>()
            .ok()
            .or_else(|| text.parse::<f64>().ok().map(|value| value as i64))
    }
}

static MAP_GRIDS: LazyLock<Mutex<HashMap<u32, Grid>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct FannyMapReader;

impl StableMapCustomizer for FannyMapReader {
    fn customize(&self, mode: Option<GameModeKindV1>, doc: &mut StableJsonDoc<'_>) {
        if let Some(mode) = mode {
            if mode == GameModeKindV1::Moba { yin::read_sites(doc); }
            fanny_map::capture(mode, doc.get_json("towers").as_deref().unwrap_or_default());
            if let Some(mut grid) = doc.get_json("walls").as_deref().and_then(parse_int_grid) {
                if mode == GameModeKindV1::Moba {
                    grid.bounds = Some(MOBA_BOUNDS);
                }
                MAP_GRIDS
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .insert(mode.code(), grid);
            }
        }
    }
}

#[derive(Clone, Debug)]
struct UnitSnap {
    id: usize,
    pos: (f64, f64),
    team: usize,
    alive: bool,
    targetable: bool,
    champion: bool,
    tower: bool,
    monster: bool,
    radius: f64,
    hp: usize,
    max_hp: usize,
    stack: usize,
}

// ===========================================================================
// Sim-scoped state keys
//
// The game can run TWO SIMULATIONS OF ONE MATCH AT ONCE, with identical entity
// ids. Any state we keep in a global map keyed by bare entity id is therefore
// shared between them: the two sims corrupt each other and what gets rendered
// stops being the match that was computed. (Confirmed second-hand, 2026-11-03,
// from BoDUD/TFM2-League-Heroes `docs/tech-notes.md`, game 0.6.4 section.)
//
// Two sims of one match are identical in every field we can *derive* — same
// origin kind, match id, replay id, set index and seed. So the discriminator
// cannot be derived; it has to be ASSIGNED and stored in the engine, which is
// what keeps the two copies apart. Each entity is tagged at spawn with a
// valueless permanent buff `mlbb_sim_copy:<n>`; state is keyed by
// (scope, entity_id, n).
//
// `SimOriginKindV1` is still worth carrying: it separates a server pre-sim
// from the match the player is watching, which is a real hazard of its own.
// ===========================================================================

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
struct SimScope {
    kind: u32,
    match_id: u64,
    replay_id: u64,
    set_index: u64,
    seed: u64,
}

impl SimScope {
    fn of(sim: &StableSim<'_>) -> Self {
        let o = sim.sim_origin().unwrap_or_default();
        Self {
            kind: o.kind,
            match_id: o.match_id,
            replay_id: o.replay_id,
            set_index: o.set_index,
            seed: sim.seed(),
        }
    }
}

/// Identifies one entity inside one particular run of one particular match.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct EntityKey {
    scope: SimScope,
    entity_id: usize,
    /// Assigned per simulation copy; see the note above.
    copy: u64,
}

const SIM_COPY_PREFIX: &str = "mlbb_sim_copy:";
static NEXT_SIM_COPY: AtomicU64 = AtomicU64::new(1);

/// Reads the copy serial an entity already carries, if it has one.
/// The discriminator for two pre-sims of one match. It must be *assigned*, not
/// derived: two pre-sims are identical in every field we can read (see
/// `SimScope`), so only a fresh serial tells them apart. Kept as a named
/// function so the uniqueness invariant is unit-testable — a test that pokes
/// `NEXT_SIM_COPY` directly would keep passing even if `entity_key` stopped
/// using it.
fn assign_sim_copy() -> u64 {
    NEXT_SIM_COPY.fetch_add(1, Ordering::Relaxed)
}

fn sim_copy_of(sim: &StableSim<'_>, entity_id: usize) -> Option<u64> {
    let entity = sim.get_entity(entity_id)?;
    (0..entity.buff_count())
        .filter_map(|index| entity.buff_at(index))
        .find_map(|buff| {
            buff.name()
                .strip_prefix(SIM_COPY_PREFIX)
                .and_then(|rest| rest.parse::<u64>().ok())
        })
}

/// Key for a mutable context: reads the tag, assigning one if it is missing.
fn entity_key(sim: &mut StableSim<'_>, entity_id: usize) -> EntityKey {
    let scope = SimScope::of(sim);
    let copy = match sim_copy_of(sim, entity_id) {
        Some(existing) => existing,
        None => {
            let fresh = assign_sim_copy();
            sim.add_buff(entity_id, &BuffV1::named(&format!("{SIM_COPY_PREFIX}{fresh}")));
            fresh
        }
    };
    EntityKey { scope, entity_id, copy }
}

/// Key for a read-only context (`think`, where mutations are inert and we
/// cannot tag). Falls back to copy 0 when the entity has not been tagged yet —
/// callers must treat a missing entry as the default, never as an error.
fn entity_key_ro(sim: &StableSim<'_>, entity_id: usize) -> EntityKey {
    EntityKey {
        scope: SimScope::of(sim),
        entity_id,
        copy: sim_copy_of(sim, entity_id).unwrap_or(0),
    }
}

// Tracks (last_hit_tick, consecutive_hits_in_window) per target entity ID
static SPIN_HISTORY: LazyLock<Mutex<HashMap<EntityKey, (usize, usize)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn record_spin_hit_and_get_count(key: EntityKey, now_tick: usize) -> usize {
    let mut map = SPIN_HISTORY.lock().unwrap_or_else(|p| p.into_inner());
    let entry = map.entry(key).or_insert((0, 0));
    if now_tick < entry.0 || now_tick.saturating_sub(entry.0) > SPIN_DECAY_WINDOW_TICKS {
        *entry = (now_tick, 1);
    } else {
        entry.0 = now_tick;
        entry.1 = entry.1.saturating_add(1);
    }
    entry.1
}

fn fanny_base_stat(level: usize, stack: usize) -> StatV1 {
    let lvl_growth = level.saturating_sub(1);
    StatV1 {
        attack: 62 + 5 * lvl_growth,
        magic_power: 0,
        hp: 750 + 98 * lvl_growth,
        defence: 28 + 5 * lvl_growth,
        magic_resistance: 26 + 3 * lvl_growth,
        move_speed: 1100 + 5 * lvl_growth,
        hp_regen: 6,
        stack,
        crit_chance: 0,
    }
}

fn get_cable_charges(sim: &StableSim<'_>, entity_id: usize) -> usize {
    sim.get_entity(entity_id)
        .map_or(0, |entity| entity.stat().stack)
}

fn set_cable_charges(sim: &mut StableSim<'_>, entity_id: usize, charges: usize) {
    let clamped = charges.min(MAX_CABLE_CHARGES);
    let level = sim
        .get_entity(entity_id)
        .map_or(1, |entity| entity.level().max(1));
    let base_stat = fanny_base_stat(level, clamped);
    sim.entity_set_base_stat(entity_id, &base_stat);
}

fn refund_cable_charge_and_heal_with_marks(
    sim: &mut StableSim<'_>,
    caster_id: usize,
    bonus_charges: usize,
    marks: usize,
) {
    let current = get_cable_charges(sim, caster_id);
    set_cable_charges(sim, caster_id, current.saturating_add(bonus_charges));
    if !has_named_buff(sim, caster_id, HEAL_COOLDOWN_BUFF) {
        sim.add_buff(
            caster_id,
            &BuffV1::timed(HEAL_COOLDOWN_BUFF, HEAL_COOLDOWN_TICKS),
        );
        if let Some((_hp, max_hp)) = sim.get_entity(caster_id).map(|e| e.hp()) {
            // 4.5% Max HP base + 1.0% Max HP per Prey Mark (up to 6.5% Max HP on 2 marks), min 28 HP
            let pct_tenths = 45 + marks.min(2) * 10;
            let heal_amt = (max_hp * pct_tenths / 1000).max(28);
            sim.checked_heal(caster_id, caster_id, heal_amt);
        }
    }
}

fn refund_cable_charge_and_heal(sim: &mut StableSim<'_>, caster_id: usize, bonus_charges: usize) {
    refund_cable_charge_and_heal_with_marks(sim, caster_id, bonus_charges, 1);
}

fn units(sim: &StableSim<'_>) -> Vec<UnitSnap> {
    (0..sim.entity_count())
        .filter_map(|index| sim.entity_at(index))
        .map(|entity| {
            let (x, y) = entity.pos();
            let (hp, max_hp) = entity.hp();
            let champion = entity.is_champion();
            let tower = entity.is_tower();
            let monster = !champion && !tower && !entity.is_minion();
            UnitSnap {
                id: entity.id(),
                pos: (x as f64, y as f64),
                team: entity.team(),
                alive: entity.is_alive(),
                targetable: entity.is_targetable(),
                champion,
                tower,
                monster,
                radius: entity.radius().max(8_000) as f64,
                hp,
                max_hp,
                stack: entity.stat().stack,
            }
        })
        .collect()
}

fn is_unit_visible(sim: &StableSim<'_>, viewer_team: usize, unit: &UnitSnap) -> bool {
    sim.is_visible(viewer_team, unit.id)
}

fn choose_current_grid(points: &[(f64, f64)]) -> Option<(GameModeKindV1, Grid)> {
    MODES
        .iter()
        .copied()
        .map(|mode| {
            let cached = MAP_GRIDS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&mode.code())
                .cloned();
            let grid = cached.unwrap_or_else(|| Grid::builtin(mode));
            let wall_occupancy = points
                .iter()
                .filter(|point| grid.is_wall(point.0, point.1))
                .count();
            (wall_occupancy, grid.wall_count(), mode, grid)
        })
        .min_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, _, mode, grid)| (mode, grid))
}

fn current_grid(all: &[UnitSnap]) -> Grid {
    let points: Vec<(f64, f64)> = all
        .iter()
        .filter(|unit| unit.alive && unit.champion)
        .map(|unit| unit.pos)
        .collect();
    choose_current_grid(&points)
        .map(|(_, grid)| grid)
        .unwrap_or_else(|| Grid::builtin(GameModeKindV1::Moba))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallHit {
    /// Swing landing coordinates (open space past the wall corner or stood off from wall face).
    pub x: f64,
    pub y: f64,
    /// Flight distance from origin to `(x, y)`.
    pub distance: f64,
    /// Exact wall hook contact coordinates for drawing the cable wire & hook icon.
    pub anchor_x: f64,
    pub anchor_y: f64,
}

impl WallHit {
    pub fn pos(self) -> (f64, f64) {
        (self.x, self.y)
    }

    pub fn anchor(self) -> (f64, f64) {
        (self.anchor_x, self.anchor_y)
    }
}

fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn point_on_ray(origin: (f64, f64), direction: (f64, f64), d: f64) -> (f64, f64) {
    (origin.0 + direction.0 * d, origin.1 + direction.1 * d)
}

/// Given a ray that hits a wall at `wall_dist`, compute where Fanny's body
/// swings/lands such that the entire straight-line flight path from `origin`
/// to `landing` is 100% clear of `#` wall cells (`path_is_clear(grid, origin, landing)`):
/// 1. Swing laterally past the wall corner into open space so she has 360°
///    open sightlines for her next cable without colliding with the wall during `ForceMove`.
/// 2. If hitting an outer map boundary (`beyond_edge`) or wide flat wall face,
///    glide along the open tangent and stand off `WALL_STANDOFF` (`14,000`)
///    units from the wall face so she is never pinned at `1,000` units.
fn compute_swing_landing(
    grid: &Grid,
    origin: (f64, f64),
    direction: (f64, f64),
    wall_dist: f64,
) -> (f64, f64) {
    let perp_a = (-direction.1, direction.0);
    let perp_b = (direction.1, -direction.0);
    let mut best_pt: Option<(f64, f64)> = None;
    let mut best_reach = -1.0_f64;

    for forward in [36_000.0, 24_000.0, 12_000.0, 0.0, -8_000.0, -16_000.0] {
        let base_d = (wall_dist + forward).max(WALL_MIN);
        let base = point_on_ray(origin, direction, base_d);
        for side in [14_000.0, 24_000.0, 34_000.0, 46_000.0] {
            for perp in [perp_a, perp_b] {
                let candidate = (base.0 + perp.0 * side, base.1 + perp.1 * side);
                let d = distance(origin, candidate);
                if (WALL_MIN..=CABLE_RANGE + WALL_SWING_PAST).contains(&d)
                    && grid.on_map(candidate.0, candidate.1)
                    && !grid.solid(candidate.0, candidate.1)
                    && path_is_clear(grid, origin, candidate)
                    && d > best_reach
                {
                    best_reach = d;
                    best_pt = Some(candidate);
                }
            }
        }
        if let Some(pt) = best_pt {
            if forward >= 12_000.0 {
                return pt;
            }
        }
    }

    if let Some(pt) = best_pt {
        return pt;
    }

    // Fallback: clean stand-off before the wall so subsequent rays are not blocked.
    let standoff = (wall_dist - WALL_STANDOFF).max(WALL_MIN);
    let fallback = point_on_ray(origin, direction, standoff);
    if grid.on_map(fallback.0, fallback.1)
        && !grid.solid(fallback.0, fallback.1)
        && path_is_clear(grid, origin, fallback)
    {
        return fallback;
    }
    point_on_ray(origin, direction, (wall_dist - WALL_GAP).max(0.0))
}

/// Return one candidate per direction, stopping before the first wall or 5v5
/// map edge. The hook `anchor` sits on the wall surface (`low - WALL_GAP`),
/// while `(x, y)` is Fanny's swing landing position.
pub fn wall_hits(grid: &Grid, origin: (f64, f64), range: f64) -> Vec<WallHit> {
    (0..RAY_DIRS).filter_map(|index| {
        let angle = index as f64 * std::f64::consts::TAU / RAY_DIRS as f64;
        wall_hit_on_ray(grid, origin, (angle.cos(), angle.sin()), range)
    }).collect()
}

fn wall_hit_on_ray(
    grid: &Grid, origin: (f64, f64), direction: (f64, f64), range: f64,
) -> Option<WallHit> {
    let mut sample_distance = WALL_STEP;
    if grid.solid(origin.0, origin.1) {
        while sample_distance <= range {
            let sample = point_on_ray(origin, direction, sample_distance);
            if !grid.solid(sample.0, sample.1) {
                break;
            }
            sample_distance += WALL_STEP;
        }
    }
    let mut free_distance = sample_distance;
    while sample_distance <= range + WALL_GAP {
        let sample = point_on_ray(origin, direction, sample_distance);
        if grid.bounds.is_none() && !grid.on_map(sample.0, sample.1) {
            return None;
        }
        if grid.solid(sample.0, sample.1) {
            let (mut low, mut high) = (free_distance, sample_distance);
            for _ in 0..14 {
                let middle = (low + high) / 2.0;
                let point = point_on_ray(origin, direction, middle);
                if grid.solid(point.0, point.1) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            let hook_distance = (low - WALL_GAP).max(0.0);
            let anchor = point_on_ray(origin, direction, hook_distance);
            if !(WALL_MIN..=range).contains(&hook_distance) || grid.solid(anchor.0, anchor.1) {
                return None;
            }
            let landing = if range >= 100_000.0 {
                compute_swing_landing(grid, origin, direction, low)
            } else {
                anchor
            };
            return (!grid.solid(landing.0, landing.1)).then(|| WallHit {
                x: landing.0,
                y: landing.1,
                distance: distance(origin, landing).max(hook_distance),
                anchor_x: anchor.0,
                anchor_y: anchor.1,
            });
        }
        free_distance = sample_distance;
        sample_distance += WALL_STEP;
    }
    None
}

fn segment_distance(point: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let delta = (b.0 - a.0, b.1 - a.1);
    let length_squared = delta.0 * delta.0 + delta.1 * delta.1;
    let t = if length_squared > 0.0 {
        (((point.0 - a.0) * delta.0 + (point.1 - a.1) * delta.1) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    distance(point, (a.0 + delta.0 * t, a.1 + delta.1 * t))
}

fn path_is_clear(grid: &Grid, from: (f64, f64), to: (f64, f64)) -> bool {
    let length = distance(from, to);
    let steps = (length / 2_000.0).ceil().max(1.0) as usize;
    (0..=steps).all(|index| {
        let ratio = index as f64 / steps as f64;
        let point = (
            from.0 + (to.0 - from.0) * ratio,
            from.1 + (to.1 - from.1) * ratio,
        );
        !grid.is_wall(point.0, point.1)
    })
}

fn named_buff_count(sim: &StableSim<'_>, entity_id: usize, name: &str) -> usize {
    let Some(entity) = sim.get_entity(entity_id) else {
        return 0;
    };
    (0..entity.buff_count())
        .filter_map(|index| entity.buff_at(index))
        .filter(|buff| buff.name() == name)
        .count()
}

fn has_named_buff(sim: &StableSim<'_>, entity_id: usize, name: &str) -> bool {
    named_buff_count(sim, entity_id, name) > 0
}

fn mark_level(sim: &StableSim<'_>, target_id: usize) -> usize {
    if has_named_buff(sim, target_id, PREY_2) {
        2
    } else if has_named_buff(sim, target_id, PREY_1) {
        1
    } else {
        0
    }
}

fn apply_or_upgrade_prey_mark(sim: &mut StableSim<'_>, target_id: usize) -> bool {
    match mark_level(sim, target_id) {
        0 => {
            sim.add_buff(target_id, &BuffV1::timed(PREY_1, MARK_DURATION));
            true
        }
        1 => {
            sim.entity_remove_buff(target_id, PREY_1);
            sim.add_buff(target_id, &BuffV1::timed(PREY_2, MARK_DURATION));
            true
        }
        _ => false,
    }
}

/// Smart target selection with Fog-of-War filtering and strict priority:
/// 1. Visible living enemy Champions (preferred input target first, then nearest).
/// 2. Visible living Jungle Monsters (`unit.monster`) ONLY when zero enemy
///    champions are visible on the map.
fn tower_has_allied_tankers(all: &[UnitSnap], caster: &UnitSnap, tower: &UnitSnap) -> bool {
    all.iter()
        .filter(|unit| {
            unit.alive
                && unit.champion
                && unit.team == caster.team
                && unit.id != caster.id
                && distance(unit.pos, tower.pos) <= TOWER_DANGER_RADIUS * 0.92
        })
        .count()
        >= 2
}

/// Returns true when a move route enters an unsupported enemy tower zone.
/// `margin` can reserve room for a champion's dash/landing beyond the endpoint.
fn is_unsafe_tower_route(
    all: &[UnitSnap],
    caster: &UnitSnap,
    destination: (f64, f64),
    margin: f64,
) -> bool {
    let danger_radius = TOWER_DANGER_RADIUS + margin.max(0.0);
    all.iter().any(|tower| {
        tower.tower
            && tower.alive
            && tower.team != caster.team
            && (distance(destination, tower.pos) <= danger_radius
                || segment_distance(tower.pos, caster.pos, destination) <= danger_radius)
            && !tower_has_allied_tankers(all, caster, tower)
    })
}

/// Returns true when diving the target under an enemy tower is unsafe.
/// A dive is allowed only with two allied champions tanking the tower, or an
/// execute-low target (<=30% HP) while the caster is healthy (>=65% HP).
fn is_unsafe_under_enemy_tower_with_margin(
    all: &[UnitSnap],
    caster: &UnitSnap,
    target: &UnitSnap,
    margin: f64,
) -> bool {
    for tower in all.iter().filter(|unit| {
        unit.tower
            && unit.alive
            && unit.team != caster.team
            && distance(target.pos, unit.pos) <= TOWER_DANGER_RADIUS + margin.max(0.0)
    }) {
        let target_execute_low =
            target.hp.saturating_mul(100) <= target.max_hp.max(1).saturating_mul(30);
        let caster_healthy =
            caster.hp.saturating_mul(100) >= caster.max_hp.max(1).saturating_mul(65);
        if tower_has_allied_tankers(all, caster, tower) || (target_execute_low && caster_healthy) {
            continue;
        }
        return true;
    }
    false
}

fn stock_target<'a>(
    sim: &StableSim<'_>,
    all: &'a [UnitSnap],
    caster: &UnitSnap,
    input: InputTargetV1,
) -> Option<&'a UnitSnap> {
    if input.kind != InputTargetKindV1::Target.code() {
        return None;
    }
    all.iter().find(|target| {
        target.id == input.target_id && target.alive && target.targetable
            && target.team != caster.team && !target.tower
            && is_unit_visible(sim, caster.team, target)
    })
}

fn cable_goal_target<'a>(
    all: &'a [UnitSnap],
    caster: &UnitSnap,
    goal: (f64, f64),
    prior: Option<usize>,
    visible: impl Fn(&UnitSnap) -> bool,
) -> Option<&'a UnitSnap> {
    // A native combat order can lead a moving unit by one cast-windup tick.
    // Match only the unit at the ordered point, never search around the caster.
    all.iter()
        .filter(|unit| {
            unit.alive
                && unit.targetable
                && unit.team != caster.team
                && !unit.tower
                && prior.is_none_or(|id| unit.id == id)
        })
        .map(|unit| (distance(unit.pos, goal), unit))
        .filter(|(gap, unit)| *gap <= 3_000.0 && visible(unit))
        .min_by(|(gap_a, a), (gap_b, b)| gap_a.total_cmp(gap_b).then(a.id.cmp(&b.id)))
        .map(|(_, unit)| unit)
}

fn force_move(
    sim: &mut StableSim<'_>,
    entity_id: usize,
    from: (f64, f64),
    to: (f64, f64),
    speed: f64,
) -> usize {
    let length = distance(from, to);
    if length < 1.0 {
        return 0;
    }
    let ticks = (length / speed).ceil().max(1.0) as usize;
    let mut cc = CcV1::of_kind(CcKindV1::ForceMove, ticks as u64);
    cc.dx = (to.0 - from.0).round() as i64;
    cc.dy = (to.1 - from.1).round() as i64;
    cc.speed = (length / ticks as f64).ceil() as u64;
    sim.apply_cc(entity_id, &cc);
    ticks
}

fn world_u64(value: f64) -> u64 {
    if value.is_finite() {
        value.round().max(0.0).min(u64::MAX as f64) as u64
    } else {
        0
    }
}

const CABLE_WIRE_EFFECTS: [&str; 12] = [
    "mlbb_fanny_cable_wire_0",
    "mlbb_fanny_cable_wire_1",
    "mlbb_fanny_cable_wire_2",
    "mlbb_fanny_cable_wire_3",
    "mlbb_fanny_cable_wire_4",
    "mlbb_fanny_cable_wire_5",
    "mlbb_fanny_cable_wire_6",
    "mlbb_fanny_cable_wire_7",
    "mlbb_fanny_cable_wire_8",
    "mlbb_fanny_cable_wire_9",
    "mlbb_fanny_cable_wire_10",
    "mlbb_fanny_cable_wire_11",
];

const CABLE_HOOK_EFFECTS: [&str; 24] = [
    "mlbb_fanny_cable_hook_0",
    "mlbb_fanny_cable_hook_1",
    "mlbb_fanny_cable_hook_2",
    "mlbb_fanny_cable_hook_3",
    "mlbb_fanny_cable_hook_4",
    "mlbb_fanny_cable_hook_5",
    "mlbb_fanny_cable_hook_6",
    "mlbb_fanny_cable_hook_7",
    "mlbb_fanny_cable_hook_8",
    "mlbb_fanny_cable_hook_9",
    "mlbb_fanny_cable_hook_10",
    "mlbb_fanny_cable_hook_11",
    "mlbb_fanny_cable_hook_12",
    "mlbb_fanny_cable_hook_13",
    "mlbb_fanny_cable_hook_14",
    "mlbb_fanny_cable_hook_15",
    "mlbb_fanny_cable_hook_16",
    "mlbb_fanny_cable_hook_17",
    "mlbb_fanny_cable_hook_18",
    "mlbb_fanny_cable_hook_19",
    "mlbb_fanny_cable_hook_20",
    "mlbb_fanny_cable_hook_21",
    "mlbb_fanny_cable_hook_22",
    "mlbb_fanny_cable_hook_23",
];
/// Draw the directional thin steel cable wire (`mlbb_fanny_cable_wire_0..11`) along the
/// tether and one directional hook head at its current endpoint.
fn draw_cable_frame(
    sim: &mut StableSim<'_>,
    caster_id: usize,
    from: (f64, f64),
    anchor: (f64, f64),
    draw_hook: bool,
) {
    // Use the shipped wire sprites alone. Extra debug primitives need
    // separate host calls and can survive for a different frame interval.
    let length = distance(from, anchor);
    let dx = anchor.0 - from.0;
    let dy = anchor.1 - from.1;
    let angle = dy.atan2(dx).rem_euclid(std::f64::consts::TAU);
    let heading = ((angle * 24.0 / std::f64::consts::TAU).round() as usize) % 24;
    if length >= 12_000.0 {
        let wire_effect = CABLE_WIRE_EFFECTS[heading % CABLE_WIRE_EFFECTS.len()];
        // Stop wire segments 10,000 units before the wall anchor so the wire feeds cleanly into the single hook head
        let wire_len = (length - 10_000.0).max(4_000.0);
        let step = 13_000.0;
        let count = (wire_len / step).ceil().clamp(1.0, 11.0) as usize;
        let usable_ratio = (wire_len / length).clamp(0.2, 0.92);
        for i in 0..count {
            let t = ((i as f64 + 0.5) / (count as f64)) * usable_ratio;
            let px = from.0 + dx * t;
            let py = from.1 + dy * t;
            let pos_target = InputTargetV1::pos(world_u64(px), world_u64(py));
            let _ = sim.play_view_effect(wire_effect, caster_id, &pos_target, 0, 0, 0);
        }
    }
    if draw_hook {
        let anchor_target = InputTargetV1::pos(world_u64(anchor.0), world_u64(anchor.1));
        let effect = CABLE_HOOK_EFFECTS[heading];
        let _ = sim.play_view_effect(effect, caster_id, &anchor_target, 0, 0, 0);
    }
}

struct CableDraw;

impl StableEffectType for CableDraw {
    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, caster_id: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Pos.code() {
            return;
        }
        let Some((from, alive)) = sim.get_entity(caster_id).map(|entity| {
            let (x, y) = entity.pos();
            ((x as f64, y as f64), entity.is_alive())
        }) else {
            return;
        };
        if !alive {
            return;
        }
        let refresh_hook = sim.tick() % 6 == 0;
        draw_cable_frame(
            sim,
            caster_id,
            from,
            (input.x as f64, input.y as f64),
            refresh_hook,
        );
    }
}

struct SteelCable;

impl StableEffectType for SteelCable {
    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, caster_id: usize, input: InputTargetV1) {
        let all = units(sim);
        let Some(caster) = all.iter().find(|unit| unit.id == caster_id && unit.alive) else {
            wlog(format!(
                "{} CABLE REFUSED: caster is not alive",
                sim_head(sim, caster_id)
            ));
            return;
        };
        if caster.stack == 0 || fanny_flight::blocked(sim, caster_id) {
            return;
        }
        let key = entity_key(sim, caster_id);
        let flight = fanny_flight::read(key);
        let grid = fanny_flight::cable_grid(sim, flight.as_ref(), &all);
        use fanny_flight::CableAim;
        let prior = flight.as_ref().and_then(fanny_flight::Flight::target);
        let traveling = flight.as_ref().and_then(fanny_flight::Flight::travel_goal).is_some();
        let aim = if input.kind == InputTargetKindV1::Pos.code() {
            let goal = (input.x as f64, input.y as f64);
            if distance(caster.pos, goal) > SKILL2_RANGE {
                return;
            }
            let target = if traveling {
                if let Some(exit) = flight.as_ref().filter(|f| f.escape_goal().is_some()) {
                    let aimed = cable_goal_target(&all, caster, goal, None, |unit| {
                        is_unit_visible(sim, caster.team, unit)
                    });
                    if aimed.is_some_and(|unit| exit.doubles_back(caster.pos, caster.hp, caster.max_hp, unit)) {
                        return;
                    }
                }
                None
            } else {
                cable_goal_target(&all, caster, goal, prior, |unit| {
                    is_unit_visible(sim, caster.team, unit)
                })
            };
            target.map_or(CableAim::Travel(goal), CableAim::Engage)
        } else {
            if traveling {
                return;
            }
            let Some(target) = stock_target(sim, &all, caster, input)
                .filter(|target| prior.is_none_or(|id| id == target.id))
                .filter(|target| distance(caster.pos, target.pos) <= SKILL2_RANGE)
            else { return; };
            CableAim::Engage(target)
        };
        let threat = match aim {
            CableAim::Travel(goal) => retreat_threat(sim, &all, caster)
                .filter(|enemy| distance(goal, enemy.pos) > distance(caster.pos, enemy.pos)),
            CableAim::Engage(_) => None,
        };
        let anchor = if let (CableAim::Travel(goal), Some(threat)) = (aim, threat) {
            let speed = sim.get_entity(caster_id).map_or(0, |u| u.stat().move_speed);
            fanny_flight::escape_anchor(&grid, flight.as_ref(), &all, caster, goal, threat, sim.tick(), speed, 0)
        } else {
            fanny_flight::planned_cast_anchor(&grid, flight.as_ref(), &all, caster, aim, sim.tick())
        };
        let Some(anchor) = anchor else { return; };
        if !fanny_flight::launch(sim, key, flight, grid, caster_id, caster.pos, anchor, aim, threat.map(|enemy| enemy.id)) {
            return;
        }
        if let (CableAim::Travel(goal), Some(enemy)) = (aim, threat) {
            wlog(format!("{} CABLE ESCAPE hp={}/{} from=({:.0},{:.0}) goal=({:.0},{:.0}) pursuer={} gap={:.0}",
                sim_head(sim, caster_id), caster.hp, caster.max_hp, caster.pos.0, caster.pos.1,
                goal.0, goal.1, enemy.id, distance(caster.pos, enemy.pos)));
        }
        // Spend the cue only on a committed hook. Rejected stock attempts
        // must not play the launch voice or steal the next real cast's lock.
        const CUE_LOCK: &str = "mlbb_fanny_voice_cable_lock";
        if !has_named_buff(sim, caster_id, CUE_LOCK) {
            audio::play_voice(sim, caster_id, "mlbb_fanny_voice_skill2");
            sim.add_buff(caster_id, &BuffV1::timed(CUE_LOCK, 180));
        }
        let remaining_charges = caster.stack - 1;
        set_cable_charges(sim, caster_id, remaining_charges);
        sim.entity_remove_buff(caster_id, CABLE_CHAIN);
        sim.add_buff(caster_id, &BuffV1::timed(CABLE_CHAIN, CHAIN_WINDOW));
        let _ = sim.play_view_effect(
            "mlbb_fanny_cable_start",
            caster_id,
            &InputTargetV1::target(caster_id),
            0,
            0,
            0,
        );
        audio::play_throttled_sfx(
            sim,
            caster_id,
            "fighter_skill2",
            1001,
            &InputTargetV1::target(caster_id),
        );

    }

    fn expected_damage(&self, caster_stat: &StatV1) -> (usize, usize) {
        // Empty actions cannot trigger the contact spin. Keep the charged
        // evaluation, speed and movement estimates unchanged.
        if caster_stat.stack == 0 {
            return (0, 0);
        }
        (
            FLIGHT_TORNADO_FLAT + caster_stat.attack * FLIGHT_TORNADO_AD / 100,
            0,
        )
    }

    fn expected_move_distance(&self) -> Option<(usize, u64)> {
        Some((28, CABLE_RANGE as u64))
    }

    fn can_move(&self) -> bool {
        true
    }

    fn linear_move_speed(&self) -> Option<usize> {
        Some(CABLE_SPEED as usize)
    }
}

struct CableImpact;

impl StableEffectType for CableImpact {
    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, caster_id: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Pos.code() {
            return;
        }
        let impact = sim.play_view_effect("mlbb_fanny_cable_impact", caster_id, &input, 0, 0, 0);
        let hook = sim.play_view_effect("mlbb_fanny_cable_hook", caster_id, &input, 0, 0, 0);
        wlog(format!(
            "{} CABLE IMPACT at ({},{}) spark={impact}, hook={hook}",
            sim_head(sim, caster_id),
            input.x,
            input.y
        ));
    }
}

fn play_tornado(
    sim: &mut StableSim<'_>,
    caster_id: usize,
    from: (f64, f64),
    at: (f64, f64),
    team: usize,
    speed: f64,
    nearby_hits: &mut HashSet<usize>,
    cooldown_ready: bool,
) -> bool {
    let all = units(sim);
    nearby_hits.retain(|target| all.iter().any(|unit| {
        unit.id == *target && unit.alive
            && distance(from, unit.pos) <= FLIGHT_TORNADO_RADIUS + unit.radius + 10_000.0
    }));
    if !cooldown_ready {
        return false;
    }
    let targets: Vec<(usize, bool)> = all
        .iter()
        .filter(|unit| {
            unit.alive
                && unit.targetable
                && !unit.tower
                && unit.team != team
                && !nearby_hits.contains(&unit.id)
                && segment_distance(unit.pos, from, at) <= FLIGHT_TORNADO_RADIUS + unit.radius
        })
        .map(|unit| (unit.id, unit.champion))
        .collect();
    if targets.is_empty() {
        return false;
    }
    let attack = sim
        .get_entity(caster_id)
        .map_or(0, |entity| entity.stat().attack);
    sim.play_view_effect(
        "mlbb_fanny_tornado",
        caster_id,
        &InputTargetV1::target(caster_id),
        0,
        FLIGHT_TORNADO_RADIUS as u64,
        0,
    );
    audio::play_throttled_sfx(
        sim,
        caster_id,
        "fighter_skill_hit",
        1002,
        &InputTargetV1::target(caster_id),
    );
    let now_tick = sim.tick();
    let base_damage = FLIGHT_TORNADO_FLAT + attack * FLIGHT_TORNADO_AD / 100;
    let speed_bonus_pct = (12 + (speed / 450.0) as usize).min(24);
    let mut refunded_this_spin = false;
    for (target_id, is_champ) in targets {
        nearby_hits.insert(target_id);
        let marks = if is_champ {
            mark_level(sim, target_id)
        } else {
            0
        };
        let mark_bonus_pct = marks * 12;
        let raw_spin_damage =
            base_damage.saturating_mul(100 + speed_bonus_pct + mark_bonus_pct) / 100;
        // Consecutive Spin Decay: Spins #1 and #2 within 3.0s deal 100% damage; Spin #3+ deals 45% damage!
        let spin_count = if is_champ {
            record_spin_hit_and_get_count(entity_key(sim, target_id), now_tick)
        } else {
            1
        };
        let total_damage = if spin_count <= 2 {
            raw_spin_damage
        } else {
            (raw_spin_damage * 45 / 100).max(1)
        };
        sim.checked_deal_damage(caster_id, target_id, total_damage, 0, AttackTypeV1::Skill);
        if is_champ && !refunded_this_spin {
            refunded_this_spin = true;
            refund_cable_charge_and_heal_with_marks(sim, caster_id, 1, marks);
        }
        if is_champ && apply_or_upgrade_prey_mark(sim, target_id) {
            let mark_effect = if mark_level(sim, target_id) >= 2 {
                "mlbb_fanny_prey_mark_2"
            } else {
                "mlbb_fanny_prey_mark_1"
            };
            let _ = sim.play_view_effect(
                mark_effect,
                caster_id,
                &InputTargetV1::target(target_id),
                0,
                0,
                0,
            );
        }
    }
    true
}

#[derive(Clone, Default)]
struct AirSuperiority {
    owner: Option<usize>,
    voice: audio::VoiceLifecycle,
    was_flying: bool,
    last_speed: f64,
    last_tornado_tick: Option<usize>,
    last_regen_tick: usize,
    nearby_tornado_hits: HashSet<usize>,
}

impl StablePassive for AirSuperiority {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _player: usize, entity_id: usize) {
        self.voice
            .on_spawn(sim, entity_id, Some("mlbb_fanny_voice_idle"));
        sim.entity_remove_buff(entity_id, CABLE_CHAIN);
        set_cable_charges(sim, entity_id, MAX_CABLE_CHARGES);
        self.owner = Some(entity_id);
        // Tag this copy of Fanny before the closure borrows `sim` immutably.
        let spawn_key = entity_key(sim, entity_id);
        fanny_flight::clear(sim, entity_id, spawn_key);
        self.was_flying = false;
        self.last_speed = 0.0;
        self.last_tornado_tick = None;
        self.last_regen_tick = sim.tick();
        self.nearby_tornado_hits.clear();
    }

    fn on_dead(&mut self, sim: &mut StableSim<'_>, _player: usize) {
        // The hook receives the player index. Remove only this spawned entity's flight.
        let Some(entity_id) = self.owner.take() else { return };
        fanny_flight::clear(sim, entity_id, entity_key_ro(sim, entity_id));
        self.was_flying = false;
        self.last_speed = 0.0;
    }

    fn on_attack(
        &mut self,
        sim: &mut StableSim<'_>,
        _player: usize,
        entity_id: usize,
        target_id: usize,
        damage: &mut usize,
    ) {
        if *damage > 0 {
            sim.play_view_effect("mlbb_fanny_shared_hit", entity_id, &InputTargetV1::target(target_id), 0, 0, 0);
        }
        if !has_named_buff(sim, entity_id, FLYING) && !has_named_buff(sim, entity_id, CABLE_CHAIN) {
            return;
        }
        let bonus_percent = (10 + (self.last_speed / 500.0) as usize).min(25);
        *damage = damage.saturating_mul(100 + bonus_percent) / 100;

        let is_enemy_champion = sim.get_entity(target_id).is_some_and(|target| {
            target.is_alive()
                && target.is_champion()
                && target.is_targetable()
                && target.team()
                    != sim
                        .get_entity(entity_id)
                        .map_or(target.team(), |owner| owner.team())
        });

        if is_enemy_champion && apply_or_upgrade_prey_mark(sim, target_id) {
            let mark_effect = if mark_level(sim, target_id) >= 2 {
                "mlbb_fanny_prey_mark_2"
            } else {
                "mlbb_fanny_prey_mark_1"
            };
            let _ = sim.play_view_effect(
                mark_effect,
                entity_id,
                &InputTargetV1::target(target_id),
                0,
                0,
                0,
            );
        }
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _seed: u64, _player: usize, entity_id: usize) {
        self.voice.on_update(
            sim,
            entity_id,
            &["mlbb_fanny_voice_idle"],
            &["mlbb_fanny_voice_run"],
        );
        let tick = sim.tick();
        let Some((position, team, alive)) = sim.get_entity(entity_id).map(|entity| {
            let (x, y) = entity.pos();
            ((x as f64, y as f64), entity.team(), entity.is_alive())
        }) else {
            return;
        };
        let key = entity_key_ro(sim, entity_id);
        if !alive {
            if self.was_flying || has_named_buff(sim, entity_id, FLYING) {
                fanny_flight::clear(sim, entity_id, key);
            }
            self.was_flying = false;
            self.last_speed = 0.0;
            return;
        }

        let airborne = fanny_flight::advance(sim, entity_id, key, position);
        let flying = airborne.is_some();
        let here = airborne.unwrap_or(position);
        if flying && !self.was_flying {
            self.nearby_tornado_hits.clear();
        }
        if flying {
            let speed = distance(position, here);
            if speed > 0.0 {
                self.last_speed = speed;
                let cooldown_ready = self
                    .last_tornado_tick
                    .is_none_or(|last| tick.saturating_sub(last) >= FLIGHT_TORNADO_COOLDOWN);
                if play_tornado(
                    sim, entity_id, position, here, team, speed, &mut self.nearby_tornado_hits, cooldown_ready
                ) {
                    self.last_tornado_tick = Some(tick);
                }
            }
            self.last_regen_tick = tick;
        } else {
            if self.was_flying {
                self.last_speed = 0.0;
                self.last_regen_tick = tick;
            }
            let current_charges = get_cable_charges(sim, entity_id);
            if current_charges >= MAX_CABLE_CHARGES {
                self.last_regen_tick = tick;
            } else if tick.saturating_sub(self.last_regen_tick) >= CABLE_REGEN_TICKS {
                set_cable_charges(sim, entity_id, current_charges + 1);
                self.last_regen_tick = tick;
            }
        }
        self.was_flying = flying;
    }
}

#[derive(Clone, Default)]
struct FannyCableAi { walk: fanny_walk::Footwork, lane_step: fanny_walk::LaneStep, recall: fanny_walk::RecallWatch }

// Consult the stock retreat destination only when the current walking order
// agrees with it. A local pathfinding corner and a farther waypoint can be
// different coordinates on the same exit.
fn retreat_destination(here: (f64, f64), step: (f64, f64), exit: (f64, f64)) -> Option<(f64, f64)> {
    let local = (step.0 - here.0, step.1 - here.1);
    let route = (exit.0 - here.0, exit.1 - here.1);
    let a = distance(here, step);
    let b = distance(here, exit);
    if a < 1.0 || b < 1.0 || local.0 * route.0 + local.1 * route.1 < 0.8 * a * b {
        return None;
    }
    Some(if b > a { exit } else { step })
}

fn retreat_threat<'a>(sim: &StableSim<'_>, all: &'a [UnitSnap], caster: &UnitSnap) -> Option<&'a UnitSnap> {
    if caster.hp.saturating_mul(100) > caster.max_hp.saturating_mul(40) { return None; }
    all.iter()
        .filter(|u| u.alive && u.champion && u.team != caster.team
            && distance(u.pos, caster.pos) <= 100_000.0 && is_unit_visible(sim, caster.team, u))
        .min_by(|a,b| distance(a.pos,caster.pos).total_cmp(&distance(b.pos,caster.pos)).then(a.id.cmp(&b.id)))
}

fn stock_move_goal(base: InputV1) -> Option<(f64, f64)> {
    (base.kind == InputKindV1::Move.code()).then_some((base.x as f64, base.y as f64))
}

// The host sees the six-tick action cooldown, not the mod's charge bank.
// A rejected hook can still start the host's glide animation. Continue a
// real destination instead. Never brake an accepted order at our own feet.
fn follow_order(here: (f64, f64), goal: (f64, f64)) -> Option<InputV1> {
    if distance(here, goal) < 1. {
        return None;
    }
    Some(InputV1::move_to(world_u64(goal.0), world_u64(goal.1)))
}

fn checked_cable(
    memory: &mut fanny_walk::Footwork,
    ctx: &mut StableAiContext<'_>,
    order: InputV1,
) -> Option<InputV1> {
    let player = ctx.player_id();
    {
        let sim = ctx.sim()?;
        let e = sim.get_player(player)?.champion()?;
        if !e.is_alive()
            || !e.cooldown(SkillSlotV1::Skill2)?.unlocked
            || order.target.kind != InputTargetKindV1::Pos.code()
        {
            *memory = Default::default();
            return None;
        }
        if e.stat().stack != 0 {
            *memory = Default::default();
            return stock_hook(ctx, order);
        }
    }
    let jungle = ctx.lane() == Some(LaneV1::Jungle);
    let retreat_order = ctx.run_away_input() == Some(order);
    let walk = ctx
        .run_away_without_skill_input()
        .filter(|w| ctx.is_valid_input(w));
    let goal = (order.target.x as f64, order.target.y as f64);
    let alternative = {
        let sim = ctx.sim()?;
        let e = sim.get_player(player)?.champion()?;
        let all = units(&sim);
        let caster = all.iter().find(|a| a.id == e.id())?;
        let here = caster.pos;
        memory.retire_arrived(entity_key_ro(&sim, e.id()), here);
        let exit = fanny_flight::read(entity_key_ro(&sim, e.id())).and_then(|f| f.escape_goal());
        let threatened = retreat_threat(&sim, &all, caster);
        if let Some(step) = walk.and_then(stock_move_goal) {
            if distance(here, step) > 1.0
                && ((retreat_order && retreat_destination(here, step, goal).is_some())
                    || exit.is_some_and(|p| retreat_destination(here, step, p).is_some())
                    || threatened.is_some_and(|u| distance(step, u.pos) > distance(here, u.pos)))
            {
                if caster.hp.saturating_mul(100) <= caster.max_hp.saturating_mul(40)
                    && fanny_flight::read(entity_key_ro(&sim, e.id())).is_none()
                {
                    memory.remember(entity_key_ro(&sim, e.id()), sim.tick(), step);
                }
                if let Some(pursuer) =
                    threatened.filter(|u| distance(step, u.pos) > distance(here, u.pos))
                {
                    memory.retreating(entity_key_ro(&sim, e.id()), pursuer.id, sim.tick());
                }
                return walk;
            }
        }
        if let Some(next) = exit {
            return follow_order(here, next);
        }
        let victim = cable_goal_target(&all, caster, goal, None, |u| {
            is_unit_visible(&sim, caster.team, u)
        });
        if !retreat_order && caster.hp == caster.max_hp && distance(here, goal) > CABLE_RANGE {
            memory.travel(entity_key_ro(&sim, e.id()), sim.tick(), goal);
        }
        let Some(victim) = victim else {
            // The host aims at camp centres and map waypoints even while
            // the target is out of sight. Keep the ordered destination.
            if distance(here, goal) > CABLE_RANGE || jungle {
                let dest = if retreat_order || threatened.is_some() || fanny_flight::read(entity_key_ro(&sim,e.id())).is_some() {
                    goal
                } else {
                    memory.ground_goal(entity_key_ro(&sim,e.id()),sim.tick(),here,goal,|p| {
                        !is_unsafe_tower_route(&all,caster,p,0.)
                    })
                };
                return follow_order(here, dest);
            }
            return None;
        };
        if caster.hp.saturating_mul(100) <= caster.max_hp.saturating_mul(42)
            && walk.and_then(stock_move_goal).is_some_and(|step| {
                memory.keep_exit(
                    entity_key_ro(&sim, e.id()),
                    sim.tick(),
                    caster,
                    victim,
                    step,
                )
            })
            && !fanny_flight::blocked(&sim, e.id())
            && fanny_flight::read(entity_key_ro(&sim, e.id())).is_none()
        {
            return walk;
        }
        let range = distance(here, victim.pos);
        if range <= 24_000.0
            || (!victim.monster && is_unsafe_tower_route(&all, caster, victim.pos, 0.))
        {
            // Preserve the target through basic recovery. The host owns
            // readiness, cost, damage, and the actual attack animation.
            InputV1::action(InputKindV1::Attack, InputTargetV1::target(victim.id))
        } else if victim.monster && distance(here, victim.pos) > 1. {
            InputV1::move_to(world_u64(victim.pos.0), world_u64(victim.pos.1))
        } else {
            // An empty S2 aimed behind a fresh path is not a new chase order.
            // In the recorded 5v5 this reversed a walk twice in 23 ticks.
            // Yield to the host, without reissuing or locking any waypoint.
            if victim.champion
                && range > 48_000.
                && caster.hp.saturating_mul(100) > caster.max_hp.saturating_mul(42)
                && memory
                    .recent_exit(entity_key_ro(&sim, e.id()), sim.tick(), here, victim.pos)
                    .is_some()
            {
                return None;
            }
            let cooling = e.cooldown(SkillSlotV1::Attack)?.remaining > 0;
            memory
                .safe_step(&sim, &all, caster, victim)
                .or_else(|| {
                    memory.approach(&sim, &all, caster, victim, cooling, || {
                        fanny_map::cable_mode(&sim)
                            .map(|_| fanny_flight::cable_grid(&sim, None, &all))
                    })
                })
                .unwrap_or_else(|| {
                    InputV1::move_to(world_u64(victim.pos.0), world_u64(victim.pos.1))
                })
        }
    };
    if ctx.is_valid_input(&alternative) {
        return Some(alternative);
    }
    // An out-of-range attack can be refused at a defended tower.
    // Only the host may choose the alternate retreat.
    walk.filter(|w| stock_move_goal(*w).is_some_and(|p| {
        let Some(sim) = ctx.sim() else {return false};
        let Some(actor) = sim.get_player(player).and_then(|p|p.champion()) else {return false};
        let (x,y)=actor.pos();
        distance((x as f64,y as f64),p)>1.
    }))
}

// The stock Position S2 can be suggested every six ticks, even with zero
// custom charges. Passing that suggestion through starts the glide BEFORE
// the native effect can refuse it. Check the same wall planner one tick early.
fn stock_hook(ctx: &mut StableAiContext<'_>, order: InputV1) -> Option<InputV1> {
    if order.target.kind != InputTargetKindV1::Pos.code() {
        return None;
    }
    let goal = (order.target.x as f64, order.target.y as f64);
    let jungle = ctx.lane() == Some(LaneV1::Jungle);
    let retreat = ctx.run_away_input() == Some(order);
    let pid = ctx.player_id();
    let fallback = {
        let sim = ctx.sim()?;
        let actor = sim.get_player(pid)?.champion()?;
        let id = actor.id();
        if !actor.is_alive() || !actor.cooldown(SkillSlotV1::Skill2)?.unlocked {
            return None;
        }
        let all = units(&sim);
        let caster = all.iter().find(|u| u.id == id)?;
        let flight = fanny_flight::read(entity_key_ro(&sim, id));
        let prior = flight.as_ref().and_then(fanny_flight::Flight::target);
        let traveling = flight
            .as_ref()
            .and_then(fanny_flight::Flight::travel_goal)
            .is_some();
        let here = caster.pos;
        let victim = cable_goal_target(&all, caster, goal, None, |u| {
            is_unit_visible(&sim, caster.team, u)
        });
        let target = victim.filter(|u| !traveling && prior.is_none_or(|n| n == u.id));
        let exit = flight.as_ref().and_then(|f| f.escape_goal());
        let stale = flight.as_ref().zip(victim).is_some_and(|(f, u)| {
            exit.is_some() && f.doubles_back(here, caster.hp, caster.max_hp, u)
        });
        let threat = retreat_threat(&sim, &all, caster);
        let gap = distance(here, goal);
        // A grounded farmer is already hitting this monster. A brand-new
        // approach hook can lose its wall before release. Never intercept a
        // pending hook, champion play, escape or airborne redirect here.
        let keep_farming = jungle && !retreat && flight.is_none() && threat.is_none()
            && victim.is_some_and(|u| u.monster && distance(here, u.pos) <= 24_000.)
            && actor.cooldown(SkillSlotV1::Attack)?.remaining > 0;
        if !keep_farming && !stale
            && caster.stack > 0
            && gap > 1.
            && gap <= SKILL2_RANGE
            && !fanny_flight::blocked(&sim, id)
        {
            use fanny_flight::CableAim;
            let grid = fanny_flight::cable_grid(&sim, flight.as_ref(), &all);
            let aim = target.map_or(CableAim::Travel(goal), CableAim::Engage);
            let pursuer = threat
                .filter(|u| target.is_none() && distance(goal, u.pos) > distance(here, u.pos));
            let anchor = if let Some(u) = pursuer {
                fanny_flight::escape_anchor(
                    &grid,
                    flight.as_ref(),
                    &all,
                    caster,
                    goal,
                    u,
                    sim.tick(),
                    actor.stat().move_speed,
                    1,
                )
            } else {
                fanny_flight::planned_anchor(&grid, flight.as_ref(), &all, caster, aim, sim.tick())
            };
            if anchor.is_some() {
                return None;
            }
        }
        // Queue the normal target command when in reach. Under towers
        // never synthesize a direct movement order into the danger zone.
        // Only issue an attack if the host accepts it.
        let action = if let Some(u) = victim.filter(|u| {
            !stale
                && !retreat
                && exit.is_none()
                && (distance(here, u.pos) <= 24_000.
                    || is_unsafe_tower_route(&all, caster, u.pos, 0.))
        }) {
            Some(InputV1::action(
                InputKindV1::Attack,
                InputTargetV1::target(u.id),
            ))
        } else {
            None
        };
        let step = exit
            .or_else(|| flight.as_ref()?.travel_goal())
            .unwrap_or(goal);
        let step = (!retreat
            && (victim.is_some() || flight.is_some() || gap > CABLE_RANGE || jungle)
            && distance(here, step) > 1.0
            && !stale
            && (victim.is_none() || !is_unsafe_tower_route(&all, caster, step, 0.)))
        .then(|| InputV1::move_to(world_u64(step.0), world_u64(step.1)));
        (action, step, retreat || stale || exit.is_some(), here)
    };
    let walk = if fallback.2 {
        ctx.run_away_without_skill_input()
            .filter(|a| stock_move_goal(*a).is_some_and(|p| distance(p, fallback.3) > 1.0))
    } else {
        None
    };
    walk.or(fallback.0)
        .or(fallback.1)
        .filter(|i| ctx.is_valid_input(i))
        .or_else(|| {
            if fallback.0.is_none() {return None;}
            ctx.run_away_without_skill_input().filter(|w| stock_move_goal(*w).is_some_and(|p| distance(p,fallback.3)>1.) && ctx.is_valid_input(w))
        })
}

impl StablePlayerAi for FannyCableAi {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(self.clone())
    }

    fn id(&self) -> String {
        "mlbb_fanny_cable_chain_ai".to_string()
    }

    fn priority(&self) -> i32 {
        100
    }

    fn matches(&self, init: &StableAiInit) -> bool {
        init.champion_name.to_ascii_lowercase().contains("fanny")
    }

    fn think(
        &mut self,
        ctx: &mut StableAiContext<'_>,
        base_input: Option<InputV1>,
    ) -> Option<InputV1> {
        if let Some(home) = self.recall.preserve(ctx, base_input) {
            self.walk = Default::default();
            self.lane_step = Default::default();
            return Some(home);
        }
        self.walk.observe_order(base_input);
        let planned = self.plan(ctx, base_input);
        if planned.is_some() {
            self.lane_step = Default::default();
            return planned;
        }
        if let Some(goal) = base_input.and_then(stock_move_goal) {
            return self.lane_step.after_plan(ctx, goal);
        }
        if base_input.is_some_and(|order| order.kind != InputKindV1::Skill2.code()) {
            self.lane_step = Default::default();
        }
        None
    }
}

impl FannyCableAi {
    fn plan(&mut self, ctx: &mut StableAiContext<'_>, base_input: Option<InputV1>) -> Option<InputV1> {
        use fanny_flight::CableAim;
        if let Some(order) = base_input.filter(|a| a.kind == InputKindV1::Skill2.code()) {
            return checked_cable(&mut self.walk, ctx, order);
        }
        if let Some(action) = base_input.and_then(|order| fanny_camp::settle(ctx, order)) {
            return Some(action);
        }
        let stock_goal = match base_input {
            Some(input) => Some(stock_move_goal(input)?),
            None => None,
        };
        let retreat_walk = stock_goal.and_then(|_| ctx.run_away_without_skill_input()).and_then(stock_move_goal);
        if let Some(action) = stock_goal.and_then(|step| self.walk.settle(ctx, step, retreat_walk)) {
            return Some(action);
        }
        let retreat = stock_goal.is_some() && stock_goal == retreat_walk;
        let player = ctx.player_id();
        let candidate = {
            let sim = ctx.sim()?;
            let entity = sim.get_player(player)?.champion()?;
            let id = entity.id();
            let flight = fanny_flight::read(entity_key_ro(&sim, id));
            let cd = entity.cooldown(SkillSlotV1::Skill2)?;
            if !cd.unlocked || cd.remaining != 0 || entity.stat().stack == 0
                || fanny_flight::blocked(&sim, id)
            {
                return None;
            }
            // Stagger idle movement searches, where the exact cast tick is flexible.
            if flight.is_none() && (!sim.tick().is_multiple_of(4) || stock_goal.is_none()) {
                return None;
            }
            let all = units(&sim);
            let caster = all.iter().find(|unit| unit.id == id && unit.alive)?;
            // Once a retreat hook has fired, a stale walk back toward the enemy
            // must not send the next hook the other way. Re-evaluate the
            // current retreat waypoint, threat, tower safety and travel time.
            let committed_exit = flight.as_ref().and_then(fanny_flight::Flight::escape_goal);
            let exit = stock_goal.zip(retreat_walk)
                .and_then(|(step, helper)| retreat_destination(caster.pos, step, helper))
                .or_else(|| retreat_destination(caster.pos, committed_exit?, retreat_walk?));
            let escape = exit.and_then(|goal| {
                let threat = retreat_threat(&sim, &all, caster)?;
                (distance(goal, threat.pos) > distance(caster.pos, threat.pos)
                    && cable_goal_target(&all, caster, goal, None, |u| is_unit_visible(&sim, caster.team, u)).is_none())
                    .then_some((goal, threat))
            });
            let prior = flight.as_ref().and_then(fanny_flight::Flight::target);
            let toward_target = prior
                .filter(|_| !retreat)
                .and_then(|target| stock_target(&sim, &all, caster, InputTargetV1::target(target)))
                .filter(|target| stock_goal.is_none_or(|goal| {
                    distance(goal, target.pos) + 6_000.0 < distance(caster.pos, target.pos)
                }));
            let (goal, aim) = if let Some((goal, _)) = escape {
                (goal, CableAim::Travel(goal))
            } else if let Some(target) = toward_target {
                (target.pos, CableAim::Engage(target))
            } else {
                let goal = stock_goal.or_else(|| flight.as_ref()?.travel_goal())?;
                (goal, CableAim::Travel(goal))
            };
            if distance(caster.pos, goal) > SKILL2_RANGE {
                return None;
            }
            let grid = fanny_flight::cable_grid(&sim, flight.as_ref(), &all);
            if let Some((_, threat)) = escape {
                fanny_flight::escape_anchor(&grid, flight.as_ref(), &all, caster, goal, threat, sim.tick(), entity.stat().move_speed, 1)?;
            } else {
                fanny_flight::planned_anchor(&grid, flight.as_ref(), &all, caster, aim, sim.tick())?;
            }
            let point = InputTargetV1::pos(world_u64(goal.0), world_u64(goal.1));
            InputV1::action(InputKindV1::Skill2, point)
        };
        ctx.is_valid_input(&candidate).then_some(candidate)
    }
}

struct CutThroat;

impl StableEffectType for CutThroat {
    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, caster_id: usize, input: InputTargetV1) {
        let all = units(sim);
        let Some(caster) = all.iter().find(|unit| unit.id == caster_id && unit.alive) else {
            return;
        };
        let Some(target) = stock_target(sim, &all, caster, input).filter(|target| target.champion) else {
            return;
        };
        let target_distance = distance(caster.pos, target.pos);
        // Generous leash so targets moving slightly during cast windup never fizzle the Ult
        if target_distance > ULT_RANGE * 1.6 {
            return;
        }
        let grid = current_grid(&all);
        fanny_flight::clear(sim, caster_id, entity_key_ro(sim, caster_id));
        let travel_distance = (target_distance - ULT_CONTACT).max(0.0);
        let raw_dest = if target_distance > 1.0 {
            (
                caster.pos.0 + (target.pos.0 - caster.pos.0) / target_distance * travel_distance,
                caster.pos.1 + (target.pos.1 - caster.pos.1) / target_distance * travel_distance,
            )
        } else {
            target.pos
        };
        let dest = if grid.solid(raw_dest.0, raw_dest.1) {
            target.pos
        } else {
            raw_dest
        };
        let ticks = if travel_distance > 1_000.0 {
            force_move(sim, caster_id, caster.pos, dest, ULT_SPEED)
        } else {
            0
        };
        let target_input = InputTargetV1::target(target.id);
        let _ = sim.play_view_effect("mlbb_fanny_takeoff", caster_id, &InputTargetV1::pos(world_u64(caster.pos.0), world_u64(caster.pos.1)), 0, 0, 0);
        if ticks == 0 {
            cut_throat_hit(sim, caster_id, target.id);
        } else {
            sim.queue_effect(
                "mlbb_fanny_wall:cut_throat_hit",
                AttackTypeV1::Skill,
                caster_id,
                &target_input,
                ticks,
            );
        }
        audio::play_throttled_sfx(sim, caster_id, "fighter_ult", 1003, &target_input);
        wlog(format!(
            "{} CUT THROAT CAST on target #{} dist={:.0} ticks={}",
            sim_head(sim, caster_id),
            target.id,
            target_distance,
            ticks
        ));
    }

    fn expected_damage(&self, caster_stat: &StatV1) -> (usize, usize) {
        (
            ULT_FLAT_DAMAGE + caster_stat.attack * (ULT_BASE_AD_RATIO + ULT_MARK_AD_RATIO) / 100,
            0,
        )
    }

    fn expected_move_distance(&self) -> Option<(usize, u64)> {
        Some((8, 52_000))
    }

    fn can_move(&self) -> bool {
        true
    }
}

struct CutThroatHit;

impl StableEffectType for CutThroatHit {
    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, caster_id: usize, input: InputTargetV1) {
        if input.kind != InputTargetKindV1::Target.code() {
            return;
        }
        cut_throat_hit(sim, caster_id, input.target_id);
    }
}

fn cut_throat_hit(sim: &mut StableSim<'_>, caster_id: usize, target_id: usize) {
    let Some(caster) = sim.get_entity(caster_id) else {
        return;
    };
    let Some(target) = sim.get_entity(target_id) else {
        return;
    };
    if !caster.is_alive() || !target.is_alive() || !target.is_targetable() {
        return;
    }
    let (cx, cy) = caster.pos();
    let (tx, ty) = target.pos();
    let dist = distance((cx as f64, cy as f64), (tx as f64, ty as f64));
    if dist > ULT_RANGE * 1.6 + target.radius() as f64 {
        return;
    }
    let attack = caster.stat().attack;
    let prey_stacks = mark_level(sim, target_id).min(2);
    let damage =
        ULT_FLAT_DAMAGE + attack * (ULT_BASE_AD_RATIO + prey_stacks * ULT_MARK_AD_RATIO) / 100;
    let target_input = InputTargetV1::target(target_id);
    let _ = sim.play_view_effect("mlbb_fanny_cut_throat", caster_id, &target_input, 0, 0, 0);
    sim.checked_deal_damage(caster_id, target_id, damage, 0, AttackTypeV1::Skill);
    refund_cable_charge_and_heal(sim, caster_id, 1 + prey_stacks.min(1));
    sim.entity_remove_buff(target_id, PREY_1);
    sim.entity_remove_buff(target_id, PREY_2);
    wlog(format!(
        "{} CUT THROAT HIT target #{} stacks={} raw_dmg={}",
        sim_head(sim, caster_id),
        target_id,
        prey_stacks,
        damage
    ));
}

// ---------------------------------------------------------------------------
// MLBB Aldous — Late-Game Soul Steal Stack Engine & Contract: Transform
// ---------------------------------------------------------------------------

static ALDOUS_STACKS: LazyLock<Mutex<HashMap<EntityKey, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

const ALDOUS_MAX_STACKS: usize = 1000;

fn capped_aldous_stacks(current: usize, gained: usize) -> usize {
    current.saturating_add(gained).min(ALDOUS_MAX_STACKS)
}

fn aldous_s1_primary_damage(level: usize, attack: usize, stacks: usize) -> usize {
    let level_bonus = level.saturating_sub(1).saturating_mul(80) / 11;
    let capped_stacks = stacks.min(ALDOUS_MAX_STACKS);
    40 + level_bonus + attack + capped_stacks.saturating_mul(5) / 2
}

fn aldous_base_stat(level: usize, stack: usize) -> StatV1 {
    let lvl_growth = level.saturating_sub(1);
    StatV1 {
        attack: 65 + 4 * lvl_growth,
        magic_power: 0,
        hp: 700 + 110 * lvl_growth,
        defence: 35 + 5 * lvl_growth,
        magic_resistance: 32 + 2 * lvl_growth,
        move_speed: 1050,
        hp_regen: 8,
        stack,
        crit_chance: 0,
    }
}

fn get_aldous_stacks(sim: &mut StableSim<'_>, entity_id: usize) -> usize {
    let key = entity_key(sim, entity_id);
    ALDOUS_STACKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(&key)
        .copied()
        .unwrap_or(0)
}

fn add_aldous_stacks(sim: &mut StableSim<'_>, entity_id: usize, gained: usize) -> usize {
    let key = entity_key(sim, entity_id);
    let next = {
        let mut map = ALDOUS_STACKS.lock().unwrap_or_else(|p| p.into_inner());
        let entry = map.entry(key).or_insert(0);
        *entry = capped_aldous_stacks(*entry, gained);
        *entry
    };
    let level = sim
        .get_entity(entity_id)
        .map_or(1, |entity| entity.level().max(1));
    let base_stat = aldous_base_stat(level, next);
    sim.entity_set_base_stat(entity_id, &base_stat);
    next
}

#[derive(Default, Clone, Copy)]
struct AldousSoulSlam;

impl StableEffectType for AldousSoulSlam {
    fn apply(&self, sim: &mut StableSim<'_>, _seed: u64, caster_id: usize, input: InputTargetV1) {
        let Some(caster) = sim.get_entity(caster_id) else {
            return;
        };
        if !caster.is_alive() {
            return;
        }
        let team = caster.team();
        let attack = caster.stat().attack;
        let level = caster.level().max(1);
        let (cx, cy) = caster.pos();
        let stacks = get_aldous_stacks(sim, caster_id);

        // 40 + ((level - 1) * 80 / 11) + 100% AD + 2.5 per Soul Steal stack.
        // At 1,000 stacks the stack term contributes +2,500 raw damage; nearby splash remains 40%.
        let primary_dmg = aldous_s1_primary_damage(level, attack, stacks);
        let splash_dmg = primary_dmg * 40 / 100;

        let primary_id = if input.kind == InputTargetKindV1::Target.code() {
            Some(input.target_id)
        } else {
            None
        };

        let all = units(sim);
        let mut champ_kill_stacks = 0usize;
        let mut non_champ_kill_stacks = 0usize;

        for u in &all {
            // Never hit Towers/Base with Skill 1 so Aldous cannot one-shot the Base
            if !u.alive || !u.targetable || u.team == team || u.tower {
                continue;
            }
            let is_primary = primary_id == Some(u.id);
            let dist = distance((cx as f64, cy as f64), u.pos);
            if !is_primary && dist > 26_000.0 + u.radius {
                continue;
            }
            let dmg = if is_primary { primary_dmg } else { splash_dmg };
            let prev_hp = u.hp;
            sim.checked_deal_damage(caster_id, u.id, dmg, 0, AttackTypeV1::Skill);
            let died = sim
                .get_entity(u.id)
                .map_or(true, |after| !after.is_alive() || after.hp().0 == 0);
            if died && prev_hp > 0 {
                if u.champion {
                    champ_kill_stacks += 12;
                } else if u.monster {
                    non_champ_kill_stacks += 6;
                } else {
                    non_champ_kill_stacks += 4;
                }
            }
        }

        let gained_stacks = champ_kill_stacks + non_champ_kill_stacks.min(6);
        if gained_stacks > 0 {
            add_aldous_stacks(sim, caster_id, gained_stacks);
        }
    }
}

#[derive(Default, Clone)]
struct AldousContractPassive {
    voice: audio::VoiceLifecycle,
    basic_attack_count: usize,
    last_farm_tick: usize,
    last_shield_tick: Option<usize>,
}

impl StablePassive for AldousContractPassive {
    fn clone_box(&self) -> Box<dyn StablePassive> {
        Box::new(self.clone())
    }

    fn on_spawn(&mut self, sim: &mut StableSim<'_>, _player: usize, entity_id: usize) {
        self.voice
            .on_spawn(sim, entity_id, Some("mlbb_aldous_voice_idle"));
        self.basic_attack_count = 0;
        self.last_farm_tick = sim.tick();
        self.last_shield_tick = None;
        let current = get_aldous_stacks(sim, entity_id);
        let level = sim
            .get_entity(entity_id)
            .map_or(1, |entity| entity.level().max(1));
        let base_stat = aldous_base_stat(level, current);
        sim.entity_set_base_stat(entity_id, &base_stat);
    }

    fn on_update(&mut self, sim: &mut StableSim<'_>, _seed: u64, _player: usize, entity_id: usize) {
        self.voice.on_update(
            sim,
            entity_id,
            &["mlbb_aldous_voice_idle"],
            &["mlbb_aldous_voice_run"],
        );
        let Some(me) = sim.get_entity(entity_id) else {
            return;
        };
        if !me.is_alive() {
            return;
        }
        let now = sim.tick();
        if now.saturating_sub(self.last_farm_tick) >= 300 {
            self.last_farm_tick = now;
            // Ambient Soul Steal absorption (+1 stack every 5s = 300 ticks)
            add_aldous_stacks(sim, entity_id, 1);
        }
    }

    fn on_attack(
        &mut self,
        sim: &mut StableSim<'_>,
        _player: usize,
        entity: usize,
        _target: usize,
        _damage: &mut usize,
    ) {
        self.basic_attack_count += 1;
        // Contract: Transform — Every 3rd basic attack (with a 5.0s = 300-tick internal cooldown)
        // grants a 2.0s (120-tick) shield: 35 + 5*Level + 0.45*Stacks
        let now = sim.tick();
        let cd_ready = self
            .last_shield_tick
            .is_none_or(|last| now.saturating_sub(last) >= 300);
        if self.basic_attack_count % 3 == 0 && cd_ready {
            self.last_shield_tick = Some(now);
            let stacks = get_aldous_stacks(sim, entity);
            let level = sim.get_entity(entity).map_or(1, |e| e.level().max(1));
            let shield_amt = 35 + level * 5 + (stacks * 45 / 100);
            let _ = sim.entity_add_shield(entity, shield_amt, 120);
            sim.add_buff(entity, &BuffV1::timed("mlbb_aldous_p_shield", 120));
        }
    }

    fn on_kill(&mut self, sim: &mut StableSim<'_>, _player: usize, entity: usize, _victim: usize) {
        add_aldous_stacks(sim, entity, 10);
    }
}

fn init(host: &StableHost) -> StableMod {
    let _ = std::fs::rename(&*LOG_PATH, LOG_PATH.with_extension("prev.log"));
    // Which build is actually loaded? Until now nothing in the log said, so a stale DLL
    // was indistinguishable from a broken one.
    wlog(&format!(
        "=== MLBB Heroes {} loaded",
        env!("CARGO_PKG_VERSION")
    ));
    let game = host.game_version();
    wlog(&format!("TFM2 {}.{}.{}; host ABI {}", game.major, game.minor, game.patch, host.abi_level()));
    wlog("[HANABI v5] Petal projectile owner-team fix active; use per-origin PETAL_SPAWN/PETAL_HIT traces to verify in match.");
    host.log(
        LogLevel::Info,
        "Sun candidate loaded. Fanny follows stock AI and retains airborne cable redirects.",
    );
    let mut module = StableMod::new(MOD_ID);
    domain_data::register(&mut module);
    duel_contacts::register_hits(&mut module);
    audio::register_native_cues(&mut module);
    popol_probe::register(&mut module);
    // Bracket client updates so Julian audio follows fresh viewer ticks, including pause/seek.
    granger::register(&mut module);
    lesley::register(&mut module);
    valir::register(&mut module);
    hanzo::register(&mut module);
    atlas::register(&mut module);
    yu_zhong::register(&mut module);
    xborg::register(&mut module);
    minotaur::register(&mut module);
    saber::register(&mut module);
    miya::register(&mut module);
    layla::register(&mut module);
    moskov::register(&mut module);
    harley::register(&mut module);
    hayabusa::register(&mut module);
    paquito::register(&mut module);
    yin::register(&mut module);
    barats::register(&mut module);
    hylos::register(&mut module);
    helcurt::register(&mut module);
    novaria::register(&mut module);
    alice::register(&mut module);
    thamuz::register(&mut module);
    nolan::register(&mut module);
    roger::register(&mut module);
    nana::register(&mut module);
    module.set_extension(hanzo::Extension);
    franco::register(&mut module);
    balmond::register(&mut module);
    alpha::register(&mut module);
    obsidia::register(&mut module);
    argus::register(&mut module);
    arlott::register(&mut module);
    module.scoped().add_native_effect("mlbb_heroes:cable", SteelCable);
    module.scoped().add_native_effect(CABLE_IMPACT_EFFECT, CableImpact);
    module.scoped().add_native_effect(CABLE_DRAW_EFFECT, CableDraw);
    module.scoped().add_native_effect("mlbb_heroes:cut_throat", CutThroat);
    module.scoped().add_native_effect("mlbb_heroes:cut_throat_hit", CutThroatHit);
    module.add_native_passive("mlbb_heroes:air_superiority", AirSuperiority::default());
    module.scoped().add_native_effect("mlbb_heroes:aldous_s1_slam", AldousSoulSlam);
    module.add_native_passive(
        "mlbb_heroes:contract_transform",
        AldousContractPassive::default(),
    );
    module.add_native_passive(
        "mlbb_aldous:contract_transform",
        AldousContractPassive::default(),
    );
    module.scoped().add_native_effect("mlbb_fanny_wall:cable", SteelCable);
    module.scoped().add_native_effect("mlbb_fanny_wall:cable_impact", CableImpact);
    module.scoped().add_native_effect("mlbb_fanny_wall:cable_draw", CableDraw);
    module.scoped().add_native_effect("mlbb_fanny_wall:cut_throat", CutThroat);
    module.scoped().add_native_effect("mlbb_fanny_wall:cut_throat_hit", CutThroatHit);
    module.add_native_passive("mlbb_fanny_wall:air_superiority", AirSuperiority::default());
    lancelot::register(&mut module);
    estes::register(&mut module);
    angela::register(&mut module);
    benedetta::register(&mut module);
    fredrinn::register(&mut module);
    clint::register(&mut module);
    faramis::register(&mut module);
    eudora::register(&mut module);
    julian::register(&mut module);
    gusion::register(&mut module);
    karrie::register(&mut module);
    hanabi::register(&mut module);
    uranus::register(&mut module);
    chou::register(&mut module);
    vexana::register(&mut module);
    zhask::register(&mut module);
    gord::register(&mut module);
    belerick::register(&mut module);
    cecilion::register(&mut module);
    johnson::register(&mut module);
    sun::register(&mut module);
    module.add_player_input_ai(FannyCableAi::default());
    module.set_map_customizer(FannyMapReader);
    module
}

declare_stable_mod!(init, requires = 13);

// These exercise restored v3.1 production code through mocked host callbacks.
// Newer escape/jitter assertions were retired together with those reverted features.
// This suite does not establish observed gameplay or improved escape behavior.
#[cfg(test)]
mod fanny_reference_regression {
    use super::*;
    use std::{ffi::c_void, mem::size_of};

    static TEST_SEED: AtomicU64 = AtomicU64::new(800_000);

    struct Host {
        now: usize,
        seed: u64,
        actors: Vec<UnitSnap>,
        buffs: Vec<BuffV1>,
        retreat: Option<InputV1>,
        retreat_walk: Option<InputV1>,
        cooldown: CooldownV1,
        hidden: bool,
        observed_wires: Vec<(usize, f64)>,
        sim_kind: u32,
        reject_cable: bool,
        ignore_position_writes: bool,
        cc: Option<CcV1>,
        damage: Vec<(usize, usize)>,
    }

    impl Host {
        fn new() -> Self {
            let seed = TEST_SEED.fetch_add(1, Ordering::Relaxed);
            let caster = UnitSnap {
                id: 1, pos: (310_000.0, 64_000.0), team: 1, alive: true,
                targetable: true, champion: true, tower: false, monster: false,
                radius: 8_000.0, hp: 200, max_hp: 750, stack: 10,
            };
            let pursuer = UnitSnap { id: 2, pos: (270_000.0, 64_000.0), team: 2, ..caster.clone() };
            let target = UnitSnap { id: 3, pos: (780_000.0, 64_000.0), team: 2, ..caster.clone() };
            let walk = InputV1::move_to(700_000, 64_000);
            Self {
                now: 1, seed, actors: vec![caster, pursuer, target],
                buffs: vec![BuffV1::named(&format!("{SIM_COPY_PREFIX}{seed}"))],
                retreat: Some(walk), retreat_walk: Some(walk),
                cooldown: CooldownV1 { unlocked: true, charges: 1, ..CooldownV1::default() },
                hidden: false, reject_cable: false,
                observed_wires: Vec::new(), sim_kind: 0, ignore_position_writes: false, cc: None, damage: Vec::new(),
            }
        }

        fn table() -> SimVtableV1 {
            let mut t: SimVtableV1 = unsafe { std::mem::zeroed() };
            t.size = size_of::<SimVtableV1>();
            t.tick = Some(tick);
            t.seed = Some(seed);
            t.entity_count = Some(count);
            t.entity_at = Some(at);
            t.entity_is_valid = Some(valid);
            t.entity_pos = Some(pos);
            t.entity_stat = Some(stat);
            t.entity_hp = Some(hp);
            t.entity_team = Some(team);
            t.entity_level = Some(level);
            t.entity_is_alive = Some(alive);
            t.entity_is_champion = Some(champion);
            t.entity_is_tower = Some(tower);
            t.entity_is_targetable = Some(targetable);
            t.entity_buff_count = Some(buff_count);
            t.entity_buff_at = Some(buff_at);
            t.entity_cc_count = Some(cc_count);
            t.entity_cc_at = Some(cc_at);
            t.add_buff = Some(add_buff);
            t.entity_remove_buff = Some(remove_buff);
            t.entity_set_base_stat = Some(set_stat);
            t.entity_set_pos = Some(set_pos);
            t.play_view_effect = Some(collect_wire);
            t.sim_origin = Some(origin);
            t.entity_cooldown = Some(cooldown);
            t.player_is_valid = Some(player_valid);
            t.player_champion = Some(player_champion);
            t.is_visible = Some(visible);
            t.apply_cc = Some(apply_cc);
            t.deal_damage = Some(damage);
            t
        }

        fn sim<T>(&mut self, f: impl FnOnce(&mut StableSim<'_>) -> T) -> T {
            let table = Self::table();
            let mut raw = SimCtxV1 {
                size: size_of::<SimCtxV1>(), sim: &table, frame: std::ptr::null(),
                state: self as *mut _ as *mut c_void,
            };
            f(&mut unsafe { StableSim::from_raw(&mut raw).unwrap() })
        }

        fn ai(&mut self, base: Option<InputV1>) -> Option<InputV1> {
            self.decide(&mut FannyCableAi::default(), base)
        }

        fn decide(&mut self, ai: &mut FannyCableAi, base: Option<InputV1>) -> Option<InputV1> {
            let sim = Self::table();
            let mut table: AiVtableV1 = unsafe { std::mem::zeroed() };
            table.size = size_of::<AiVtableV1>();
            table.player_id = Some(ai_player);
            table.is_valid_input = Some(ai_valid);
            table.run_away_input = Some(retreat);
            table.run_away_without_skill_input = Some(retreat_walk);
            let mut raw = AiCtxV1 {
                size: size_of::<AiCtxV1>(), vtable: &table,
                state: self as *mut _ as *mut c_void, sim: &sim,
                sim_state: self as *mut _ as *mut c_void,
            };
            ai.think(&mut unsafe { StableAiContext::from_raw(&mut raw).unwrap() }, base)
        }

        fn flight(&mut self) -> Option<fanny_flight::Flight> {
            self.sim(|sim| fanny_flight::read(entity_key_ro(sim, 1)))
        }

        fn cast_cable(&mut self, order: InputV1) {
            assert_eq!(order.kind, InputKindV1::Skill2.code());
            assert_eq!(order.target.kind, InputTargetKindV1::Pos.code(), "Steel Cable is a Position action");
            assert!(unsafe { ai_valid(self as *const _ as *const c_void, &order) });
            // Model the declared Position boundary: only its actual world
            // point survives, not spare fields or an AI-side intent cache.
            let delivered = InputTargetV1::pos(order.target.x, order.target.y);
            self.sim(|sim| SteelCable.apply(sim, 0, 1, delivered));
        }

        fn advance(&mut self) -> Option<((f64, f64), (f64, f64))> {
            self.sim(|sim| {
                let here = sim.get_entity(1).unwrap().pos();
                let from = (here.0 as f64, here.1 as f64);
                fanny_flight::advance(sim, 1, entity_key_ro(sim, 1), from).map(|to| (from, to))
            })
        }
    }

    unsafe fn host<'a>(p: *const c_void) -> &'a Host { &*(p as *const Host) }
    unsafe fn host_mut<'a>(p: *mut c_void) -> &'a mut Host { &mut *(p as *mut Host) }
    unsafe fn actor<'a>(p: *const c_void, id: EntityHandleV1) -> &'a UnitSnap {
        &host(p).actors[id.id().unwrap() - 1]
    }
    unsafe extern "C" fn tick(p: *const c_void) -> usize { host(p).now }
    unsafe extern "C" fn seed(p: *const c_void) -> u64 { host(p).seed }
    unsafe extern "C" fn count(p: *const c_void) -> usize { host(p).actors.len() }
    unsafe extern "C" fn at(_: *const c_void, i: usize) -> EntityHandleV1 { EntityHandleV1::from_id(i + 1) }
    unsafe extern "C" fn valid(p: *const c_void, id: EntityHandleV1) -> bool {
        id.id().is_some_and(|id| id > 0 && id <= host(p).actors.len())
    }
    unsafe extern "C" fn pos(p: *const c_void, id: EntityHandleV1, x: *mut u64, y: *mut u64) -> bool {
        let a = actor(p, id); *x = world_u64(a.pos.0); *y = world_u64(a.pos.1); true
    }
    unsafe extern "C" fn stat(p: *const c_void, id: EntityHandleV1, out: *mut StatV1) -> bool {
        *out = fanny_base_stat(3, actor(p, id).stack); true
    }
    unsafe extern "C" fn hp(p: *const c_void, id: EntityHandleV1, hp: *mut usize, max: *mut usize) -> bool {
        let a = actor(p, id); *hp = a.hp; *max = a.max_hp; true
    }
    unsafe extern "C" fn team(p: *const c_void, id: EntityHandleV1) -> usize { actor(p, id).team }
    unsafe extern "C" fn level(_: *const c_void, _: EntityHandleV1) -> usize { 3 }
    unsafe extern "C" fn alive(p: *const c_void, id: EntityHandleV1) -> bool { actor(p, id).alive }
    unsafe extern "C" fn champion(p: *const c_void, id: EntityHandleV1) -> bool { actor(p, id).champion }
    unsafe extern "C" fn tower(p: *const c_void, id: EntityHandleV1) -> bool { actor(p, id).tower }
    unsafe extern "C" fn targetable(p: *const c_void, id: EntityHandleV1) -> bool { actor(p, id).targetable }
    unsafe extern "C" fn visible(p: *const c_void, _: usize, _: usize) -> bool { !host(p).hidden }
    unsafe extern "C" fn buff_count(p: *const c_void, id: EntityHandleV1) -> usize {
        if id.id() == Some(1) { host(p).buffs.len() } else { 0 }
    }
    unsafe extern "C" fn buff_at(p: *const c_void, _: EntityHandleV1, i: usize, out: *mut BuffV1) -> bool {
        if let Some(buff) = host(p).buffs.get(i) { *out = *buff; true } else { false }
    }
    unsafe extern "C" fn cc_count(p: *const c_void, id: EntityHandleV1) -> usize {
        usize::from(id.id() == Some(1) && host(p).cc.is_some())
    }
    unsafe extern "C" fn cc_at(p: *const c_void, _: EntityHandleV1, _: usize, out: *mut CcV1) -> bool {
        if let Some(cc) = host(p).cc { *out = cc; true } else { false }
    }
    unsafe extern "C" fn add_buff(p: *mut c_void, target: usize, buff: *const BuffV1) {
        if target == 1 { host_mut(p).buffs.push(*buff); }
    }
    unsafe extern "C" fn remove_buff(p: *mut c_void, id: EntityHandleV1, name: *const u8, len: usize) -> usize {
        if id.id() != Some(1) { return 0; }
        let name = std::str::from_utf8(std::slice::from_raw_parts(name, len)).unwrap();
        let h = host_mut(p); let before = h.buffs.len();
        h.buffs.retain(|buff| buff.name() != name); before - h.buffs.len()
    }
    unsafe extern "C" fn set_stat(p: *mut c_void, id: EntityHandleV1, stat: *const StatV1) -> bool {
        host_mut(p).actors[id.id().unwrap() - 1].stack = (*stat).stack; true
    }
    unsafe extern "C" fn origin(p: *const c_void, out: *mut SimOriginV1) -> bool {
        *out = SimOriginV1::default();
        (*out).kind = host(p).sim_kind;
        true
    }
    unsafe extern "C" fn collect_wire(p: *mut c_void, name:*const u8, len:usize,
        caster:usize, pos:*const InputTargetV1, _:u64, _:u64, _:u64) -> bool {
        let key = std::slice::from_raw_parts(name,len);
        if key.starts_with(b"mlbb_fanny_cable_wire_") {
            let state = host_mut(p);
            let body = state.actors[caster-1].pos;
            let dist = distance(body, ((*pos).x as f64, (*pos).y as f64));
            state.observed_wires.push((state.now,dist));
        }
        true
    }
    unsafe extern "C" fn set_pos(p: *mut c_void, id: EntityHandleV1, x: u64, y: u64) -> bool {
        if !host(p).ignore_position_writes {
            host_mut(p).actors[id.id().unwrap() - 1].pos = (x as f64, y as f64);
        }
        true
    }
    unsafe extern "C" fn cooldown(p: *const c_void, _: EntityHandleV1, _: u32, out: *mut CooldownV1) -> bool {
        *out = host(p).cooldown; true
    }
    unsafe extern "C" fn player_valid(_: *const c_void, _: PlayerHandleV1) -> bool { true }
    unsafe extern "C" fn player_champion(_: *const c_void, _: PlayerHandleV1) -> EntityHandleV1 { EntityHandleV1::from_id(1) }
    unsafe extern "C" fn ai_player(_: *const c_void) -> usize { 0 }
    unsafe extern "C" fn ai_valid(p: *const c_void, input: *const InputV1) -> bool {
        !((*input).kind == InputKindV1::Skill2.code()
            && (host(p).reject_cable
                || (*input).target.kind != InputTargetKindV1::Pos.code()))
    }
    unsafe extern "C" fn retreat(p: *mut c_void, out: *mut InputV1) -> bool {
        if let Some(order) = host(p).retreat { *out = order; true } else { false }
    }
    unsafe extern "C" fn retreat_walk(p: *mut c_void, out: *mut InputV1) -> bool {
        if let Some(order) = host(p).retreat_walk { *out = order; true } else { false }
    }
    unsafe extern "C" fn apply_cc(p: *mut c_void, id: usize, cc: *const CcV1) {
        if id == 1 { host_mut(p).cc = Some(*cc); }
    }
    unsafe extern "C" fn damage(p: *mut c_void, _: usize, target: usize, ad: usize, ap: usize, _: u32) {
        host_mut(p).damage.push((target, ad + ap));
    }

    #[test]
    fn a_retreat_during_an_engage_can_redirect_before_landing() {
        // The opponent approaches across the lane during the first pull.
        let mut h = Host::new();
        h.actors[0].pos = (180_000.0, 780_000.0);
        h.actors[0].hp = 750;
        h.actors[1].alive = false;
        h.actors[2].pos = (780_000.0, 180_000.0);
        h.cast_cable(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000, 180_000)));
        let mut redirected = false;
        for now in 2..100 {
            h.now = now;
            if h.advance().is_none() { break; }
            if now < 12 { continue; }
            h.actors[0].hp = 150;
            h.actors[1].alive = true;
            h.actors[1].pos = (165_012.0, 784_239.0);
            let exit = InputV1::move_to(395_012, 784_239);
            h.retreat_walk = Some(exit);
            if let Some(action) = h.ai(Some(exit)) {
                h.cast_cable(action);
                let flight = h.flight().unwrap();
                assert_eq!(flight.target(), None);
                assert_eq!(flight.escape_goal(), Some((395_012.0, 784_239.0)));
                assert_eq!(h.actors[0].stack, 8);
                redirected = true;
                break;
            }
        }
        assert!(redirected, "expected a legal retreat redirect before the first flight ended");
    }

    #[test]
    fn short_retreat_step_uses_a_safe_longer_exit() {
        let mut h = Host::new();
        h.now = 4;
        h.actors[2].alive = false;
        let step = InputV1::move_to(322_000, 64_000);
        let cmd = h.ai(Some(step)).expect("safe wall beyond the short stock waypoint");
        h.cast_cable(cmd);
        let flight = h.flight().expect("accepted route launched");
        assert_eq!(flight.target(), None);
        let start = h.actors[0].pos;
        let threat = h.actors[1].pos;
        let first = h.now;
        while h.now < first + 125 {
            h.now += 1;
            if h.advance().is_none() { break }
        }
        let gain = distance(h.actors[0].pos, threat) - distance(start, threat);
        let walk = fanny_base_stat(3, 0).move_speed * (h.now - first + 1);
        eprintln!("escape start={start:?} end={:?} ticks={} separation_gain={gain:.0} walk_budget={walk}", h.actors[0].pos, h.now - first);
        assert!(gain > walk as f64);
        assert!(h.flight().is_none());
    }

    #[test]
    fn retreat_preserves_walking_when_charge_or_clearance_is_missing() {
        let mut h = Host::new();
        h.now = 4;
        let step = InputV1::move_to(322_000, 64_000);
        h.actors[0].stack = 0;
        assert_eq!(h.ai(Some(step)), None);
        h.actors[0].stack = 10;
        h.actors[2].tower = true;
        h.actors[2].champion = false;
        h.actors[2].pos = (335_000.0, 64_000.0);
        assert_eq!(h.ai(Some(step)), None);
    }

    #[test]
    fn empty_cable_preserves_an_exit_and_never_brakes_at_own_feet() {
        let mut h = Host::new();
        h.actors[0].stack = 0;
        let stock = InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(700_000, 64_000));
        assert_eq!(h.ai(Some(stock)), h.retreat_walk);
        let own = InputV1::move_to(310_000, 64_000);
        h.retreat_walk = Some(own);
        assert_ne!(h.ai(Some(stock)), Some(own));
        assert_eq!(h.ai(Some(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(310_000, 64_000)))), None);
        h.actors[0].stack = 1;
        assert_eq!(h.ai(Some(stock)), None, "first restored charge immediately belongs to the game");
    }

    #[test]
    fn fanny_low_hp_empty_cable_keeps_one_exit_without_locking_the_next_charge() {
        let mut ai = FannyCableAi::default();
        let mut h = Host::new();
        h.actors[0].stack = 0;
        h.actors[0].hp = 270;
        h.actors[0].pos = (236_830.,369_018.);
        h.actors[1].pos = (335_789.,355_607.);
        h.retreat_walk = Some(InputV1::move_to(208_000,368_000));
        let cast = |x,y| Some(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(x,y)));
        h.now = 22131;
        assert_eq!(h.decide(&mut ai, cast(336_070,355_994)), h.retreat_walk);
        h.now = 22136;
        h.actors[0].pos = (231_025.,368_813.);
        h.actors[1].pos = (337_403.,357_831.);
        let order = cast(337_684,358_218);
        let chase = Some(InputV1::move_to(337_403,357_831));
        assert_eq!(h.ai(order), chase);
        assert_eq!(h.decide(&mut ai, order), h.retreat_walk);
        h.now = 22151;
        h.actors[1].pos = (360_000.,357_831.);
        assert_eq!(h.decide(&mut ai, cast(360_000,357_831)), h.retreat_walk);
        h.actors[1].pos = (337_403.,357_831.);
        let mut expired = ai.clone();
        h.now = 22162;
        assert_eq!(h.decide(&mut expired, order), chase);
        h.now = 22152;
        h.actors[0].stack = 1;
        assert_eq!(h.decide(&mut ai, order), None);
        h.now = 22153;
        h.actors[0].stack = 0;
        assert_eq!(h.decide(&mut ai, order), chase);
    }

    #[test]
    fn fanny_opposite_empty_hooks_only_hold_the_approach_during_basic_recovery() {
        let mut h=Host::new();
        h.actors[0].stack=0;
        for e in &mut h.actors {e.hp=600;}
        h.actors[0].pos=(283108.,662397.);
        h.actors[1].pos=(257784.,642671.);
        h.actors[2].pos=(304934.,672133.);
        let mut walk=fanny_walk::Footwork::default();
        let choose=|h:&mut Host,w:&mut fanny_walk::Footwork,t:usize,cooling:bool| {
            let list=h.actors.clone();
            h.sim(|s|w.approach(s,&list,&list[0],&list[t],cooling,||Some(Grid::builtin(GameModeKindV1::Moba))))
        };
        h.now=57905;
        assert_eq!(choose(&mut h,&mut walk,1,true),None);
        h.now=57909;
        h.actors[0].pos=(278992.,659193.);
        h.actors[1].pos=(255463.,644884.);
        assert_eq!(choose(&mut h,&mut walk.clone(),2,true),Some(InputV1::move_to(255463,644884)));
        assert_eq!(choose(&mut h,&mut walk.clone(),2,false),None);
        h.hidden=true;
        assert_eq!(choose(&mut h,&mut walk.clone(),2,true),None);
        h.hidden=false;
        h.actors[2].hp=80;
        assert_eq!(choose(&mut h,&mut walk.clone(),2,true),None);
        h.actors[2].hp=600;
        h.actors[0].hp=125;
        assert_eq!(choose(&mut h,&mut walk.clone(),2,true),None);
        h.actors[0].hp=600;
        h.now=57936;
        assert_eq!(choose(&mut h,&mut walk,2,true),None);
    }

    #[test]
    fn fanny_bank_refresh_during_return_cannot_pull_then_snap_to_base() {
        let mut h=Host::new();
        h.actors[0].pos=(114507.,377124.);
        h.actors[0].hp=680;
        h.actors[0].stack=0;
        let home=Some(InputV1::return_home());
        let s2=|x,y|Some(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(x,y)));
        let camp=s2(366000,790000);
        let mut ai=FannyCableAi::default();
        for tick in [14105,14110,14120,14126,14142,14147,14151,14162,14168,14184,14189,14193,14202,14206,14210] {
            h.now=tick;
            assert_eq!(h.decide(&mut ai,home),None);
            h.now+=1;
            assert_eq!(h.decide(&mut ai,None),None);
            if tick==14126 {
                h.now+=1;
                h.actors[0].stack=1;
                assert_eq!(h.decide(&mut ai.clone(),camp),None);
                h.actors[0].stack=0;
            }
        }
        h.now=14215;
        h.actors[0].hp=686;
        h.actors[0].stack=1;
        assert_eq!(h.decide(&mut ai.clone(),camp),home);
        assert_eq!(h.decide(&mut ai.clone(),s2(220000,360000)),None);
        h.actors[0].pos.0+=100.;
        assert_eq!(h.decide(&mut ai.clone(),camp),None);
        h.actors[0].pos.0-=100.;
        h.actors[0].hp=679;
        assert_eq!(h.decide(&mut ai.clone(),camp),None);
        h.actors[0].hp=686;
        h.actors[1].pos=(112000.,365000.);
        assert_eq!(h.decide(&mut ai.clone(),camp),None);
        h.actors[1].pos=(270000.,64000.);
        h.retreat=camp;
        assert_eq!(h.decide(&mut ai.clone(),camp),None);
        h.retreat=None;
        assert_eq!(h.decide(&mut ai,camp),home);
        h.now=14221;
        assert_eq!(h.decide(&mut ai,s2(336000,790000)),home);
        h.now=14232;
        h.actors[0].pos=(32000.,928000.);
        assert_eq!(h.decide(&mut ai,camp),None);
    }

    #[test]
    fn fanny_second_pursuer_and_small_regeneration_tick_do_not_cancel_a_real_exit() {
        let mut h = Host::new();
        let mut ai=FannyCableAi::default();
        h.actors[0].stack=0;
        h.actors[0].hp=100;
        let cast=|x|Some(InputV1::action(InputKindV1::Skill2,InputTargetV1::pos(x,64_000)));
        assert_eq!(h.decide(&mut ai,cast(270_000)),h.retreat_walk);
        h.now=6;
        h.actors[1].pos=(200_000.,64_000.);
        h.actors[2].pos=(195_000.,64_000.);
        assert_eq!(h.decide(&mut ai,cast(195_000)),h.retreat_walk);
        h.now=11;
        h.actors[0].hp=304;
        assert_eq!(h.decide(&mut ai,cast(200_000)),h.retreat_walk);
        h.now=32;
        assert_eq!(h.decide(&mut ai,cast(200_000)),Some(InputV1::move_to(200_000,64_000)));
        h.actors[0].stack=1;
        assert_eq!(h.decide(&mut ai,cast(200_000)),None);
    }

    #[test]
    fn fanny_recent_exit_checks_target_visibility_hp_retreat_direction_and_scope() {
        let mut ai = FannyCableAi::default();
        let mut h = Host::new();
        h.actors[0].stack = 0;
        let cast = |x| Some(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(x,64_000)));
        assert_eq!(h.decide(&mut ai,cast(270_000)), h.retreat_walk);
        h.now=6;
        h.actors[1].pos = (200_000.,64_000.);
        h.actors[2].pos = (195_000.,64_000.);
        let chase=Some(InputV1::move_to(200_000,64_000));
        assert_eq!(h.decide(&mut ai,cast(195_000)), Some(InputV1::move_to(195_000,64_000)));
        h.hidden=true;
        assert_eq!(h.decide(&mut ai,cast(200_000)), None);
        h.hidden=false;
        h.actors[0].hp=750;
        assert_eq!(h.decide(&mut ai,cast(200_000)),chase);
        h.actors[0].hp=200;
        h.retreat_walk=Some(InputV1::move_to(290_000,64_000));
        assert_eq!(h.decide(&mut ai,cast(200_000)),chase);
        h.retreat_walk=Some(InputV1::move_to(700_000,64_000));
        h.seed+=1;
        assert_eq!(h.decide(&mut ai,cast(200_000)),chase);
    }

    #[test]
    fn fanny_empty_hook_does_not_reverse_a_live_rotation() {
        let mut h=Host::new();
        h.actors[0].stack=0;
        h.actors[0].hp=720;
        h.actors[0].pos=(304300.,169000.);
        h.actors[1].pos=(320369.,75985.);
        h.retreat_walk=None;
        h.retreat=None;
        let mut ai=FannyCableAi::default();
        let route=Some(InputV1::move_to(304000,208000));
        let hook=|x,y|Some(InputV1::action(InputKindV1::Skill2,InputTargetV1::pos(x,y)));
        for (t,y,x1,y1) in [(27090,184081.,321666,76179),(27114,186405.,321352,76131)] {
            h.now=t;
            assert_eq!(h.decide(&mut ai,route),None);
            h.actors[0].pos=(304200.,y);
            h.now=t+13;
            let order=hook(x1,y1);
            assert_eq!(h.decide(&mut ai,order),None);
            h.now=t+21;
            assert_eq!(h.decide(&mut ai,order),Some(InputV1::move_to(320369,75985)));
        }
        h.actors[0].stack=1;
        assert_eq!(h.decide(&mut ai,hook(321352,76131)),None);
    }

    #[test]
    fn fanny_death_removes_spawned_entity_flight_not_player_number() {
        let mut h=Host::new();
        let mut passive=AirSuperiority::default();
        h.sim(|sim|passive.on_spawn(sim,0,1));
        h.cast_cable(InputV1::action(InputKindV1::Skill2,InputTargetV1::pos(780000,64000)));
        assert!(h.flight().is_some());
        h.sim(|sim|passive.on_dead(sim,0));
        assert!(h.flight().is_none());
        assert!(passive.owner.is_none());
        h.sim(|sim|passive.on_dead(sim,0));
    }

    #[test]
    fn fanny_charged_melee_recovery_does_not_start_an_impossible_hook() {
        for charges in [0, 1, 10] {
            for dir in [-1., 1.] {
                let mut h=Host::new();
                h.actors[0].hp=750;
                h.actors[0].stack=charges;
                h.actors[2].monster=true;
                h.actors[2].champion=false;
                h.actors[2].pos=(310000.+dir*9000.,64000.);
                h.cooldown.remaining=29;
                let order=InputV1::action(InputKindV1::Skill2,InputTargetV1::pos(h.actors[2].pos.0 as u64,64000));
                assert_eq!(h.ai(Some(order)), Some(InputV1::action(InputKindV1::Attack,InputTargetV1::target(3))));
                assert_eq!(h.actors[0].stack,charges);
                assert!(h.flight().is_none());
            }
        }
    }

    #[test]
    fn fanny_empty_bank_keeps_a_long_stock_rotation_without_any_enemy() {
        let mut h=Host::new();
        h.actors[0].stack=0;
        h.actors[0].hp=750;
        h.retreat=None;
        let command=InputV1::action(InputKindV1::Skill2,InputTargetV1::pos(496000,752000));
        assert_eq!(h.ai(Some(command)),Some(InputV1::move_to(496000,752000)));
        assert_eq!(follow_order((310000.,64000.),(310000.,64000.)),None);
    }

    #[test]
    fn empty_stock_cable_uses_only_the_intended_visible_enemy() {
        let mut h = Host::new();
        h.actors[0].stack = 0;
        h.actors[0].hp = 750;
        h.actors[2].pos = (330_000., 64_000.);
        let stock = InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(330_000, 64_000));
        assert_eq!(h.ai(Some(stock)), Some(InputV1::action(InputKindV1::Attack, InputTargetV1::target(3))));
        h.hidden = true;
        assert_eq!(h.ai(Some(stock)), None);
    }

    #[test]
    fn fanny_readback_stops_a_successful_write_that_did_not_move_the_actor() {
        let mut h = Host::new();
        h.actors[0].hp = 750;
        h.ignore_position_writes = true;
        let start = h.actors[0].pos;
        h.cast_cable(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000,64_000)));
        assert!(h.flight().is_some());
        for now in 2..24 {
            h.now = now;
            if h.advance().is_none() {
                assert!(h.flight().is_none());
                assert!(!h.sim(|s| has_named_buff(s,1,FLYING)));
                return;
            }
            assert_eq!(h.actors[0].pos, start);
        }
        panic!("rejected pull retained a ghost flight");
    }

    #[test]
    fn fanny_same_tick_update_cannot_double_the_pull() {
        let mut h = Host::new();
        h.actors[0].hp = 750;
        h.cast_cable(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000,64_000)));
        let mut pulls = 0;
        for now in 2..40 {
            h.now = now;
            let Some((from,to)) = h.advance() else {break;};
            if distance(from,to)>0. {pulls+=1;}
            assert_eq!(h.advance(),Some((to,to)));
            assert_eq!(h.actors[0].pos,to);
        }
        assert!(pulls>1);
    }

    #[test]
    fn host_clipping_a_latched_pull_ends_the_chain_at_the_real_body() {
        let mut h = Host::new();
        h.actors[0].hp = 750;
        h.cast_cable(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000, 64_000)));
        for t in 2..24 {
            h.now = t;
            let Some((from, to)) = h.advance() else { panic!("missing test flight"); };
            if distance(from, to) < 4_000.0 { continue; }
            // Repeat the 0.8 host correction: almost the entire last step was rejected.
            h.actors[0].pos = from;
            let charges = h.actors[0].stack;
            h.now += 1;
            assert!(h.advance().is_none(), "must not retry the same clipped step");
            assert!(h.flight().is_none());
            assert_eq!(h.actors[0].pos, from);
            assert_eq!(h.actors[0].stack, charges);
            assert!(!h.sim(|s| has_named_buff(s,1,FLYING)));
            return;
        }
        panic!("test needs a latch");
    }

    #[test]
    fn stock_cable_is_not_replaced_by_a_stationary_move_when_a_preview_rejects_it() {
        let mut h = Host::new();
        let stock = InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(330_000, 64_000));
        h.retreat = Some(stock);
        h.retreat_walk = None;
        assert!(h.cooldown.unlocked && h.cooldown.remaining == 0);
        assert_eq!(h.actors[0].stack, 10);
        assert!(unsafe { ai_valid(&h as *const _ as *const c_void, &stock) });
        let overridden = h.ai(Some(stock));
        eprintln!("MOCK-HOST stock={stock:?} ready=true charges=10 caster={:?} override={overridden:?}", h.actors[0].pos);
        // Without a viable alternate retreat keep the native command.
        // This does not assert the short escape itself has a valid wall route;
        // it pins the later adapter's harmful replacement with Move(here).
        assert_eq!(overridden, None, "preserve the host skill instead of overriding it with a stationary Move");
    }

    #[test]
    fn empty_bank_does_not_advertise_tornado_damage_to_stock_ai() {
        let mut s = StatV1 { stack: 0, attack: 200, ..StatV1::default() };
        assert_eq!(SteelCable.expected_damage(&s), (0, 0));
        s.stack = 1;
        assert_eq!(SteelCable.expected_damage(&s), (218, 0));
    }

    #[test]
    fn steel_cable_exports_v310_combat_evaluation_metadata() {
        // Exercise the same native-effect ABI the host queries. Other AI
        // tests begin after the stock action was chosen, so they cannot catch
        // a cable that accidentally advertises no damage or movement.
        let mut module = StableMod::new(MOD_ID);
        module.scoped().add_native_effect("mlbb_heroes:cable", SteelCable);
        let export = module.into_export_raw();
        let (damage, movement, speed, can_move) = unsafe {
            let effect = (*(*export).native_effects_ptr).effect;
            let table = &*effect.vtable;
            let damage = [40, 200].map(|attack| {
                let stat = StatV1 { attack, stack: 1, ..StatV1::default() };
                let (mut ad, mut ap) = (usize::MAX, usize::MAX);
                table.expected_damage.unwrap()(effect.userdata, &stat, &mut ad, &mut ap);
                (ad, ap)
            });
            let (mut ticks, mut distance) = (0, 0);
            let movement = table.expected_move_distance.unwrap()(
                effect.userdata, &mut ticks, &mut distance,
            ).then_some((ticks, distance));
            let mut speed = 0;
            let speed = table.linear_move_speed.unwrap()(effect.userdata, &mut speed).then_some(speed);
            let can_move = table.can_move.unwrap()(effect.userdata);
            table.destroy.unwrap()(effect.userdata);
            (*export).destroy.unwrap()(export);
            (damage, movement, speed, can_move)
        };
        eprintln!("SteelCable host ABI: damage={damage:?} movement={movement:?} speed={speed:?} can_move={can_move}");
        assert_eq!(damage, [(82, 0), (218, 0)], "retain v3.1.0's automatic Tornado value for stock combat AI");
        assert_eq!(movement, Some((28, 165_000)), "retain v3.1.0's cable movement estimate");
        assert_eq!(speed, Some(5_200));
        assert!(can_move);
    }

    #[test]
    fn low_hp_does_not_override_explicit_attack_skill_ultimate_or_recall() {
        let mut h = Host::new();
        for kind in [InputKindV1::Attack, InputKindV1::Skill, InputKindV1::Ult] {
            assert_eq!(h.ai(Some(InputV1::action(kind, InputTargetV1::target(2)))), None);
        }
        assert_eq!(h.ai(Some(InputV1::return_home())), None);
    }

    #[test]
    fn an_accepted_stock_move_to_an_enemy_starts_an_engage_flight() {
        let mut h = Host::new();
        h.now = 4; // Ordinary grounded movement keeps the existing search cadence.
        h.actors[0].hp = 750;
        let action = h.ai(Some(InputV1::move_to(780_000, 64_000)))
            .expect("a useful initial engage still upgrades the stock Move");
        assert_eq!(action.target, InputTargetV1::pos(780_000, 64_000));
        h.cast_cable(action);
        let flight = h.flight().unwrap();
        assert_eq!(flight.target(), Some(3));
        assert_eq!(flight.travel_goal(), None);
    }

    #[test]
    fn fanny_wire_tracks_confirmed_positions_at_each_pull_and_skips_presim() {
        let mut control = None;
        for kind in [SimOriginKindV1::Unknown, SimOriginKindV1::ClientMatchView,
                     SimOriginKindV1::ClientSpectate, SimOriginKindV1::ClientReplay, SimOriginKindV1::ServerPresim] {
            let mut h=Host::new();
            h.actors[0].hp=750;
            h.sim_kind=kind.code();
            h.cast_cable(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000,64_000)));
            let mut path=Vec::new();
            let mut missing=0;
            let mut moving=0;
            let mut worst=0f64;
            for now in 2..100 {
                h.now=now;
                let Some((a,b))=h.advance() else {break};
                path.push(b);
                if distance(a,b)>0. {
                    moving+=1;
                    let first=h.observed_wires.iter().filter(|w| w.0==now).map(|w| w.1).reduce(f64::min);
                    if let Some(d)=first {worst=worst.max(d);} else {missing+=1;}
                }
            }
            eprintln!("WIRERUN {kind:?} moved={moving} no_wire={missing} max_to_first_segment={worst:.1} total_segments={}",h.observed_wires.len());
            assert!(moving>5);
            if let Some(ref original)=control {assert_eq!(original,&path);} else { control=Some(path); }
            if kind==SimOriginKindV1::ServerPresim {
                assert!(h.observed_wires.is_empty());
            } else {
                assert!(worst<=8001.);
                // A hook within 12k at the tail can be drawn without a wire.
                assert!(missing<=2);
            }
        }
    }

    #[test]
    fn position_only_host_keeps_two_and_three_cable_engages_airborne() {
        for required_casts in [2, 3] {
            let mut h = Host::new();
            h.actors[0].hp = 750;
            h.actors[0].pos = (180_000.0, 780_000.0);
            h.actors[1].alive = false;
            h.actors[2].pos = (780_000.0, 180_000.0);
            h.retreat = None;
            h.retreat_walk = None;
            let mut queued: Option<(usize, InputV1)> = None;
            let mut casts = 0;
            let mut headings = Vec::new();
            let mut fire_ticks = Vec::new();
            let mut turn_ticks = Vec::new();
            for now in 0..120 {
                h.now = now;
                h.cooldown.remaining = h.cooldown.remaining.saturating_sub(1);
                if let Some((_, action)) = queued.take().filter(|(when, _)| *when == now) {
                    let before = h.actors[0].stack;
                    h.cast_cable(action);
                    assert_eq!(h.actors[0].stack, before - 1, "an accepted cast must fire exactly one cable");
                    casts += 1;
                    fire_ticks.push(now);
                    assert_eq!(h.flight().unwrap().target(), Some(3));
                }
                if let Some((from, to)) = h.advance() {
                    let length = distance(from, to);
                    if length > 1.0 {
                        let heading = ((to.0 - from.0) / length, (to.1 - from.1) / length);
                        if headings.last().is_none_or(|last| distance(*last, heading) > 0.001) {
                            headings.push(heading);
                            turn_ticks.push(now);
                        }
                    }
                } else if casts > 0 {
                    panic!("landed before {required_casts} latches; casts={casts}, headings={headings:?}, fire_ticks={fire_ticks:?}");
                }
                if casts == required_casts && headings.len() == required_casts {
                    assert_eq!(h.actors[0].stack, 10 - required_casts);
                    assert!(h.flight().is_some());
                    assert!(fire_ticks.windows(2).all(|pair| pair[1] - pair[0] >= 6));
                    break;
                }
                if casts < required_casts && queued.is_none() {
                    let action = if casts == 0 {
                        // A stock positional attack uses the combat route
                        // gate; initial movement has its separate test above.
                        let stock = InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000, 180_000));
                        Some(h.ai(Some(stock)).unwrap_or(stock))
                    } else {
                        h.ai(Some(InputV1::move_to(780_000, 180_000)))
                    };
                    if let Some(action) = action {
                        assert_eq!(action.kind, InputKindV1::Skill2.code());
                        assert_eq!(action.target, InputTargetV1::pos(780_000, 180_000));
                        // Model the data action's one-tick effect delay and
                        // six-tick cooldown, using the real AI and effect.
                        queued = Some((now + 1, action));
                        h.cooldown.remaining = 6;
                    }
                }
            }
            let mut landed = None;
            let mut now = h.now;
            for _ in 0..130 {
                now += 1;
                h.now = now;
                if h.advance().is_none() { landed = Some(now); break; }
            }
            eprintln!("CHAIN {casts}: fires={fire_ticks:?} pulls={turn_ticks:?} landed={landed:?}");
            assert!(landed.is_some());
            assert_eq!(casts, required_casts, "the real AI must offer the legal recasts");
            assert_eq!(headings.len(), required_casts, "each cable must produce its distinct pull before landing");
        }
    }

    #[test]
    fn ordinary_walking_resumes_immediately_after_a_positional_cable_lands() {
        let mut h = Host::new();
        h.actors[0].hp = 750;
        h.retreat = None;
        h.retreat_walk = None;
        let stock = InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000, 64_000));
        let action = h.ai(Some(stock)).unwrap_or(stock);
        h.cast_cable(action);
        let mut landed = false;
        for now in 2..130 {
            h.now = now;
            if h.advance().is_none() {
                landed = true;
                break;
            }
        }
        assert!(landed);
        assert!(h.flight().is_none());
        let start = h.actors[0].pos;
        let walk = InputV1::move_to(world_u64(start.0 + 10_000.0), world_u64(start.1));
        assert_eq!(h.ai(Some(walk)), None, "a short level-three ground walk remains the stock move");
        h.actors[0].pos.0 += 1_000.0;
        h.now += 1;
        assert!(h.advance().is_none());
        assert_eq!(h.actors[0].pos, (start.0 + 1_000.0, start.1), "an ended flight cannot snap walking back");
    }

    #[test]
    fn stock_positional_engage_is_preserved_when_the_host_rejects_target_inputs() {
        let mut h = Host::new();
        h.actors[0].hp = 750;
        let stock = InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000, 64_000));
        assert_eq!(h.ai(Some(stock)), None, "a legal positional stock cast stays intact");
        h.cast_cable(stock);
        assert_eq!(h.flight().unwrap().target(), Some(3));
        assert_eq!(h.actors[0].stack, 9);
    }

    #[test]
    fn tornado_contact_during_a_cable_keeps_the_flight_and_existing_charge_refund() {
        let mut h = Host::new();
        h.now = 0;
        h.actors[0].hp = 750;
        h.cast_cable(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000, 64_000)));
        assert_eq!(h.actors[0].stack, 9);
        let mut passive = AirSuperiority::default();
        for now in 1..30 {
            h.now = now;
            h.sim(|sim| passive.on_update(sim, 0, 0, 1));
            if h.damage.iter().any(|(target, amount)| *target == 2 && *amount > 0) {
                assert!(h.flight().is_some(), "the automatic Tornado hit must not cancel the cable");
                assert_eq!(h.actors[0].stack, 10, "the existing champion-hit refund is preserved");
                return;
            }
        }
        panic!("the production flight passive did not hit the nearby champion");
    }

    #[test]
    fn cut_throat_ends_its_old_flight_and_permits_a_fresh_cable_exit() {
        let mut h = Host::new();
        h.actors[0].hp = 750;
        h.cast_cable(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(780_000, 64_000)));
        assert!(h.flight().is_some());
        h.actors[1].pos = (350_000.0, 64_000.0);
        h.actors[2].pos = (340_000.0, 64_000.0);
        h.sim(|sim| CutThroat.apply(sim, 0, 1, InputTargetV1::target(3)));
        assert!(h.flight().is_none());
        let movement = h.cc.take().expect("Cut Throat owns the movement until its dash finishes");
        assert_eq!(movement.kind, CcKindV1::ForceMove.code());
        h.actors[0].pos.0 += movement.dx as f64;
        h.actors[0].pos.1 += movement.dy as f64;
        h.now += movement.tick as usize;
        h.sim(|sim| CutThroatHit.apply(sim, 0, 1, InputTargetV1::target(3)));
        assert!(!h.damage.is_empty());
        let before = h.actors[0].stack;
        h.actors[0].hp = 200;
        h.cast_cable(InputV1::action(InputKindV1::Skill2, InputTargetV1::pos(180_000, 64_000)));
        let exit = h.flight().expect("a remaining charge can start the safe exit after the ultimate");
        assert_eq!(exit.target(), None);
        assert_eq!(exit.travel_goal(), Some((180_000.0, 64_000.0)));
        assert_eq!(h.actors[0].stack, before - 1);
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aldous_soul_steal_caps_at_one_thousand_stacks() {
        assert_eq!(capped_aldous_stacks(0, 400), 400);
        assert_eq!(capped_aldous_stacks(900, 100), 1000);
        assert_eq!(capped_aldous_stacks(1000, 12), 1000);
        assert_eq!(capped_aldous_stacks(usize::MAX, 1), 1000);
    }

    #[test]
    fn aldous_max_stack_s1_clears_the_level15_squishy_benchmark() {
        let level15_attack = 65 + 4 * 14;
        let damage = aldous_s1_primary_damage(15, level15_attack, 1000);
        assert_eq!(aldous_s1_primary_damage(15, level15_attack, 500), 1512);
        assert_eq!(damage, 2762);
        // Conservative level-15 Fanny benchmark: 2,092 HP and 28 defense.
        // With the standard 100/(100+DEF) mitigation relation, this requires 2,678 raw damage.
        let required_raw = (2092 * (100 + 28) + 99) / 100;
        assert!(damage >= required_raw);
        // The same hit remains below the corresponding level-15 Aldous tank threshold.
        let tank_raw = (2190 * (100 + 35) + 99) / 100;
        assert!(damage < tank_raw);
    }

    #[test]
    fn parses_the_collision_grid() {
        let grid = parse_int_grid("[[0, 1], [2, 0]]").expect("valid grid");
        assert_eq!(grid.cells, vec![vec![0, 1], vec![2, 0]]);
        assert_eq!(grid.wall_count(), 2);
        assert!(parse_int_grid("[[0, bad]]").is_none());
    }

    #[test]
    fn cable_ray_stops_before_the_first_wall() {
        let grid = Grid::from_rows(&[
            "........", "........", "...#....", "...#....", "...#....", "...#....", "........",
        ]);
        let origin = (1.5 * CELL, 3.5 * CELL);
        let east = wall_hits(&grid, origin, 60_000.0)
            .into_iter()
            .find(|hit| hit.x > origin.0 && (hit.y - origin.1).abs() < 1_000.0)
            .expect("east wall");
        assert!(east.x < 3.0 * CELL && east.x > 3.0 * CELL - 2_500.0);
        assert!(east.distance < 60_000.0);
        assert!(!grid.is_wall(east.x, east.y));
    }

    #[test]
    fn cable_movement_uses_the_stock_waypoint_and_preserves_other_orders() {
        let move_order = InputV1::move_to(120_000, 380_000);
        assert_eq!(stock_move_goal(move_order), Some((120_000.0, 380_000.0)));
        assert_eq!(stock_move_goal(InputV1::return_home()), None);
        for action in [InputKindV1::Attack, InputKindV1::Skill, InputKindV1::Skill2, InputKindV1::Ult] {
            assert_eq!(stock_move_goal(InputV1::action(action, InputTargetV1::target(7))), None);
        }
    }

    #[test]
    fn cable_aim_does_not_pick_a_target_nearby_or_retarget_a_chain() {
        let caster = UnitSnap {
            id: 1,
            pos: (40_000.0, 50_000.0),
            team: 1,
            alive: true,
            targetable: true,
            champion: true,
            tower: false,
            monster: false,
            radius: 10_000.0,
            hp: 750,
            max_hp: 750,
            stack: 10,
        };
        let mut target = caster.clone();
        target.id = 2;
        target.team = 2;
        target.pos = (102_500.0, 50_000.0);
        let mut closer = target.clone();
        closer.id = 3;
        closer.pos.0 = 100_000.0;
        let all = [target, closer];
        let selected = |goal, prior, hidden| {
            cable_goal_target(&all, &caster, goal, prior, |unit| unit.id != hidden)
                .map(|unit| unit.id)
        };
        assert_eq!(selected((100_000.0, 50_000.0), None, 0), Some(3));
        assert_eq!(selected((100_000.0, 50_000.0), Some(2), 0), Some(2));
        assert_eq!(selected((100_000.0, 50_000.0), Some(2), 2), None);
        assert_eq!(selected((100_000.0, 60_000.0), None, 0), None);
    }

    #[test]
    fn path_check_rejects_crossing_a_wall() {
        let grid = Grid::from_rows(&["....", "..#.", "....", "...."]);
        assert!(!path_is_clear(
            &grid,
            (16_000.0, 48_000.0),
            (112_000.0, 48_000.0)
        ));
        assert!(path_is_clear(
            &grid,
            (16_000.0, 16_000.0),
            (48_000.0, 16_000.0)
        ));
    }

    // -----------------------------------------------------------------------
    // Sim-scoped state keys
    //
    // The game can run two simulations of one match at once with identical
    // entity ids. Global state keyed by bare entity id is shared between them
    // and the two sims corrupt each other. These tests pin the hazard and the
    // fix. See the comment above `SimScope`.
    // -----------------------------------------------------------------------

    fn scope(match_id: u64) -> SimScope {
        SimScope { kind: 1, match_id, replay_id: 7, set_index: 2, seed: 4242 }
    }

    fn key(copy: u64) -> EntityKey {
        EntityKey { scope: scope(592), entity_id: 4, copy }
    }

    /// Documents the hazard: two pre-sims of one match derive to the SAME
    /// scope. This is why a derived key alone is not enough.
    #[test]
    fn two_pre_sims_of_one_match_derive_to_the_same_scope() {
        assert_eq!(
            scope(592),
            scope(592),
            "identical fixture => identical derived scope"
        );
    }

    /// The fix: the assigned copy serial is what tells them apart.
    #[test]
    fn assigned_copy_serial_separates_otherwise_identical_sims() {
        assert_ne!(key(0), key(1), "same scope, same entity, different copy");
    }

    /// And that difference is what keeps their state from colliding.
    #[test]
    fn separate_copies_hold_separate_state() {
        let mut map: HashMap<EntityKey, usize> = HashMap::new();
        map.insert(key(0), 111);
        map.insert(key(1), 222);
        assert_eq!(map.get(&key(0)).copied(), Some(111));
        assert_eq!(map.get(&key(1)).copied(), Some(222));
        assert_eq!(map.len(), 2);
    }

    /// Aldous's stack counter is keyed per simulation copy, so a stack gained
    /// in one sim is invisible to the other.
    #[test]
    fn aldous_stacks_are_isolated_per_simulation_copy() {
        let (copy_a, copy_b) = (key(900), key(901));
        {
            let mut map = ALDOUS_STACKS.lock().unwrap_or_else(|p| p.into_inner());
            let entry = map.entry(copy_a).or_insert(0);
            *entry = capped_aldous_stacks(*entry, 30);
            // The other sim never gained anything.
            assert_eq!(map.get(&copy_b).copied().unwrap_or(0), 0);
            assert_eq!(map.get(&copy_a).copied(), Some(30));
        }
        // clean up so this test cannot influence another
        ALDOUS_STACKS.lock().unwrap_or_else(|p| p.into_inner()).remove(&copy_a);
    }

    /// The tag buff parses back to the serial it was written with.
    #[test]
    fn sim_copy_tag_round_trips() {
        let name = format!("{SIM_COPY_PREFIX}{}", 41);
        assert_eq!(name.strip_prefix(SIM_COPY_PREFIX).unwrap(), "41");
        assert_eq!(name.strip_prefix(SIM_COPY_PREFIX).and_then(|r| r.parse::<u64>().ok()), Some(41));
        // An unrelated buff must not be mistaken for a tag.
        let other = "mlbb_aldous_p_shield".to_string();
        assert!(other.strip_prefix(SIM_COPY_PREFIX).is_none());
    }

    /// Serials are unique per assignment, which is what makes them usable as
    /// a discriminator across interleaved simulations.
    #[test]
    fn sim_copy_serials_are_unique() {
        // Both values must come from assign_sim_copy(). Comparing it against a
        // raw NEXT_SIM_COPY.fetch_add used to pass even when the function
        // returned a constant — which is exactly the regression this guards.
        let a = assign_sim_copy();
        let b = assign_sim_copy();
        let c = assign_sim_copy();
        assert_ne!(a, b, "two assignments must not collide");
        assert_ne!(b, c, "two assignments must not collide");
        assert_ne!(a, c, "two assignments must not collide");
    }
}

use crate::domain::DomainOps as _;

use crate::duel_contacts::Scoped as _;
