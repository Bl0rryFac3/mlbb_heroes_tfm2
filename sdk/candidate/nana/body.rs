//! Cosmetic body selection. Every pose is attached to the original Nana entity.
use super::*;

type Pos = (u64, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Motion {
    Idle,
    Run,
    Hit,
    Attack,
    Skill,
    Skill2,
    Ult,
    MolinaIdle,
    MolinaRun,
}

impl Motion {
    fn tag(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Run => "run",
            Self::Hit => "hit",
            Self::Attack => "attack",
            Self::Skill => "skill",
            Self::Skill2 => "skill2",
            Self::Ult => "ult",
            Self::MolinaIdle | Self::MolinaRun => unreachable!("Molina has separate bindings"),
        }
    }

    fn cast_timing(self) -> (usize, usize) {
        match self {
            Self::Attack => (8, 26),
            Self::Skill => (12, 26),
            Self::Skill2 => (18, 27),
            Self::Ult => (12, 27),
            _ => unreachable!("only casts have a release tick"),
        }
    }
}

const CASTS: [(SkillSlotV1, Motion); 4] = [
    (SkillSlotV1::Attack, Motion::Attack),
    (SkillSlotV1::Skill, Motion::Skill),
    (SkillSlotV1::Skill2, Motion::Skill2),
    (SkillSlotV1::Ult, Motion::Ult),
];

#[derive(Clone, Copy)]
pub(super) struct Cue {
    pub motion: Motion,
    pub left: Option<bool>,
    pub tick: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pose {
    motion: Motion,
    left: bool,
    release: bool,
}

impl Pose {
    fn name(self) -> String {
        match self.motion {
            Motion::MolinaIdle => GIFT_IDLE.into(),
            Motion::MolinaRun if self.left => GIFT_LEFT.into(),
            Motion::MolinaRun => GIFT_RIGHT.into(),
            motion => format!(
                "mlbb_nana_body_{}{}{}",
                motion.tag(),
                if self.release { "_release" } else { "" },
                if self.left { "_left" } else { "" }
            ),
        }
    }
}

#[derive(Clone, Copy)]
struct Cast {
    motion: Motion,
    start: usize,
    end: usize,
    release: bool,
}

#[derive(Default)]
pub(super) struct Body {
    previous: Option<Pos>,
    left: bool,
    drawn: Option<Pose>,
    cast: Option<Cast>,
    hurt_until: usize,
    clocks: Option<[usize; 4]>,
    last_update: Option<usize>,
}

impl Body {
    pub(super) fn spawn(&mut self, sim: &mut StableSim<'_>, owner: usize, at: Pos, left: bool) {
        *self = Self {
            previous: Some(at),
            left,
            ..Self::default()
        };
        self.draw(sim, owner, Motion::Idle, false);
    }

    pub(super) fn entered_gift(&mut self, sim: &mut StableSim<'_>, owner: usize) {
        self.cast = None;
        self.clocks = None;
        self.hurt_until = 0;
        self.draw(sim, owner, Motion::MolinaIdle, false);
    }

    pub(super) fn hit(&mut self, now: usize) {
        self.hurt_until = now + 10;
    }

    pub(super) fn clear(&mut self, sim: &mut StableSim<'_>, owner: usize) {
        if let Some(old) = self.drawn.take() {
            sim.entity_remove_buff(owner, &old.name());
        }
    }

    fn draw(&mut self, sim: &mut StableSim<'_>, owner: usize, motion: Motion, release: bool) {
        let pose = Pose {
            motion,
            left: self.left && motion != Motion::MolinaIdle,
            release,
        };
        if self.drawn == Some(pose) {
            let name = pose.name();
            if sim.get_entity(owner).is_some_and(|e| has_buff(&e, &name)) {
                return;
            }
        }

        // A replay can start with a serialized pose before its native state has
        // observed any frames. Clear any previous Nana body before installing one.
        if self.drawn.is_none() {
            let stale: Vec<_> = sim
                .get_entity(owner)
                .into_iter()
                .flat_map(|e| {
                    (0..e.buff_count())
                        .filter_map(|i| e.buff_at(i))
                        .filter_map(|buff| {
                            let name = buff.name();
                            (name.starts_with("mlbb_nana_body_")
                                || [GIFT_IDLE, GIFT_LEFT, GIFT_RIGHT].contains(&name))
                            .then(|| name.to_owned())
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
            for name in stale {
                sim.entity_remove_buff(owner, &name);
            }
        }
        self.clear(sim, owner);
        let name = pose.name();
        sim.add_buff(owner, &BuffV1::named(&name));
        self.drawn = Some(pose);
        trace(sim, format_args!("body owner={owner} pose={name}"));
    }

    pub(super) fn update(
        &mut self,
        sim: &mut StableSim<'_>,
        owner: usize,
        at: Pos,
        molina: bool,
        cue: Option<Cue>,
    ) {
        let now = sim.tick();
        if self.last_update == Some(now) && cue.is_none() {
            return;
        }
        self.last_update = Some(now);
        let moved = self.previous.is_some_and(|old| {
            if at.0.abs_diff(old.0) > 100 {
                self.left = at.0 < old.0;
            }
            at.0.abs_diff(old.0).max(at.1.abs_diff(old.1)) > 100
        });
        self.previous = Some(at);
        if molina {
            let motion = if moved {
                Motion::MolinaRun
            } else {
                Motion::MolinaIdle
            };
            self.draw(sim, owner, motion, false);
            return;
        }
        let clocks = sim.get_entity(owner).map(|entity| {
            CASTS.map(|(slot, _)| entity.cooldown(slot).map_or(0, |cd| cd.remaining))
        });
        let previous_clocks = std::mem::replace(&mut self.clocks, clocks);

        if self.cast.is_some_and(|cast| cast.end <= now) {
            self.cast = None;
        }
        if let Some(cue) = cue.filter(|cue| now.saturating_sub(cue.tick) <= 3) {
            let (windup, duration) = cue.motion.cast_timing();
            let facing_changed = cue.left.is_some_and(|left| left != self.left);
            if let Some(left) = cue.left {
                self.left = left;
            }
            if facing_changed
                || !self.cast.is_some_and(|cast| {
                    cast.motion == cue.motion
                        && now.saturating_sub(cast.start).abs_diff(windup) <= 3
                })
            {
                self.cast = Some(Cast {
                    motion: cue.motion,
                    start: now,
                    end: now + duration - windup,
                    release: true,
                });
            }
        } else if let Some((old, new)) = previous_clocks.zip(clocks) {
            if let Some(i) = (0..CASTS.len())
                .rev()
                .find(|&i| new[i] > old[i] && new[i] > 4)
            {
                let motion = CASTS[i].1;
                let (_, duration) = motion.cast_timing();
                self.cast = Some(Cast {
                    motion,
                    start: now,
                    end: now + duration,
                    release: false,
                });
            }
        }

        let (motion, release) = if let Some(cast) = self.cast {
            (cast.motion, cast.release)
        } else if now < self.hurt_until {
            (Motion::Hit, false)
        } else if moved {
            (Motion::Run, false)
        } else {
            (Motion::Idle, false)
        };
        self.draw(sim, owner, motion, release);
    }
}
