use super::*;
pub struct Protect;
impl StablePlayerAi for Protect {
    fn clone_box(&self) -> Box<dyn StablePlayerAi> {
        Box::new(Self)
    }
    fn id(&self) -> String {
        "yin_target_eligibility".into()
    }
    fn priority(&self) -> i32 {
        51000
    }
    fn think(&mut self, c: &mut StableAiContext<'_>, base: Option<InputV1>) -> Option<InputV1> {
        let order = base?;
        if order.target.kind != InputTargetKindV1::Target.code() {
            return None;
        }
        let p = c.player_id();
        let (_me, here, mut choices) = {
            let s = c.sim()?;
            let unit = s.get_player(p)?.champion()?;
            if !crate::domain::inside(&s, unit.id())
                && !crate::domain::inside(&s, order.target.target_id)
            {
                return None;
            }
            let me = unit.id();
            let t = order.target.target_id;
            if crate::domain::allow(&s, me, t, "order") {
                return None;
            }
            let (x, y) = unit.pos();
            let mut v = Vec::new();
            // A denied basic can select a visible legal champion. Never aim a
            // denied ally skill or ultimate at an arbitrary substitute.
            if order.kind == InputKindV1::Attack.code() {
                for j in 0..s.champion_count() {
                    let id = s.champion_id_at(j);
                    let Some(e) = s.get_entity(id) else { continue };
                    if !e.is_alive()
                        || e.team() == unit.team()
                        || !e.is_targetable()
                        || !s.is_visible(unit.team(), id)
                        || !crate::domain::allow(&s, me, id, "alternative")
                    {
                        continue;
                    }
                    let (a, b) = e.pos();
                    v.push((x.abs_diff(a).pow(2) + y.abs_diff(b).pow(2), id));
                }
            }
            (me, (x, y), v)
        };
        choices.sort_unstable();
        let replacement = choices
            .into_iter()
            .map(|(_, id)| InputV1::action(InputKindV1::Attack, InputTargetV1::target(id)))
            .chain([InputV1::move_to(here.0, here.1)])
            .find(|u| c.is_valid_input(u));
        replacement
    }
}
