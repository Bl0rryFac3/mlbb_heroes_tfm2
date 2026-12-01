use super::{skills, warmonger, EntityKey};
use mod_api_stable::{BuffV1, CcKindV1, SimOriginKindV1, StableSim};

const MIN_STEP: u64 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Facing {
    Left,
    #[default]
    Right,
}

impl Facing {
    fn buff(self) -> &'static str {
        match self {
            Self::Left => "mlbb_argus_walk_left",
            Self::Right => "mlbb_argus_walk_right",
        }
    }
}

#[derive(Default)]
pub(super) struct Visual {
    previous: Option<(u64, u64)>,
    facing: Facing,
    displayed: Option<Facing>,
}

impl Visual {
    fn sample(&mut self, at: (u64, u64), posing: bool) -> Option<Facing> {
        let (x, y) = self.previous.replace(at)?;
        let dx = x.abs_diff(at.0);
        let dy = y.abs_diff(at.1);
        if dx > MIN_STEP {
            self.facing = if at.0 < x {
                Facing::Left
            } else {
                Facing::Right
            };
        }
        (!posing && dx.max(dy) > MIN_STEP).then_some(self.facing)
    }

    pub(super) fn update(&mut self, sim: &mut StableSim<'_>, key: EntityKey, owner: usize) {
        if sim
            .sim_origin()
            .is_some_and(|origin| origin.kind == SimOriginKindV1::ServerPresim.code())
        {
            return;
        }
        let Some(actor) = sim.get_entity(owner).filter(|actor| actor.is_alive()) else {
            self.clear(sim, owner);
            return;
        };
        let posing = skills::busy(key)
            || warmonger::busy(key)
            || (0..actor.cc_count())
                .filter_map(|i| actor.cc_at(i))
                .any(|cc| {
                    cc.tick > 0
                        && matches!(
                            CcKindV1::from_code(cc.kind),
                            Some(
                                CcKindV1::Animation
                                    | CcKindV1::Stun
                                    | CcKindV1::Airborne
                                    | CcKindV1::ForceMove
                                    | CcKindV1::Bind
                            )
                        )
                });
        let next = self.sample(actor.pos(), posing);
        if next == self.displayed {
            return;
        }
        self.clear(sim, owner);
        if let Some(facing) = next {
            sim.add_buff(owner, &BuffV1::named(facing.buff()));
        }
        self.displayed = next;
    }

    pub(super) fn clear(&mut self, sim: &mut StableSim<'_>, owner: usize) {
        if let Some(facing) = self.displayed.take() {
            sim.entity_remove_buff(owner, facing.buff());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Facing, Visual};

    #[test]
    fn walk_follows_horizontal_travel_and_yields_to_other_poses() {
        let mut visual = Visual::default();
        assert_eq!(visual.sample((1_000, 1_000), false), None);
        assert_eq!(visual.sample((800, 1_020), false), Some(Facing::Left));
        assert_eq!(visual.sample((800, 1_300), false), Some(Facing::Left));
        assert_eq!(visual.sample((800, 1_300), false), None);
        assert_eq!(visual.sample((1_200, 1_300), true), None);
        assert_eq!(visual.sample((1_500, 1_300), false), Some(Facing::Right));
    }
}
