//! Visual poses are buffs on the same entity as the transparent draft carrier.
use super::*;

pub(super) const HIT_TICKS: usize = 16;

const SLOTS: [SkillSlotV1; 4] = [
    SkillSlotV1::Attack,
    SkillSlotV1::Skill,
    SkillSlotV1::Skill2,
    SkillSlotV1::Ult,
];

fn action(form: Form, cast: Cast) -> (&'static str, usize, usize) {
    match (form, cast) {
        (Form::Human, Cast::Basic) => ("h_basic", 7, 23),
        (Form::Wolf, Cast::Basic) => ("w_basic", 7, 22),
        (Form::Human, Cast::Skill) => ("h_skill", 6, 24),
        (Form::Wolf, Cast::Skill) => ("w_skill", 6, 23),
        (Form::Human, Cast::Skill2) => ("h_skill2", 5, 20),
        (Form::Wolf, Cast::Skill2) => ("w_skill2", 5, 20),
        (Form::Human, Cast::Switch) => ("entry", 5, 24),
        (Form::Wolf, Cast::Switch) => ("exit", 5, 24),
        _ => unreachable!("only native cast slots have a body action"),
    }
}

struct Pose {
    tag: &'static str,
    start: usize,
    end: usize,
    release: bool,
}

#[derive(Default)]
pub(super) struct Body {
    previous: Option<Point>,
    left: bool,
    name: Option<String>,
    action: Option<Pose>,
    clocks: Option<[usize; 4]>,
    hurt_until: usize,
}

impl Body {
    pub fn spawn(&mut self, from: Point, left: bool) {
        self.previous = Some(from);
        self.left = left;
    }
    pub fn hurt(&mut self, now: usize) {
        self.hurt_until = now + HIT_TICKS;
    }

    fn draw(&mut self, sim: &mut StableSim<'_>, owner: usize, tag: &str, release: bool) {
        let next = format!(
            "{ID}_body_{tag}{}{}",
            if release { "_release" } else { "" },
            if self.left { "_left" } else { "" }
        );
        if self.name.as_ref() == Some(&next)
            && sim.get_entity(owner).is_some_and(|e| has_buff(&e, &next))
        {
            return;
        }
        if let Some(old) = self.name.replace(next.clone()) {
            sim.entity_remove_buff(owner, &old);
        } else {
            // Serialized replay state can contain a pose before this instance has observed a tick.
            let old = sim
                .get_entity(owner)
                .map(|e| {
                    (0..e.buff_count())
                        .filter_map(|i| e.buff_at(i))
                        .filter(|b| b.name().starts_with("mlbb_roger_body_"))
                        .map(|b| b.name().to_owned())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            for name in old {
                sim.entity_remove_buff(owner, &name);
            }
        }
        sim.add_buff(owner, &BuffV1::named(&next));
        trace(sim, owner, format_args!("pose={next}"));
    }

    pub fn release(
        &mut self,
        sim: &mut StableSim<'_>,
        owner: usize,
        form: Form,
        cast: Cast,
        direction: Option<Point>,
    ) {
        let (tag, windup, duration) = action(form, cast);
        let now = sim.tick();
        let old_left = self.left;
        if let Some(aim) = direction.filter(|aim| aim.0.abs() > 0.03) {
            self.left = aim.0 < 0.;
        }
        let already_playing = self.action.as_ref().is_some_and(|a| {
            a.tag == tag
                && now.saturating_sub(a.start).abs_diff(windup) <= 3
                && self.left == old_left
        });
        if !already_playing {
            self.action = Some(Pose {
                tag,
                start: now.saturating_sub(windup),
                end: now + duration - windup,
                release: true,
            });
            self.draw(sim, owner, tag, true);
        }
    }

    pub fn update(&mut self, sim: &mut StableSim<'_>, owner: usize, form: Form) {
        let Some(entity) = sim.get_entity(owner) else {
            return;
        };
        let now = sim.tick();
        let at = point(&entity);
        let clocks = SLOTS.map(|slot| entity.cooldown(slot).map_or(0, |s| s.remaining));
        let previous_clocks = self.clocks.replace(clocks);
        let movement = self
            .previous
            .replace(at)
            .map_or((0., 0.), |old| (at.0 - old.0, at.1 - old.1));
        if self.action.as_ref().is_some_and(|a| a.end <= now) {
            self.action = None;
        }
        if let Some(previous) = previous_clocks {
            if let Some(index) = (0..SLOTS.len())
                .rev()
                .find(|&i| clocks[i] > previous[i] && clocks[i] > 4)
            {
                let (tag, _, duration) = action(
                    form,
                    [Cast::Basic, Cast::Skill, Cast::Skill2, Cast::Switch][index],
                );
                if !self.action.as_ref().is_some_and(|a| a.tag == tag) {
                    self.action = Some(Pose {
                        tag,
                        start: now,
                        end: now + duration,
                        release: false,
                    });
                }
            }
        }
        if let Some(action) = &self.action {
            self.draw(sim, owner, action.tag, action.release);
            return;
        }
        if movement.0.abs() > 100. {
            self.left = movement.0 < 0.;
        }
        let motion = if now < self.hurt_until {
            "hit"
        } else if movement.0.hypot(movement.1) > 100. {
            "run"
        } else {
            "idle"
        };
        self.draw(sim, owner, &format!("{}_{motion}", form.tag()), false);
    }

    pub fn defeat(&mut self, sim: &mut StableSim<'_>, owner: usize, form: Form) {
        if let Some(name) = self.name.take() {
            sim.entity_remove_buff(owner, &name);
        }
        if let Some(at) = sim.get_entity(owner).map(|e| point(&e)).or(self.previous) {
            let direction = if self.left { "left" } else { "right" };
            let effect = format!("{ID}_defeat_{}_{direction}", form.tag());
            view(sim, owner, &effect, position(at));
            trace(sim, owner, format_args!("defeat={effect} at={at:?}"));
        }
    }
}
