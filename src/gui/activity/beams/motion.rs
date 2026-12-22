//! Presentation only. Identity is the scheduled work item, so a retry can
//! change colour without disturbing its neighbours or restarting their motion.
use super::*;

pub(super) fn ease(v: f32) -> f32 {
    let v = v.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

#[derive(Hash, PartialEq, Eq, Copy, Clone)]
enum Key {
    Leader,
    Task(usize),
    Event(u64),
    Result,
}
impl Key {
    fn for_node(n: &Node<'_>) -> Self {
        match n.kind {
            Kind::Leader => Self::Leader,
            Kind::Output => Self::Result,
            _ => n.number().map_or_else(
                || Self::Event(n.step.expect("non-terminal node").id),
                Self::Task,
            ),
        }
    }
}

#[derive(Default, Copy, Clone)]
pub(super) struct Effect {
    pub power: f32,
    pub angle: f32,
    pub age: f32,
    pub fade: f32,
    pub arrival: f32,
}

struct Track {
    state: Status,
    target: Color32,
    from: Color32,
    tint: Color32,
    old_power: f32,
    effect: Effect,
    visible: bool,
}

#[derive(Default)]
pub(super) struct Transitions {
    born: Option<Instant>,
    tracks: HashMap<Key, Track>,
}

impl Transitions {
    pub(super) fn update(
        &mut self,
        born: Instant,
        graph: &mut Map<'_>,
        dt: f32,
        animate: bool,
    ) -> bool {
        let switched = self.born.replace(born) != Some(born);
        if switched {
            self.tracks.clear();
        }
        let mut changing = false;
        for track in self.tracks.values_mut() {
            track.visible = false;
        }
        for (i, n) in graph.nodes.iter_mut().enumerate() {
            let key = Key::for_node(n);
            let active = n.status == Status::Running;
            let target = if active { 1. } else { 0. };
            let track = self.tracks.entry(key).or_insert_with(|| Track {
                state: n.status,
                tint: n.tint,
                from: n.tint,
                target: n.tint,
                old_power: 0.,
                effect: Effect {
                    angle: i as f32 * 1.17,
                    fade: if switched { 1. } else { 0. },
                    ..Default::default()
                },
                visible: true,
            });
            track.visible = true;
            let f = &mut track.effect;
            if track.state != n.status || track.target != n.tint {
                track.old_power = f.power;
                track.from = track.tint;
                track.target = n.tint;
                track.state = n.status;
                f.age = 0.;
            }
            if !animate || switched {
                f.power = target;
                f.age = 1.;
                f.fade = 1.;
                f.arrival = 0.;
                track.tint = n.tint;
            } else {
                f.age += dt;
                f.fade = (f.fade + dt / 0.26).min(1.);
                let blend = ease(f.age / 0.39);
                track.tint = track.from.lerp_to_gamma(n.tint, blend);
                let engage = if active {
                    ease((f.age - 0.08) / 0.37)
                } else {
                    blend
                };
                f.power = track.old_power + (target - track.old_power) * engage;
                // The first impulse reaches the next model in 350 ms. Then the
                // orbit settles into its normal speed; a finished ring coasts out.
                let arrival = if active { 0.35 } else { 0. };
                let pulse = active || n.status == Status::Done;
                f.arrival = if pulse {
                    1. - ease((f.age - arrival).abs() / if active { 0.24 } else { 0.46 })
                } else {
                    0.
                };
                f.angle = (f.angle + dt * f.power * (3.15 + 5.3 * f.arrival)).rem_euclid(TAU);
                changing |= f.age < 0.61 || f.fade < 1.;
            }
            n.tint = track.tint;
            n.fx = *f;
        }
        self.tracks.retain(|_, track| track.visible);
        changing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn demo() -> Snapshot {
        let mut panel = Panel::default();
        panel.preview("demo");
        panel.preview.unwrap()
    }
    fn next<'a>(
        motion: &mut Transitions,
        v: &'a Snapshot,
        selected: Option<u64>,
        dt: f32,
    ) -> Map<'a> {
        let mut g = layout(v, selected, true);
        motion.update(v.born, &mut g, dt, true);
        g
    }

    #[test]
    fn handover_energizes_the_receivers_then_settles() {
        let v = demo();
        let mut motion = Transitions::default();
        let plan = next(&mut motion, &v, Some(1), 0.);
        assert_eq!(plan.nodes[0].fx.power, 1.);
        let mut prev = 0.;
        let mut prev_lead = 1.;
        for i in 1..=60 {
            let g = next(&mut motion, &v, Some(2), 1. / 60.);
            let child = g.nodes[1].fx;
            assert!(child.power >= prev && child.power - prev < 0.08);
            assert!(g.nodes[0].fx.power <= prev_lead);
            assert!(g.nodes[1..6].iter().all(|n| n.fx.power == child.power));
            assert_eq!(g.nodes[6].fx.power, 0.);
            if i == 21 {
                assert!(child.arrival > 0.999 && child.power > 0.8);
            }
            prev = child.power;
            prev_lead = g.nodes[0].fx.power;
        }
        assert_eq!((prev, prev_lead), (1., 0.));
        let g = next(&mut motion, &v, Some(7), 0.17);
        assert!(
            g.nodes[1..7]
                .iter()
                .all(|n| n.fx.power > 0. && n.fx.power < 1.)
        );
        assert_eq!(g.nodes[6].parents, [1, 2, 3, 5]);
        next(&mut motion, &v, Some(8), 0.68);
        let done = next(&mut motion, &v, None, 0.12);
        let result = done.nodes.last().unwrap();
        assert_eq!(result.status, Status::Done);
        assert!(result.fx.arrival > 0. && result.fx.power > 0.);
        let mut settled = layout(&v, None, true);
        assert!(!motion.update(v.born, &mut settled, 0.6, true));
        assert!(
            settled
                .nodes
                .iter()
                .all(|n| n.fx.power == 0. && n.fx.arrival == 0.)
        );
    }

    #[test]
    fn retry_interpolates_only_the_changed_model() {
        let mut v = demo();
        let mut motion = Transitions::default();
        let g = next(&mut motion, &v, Some(2), 0.);
        let old = g.nodes[1].tint;
        let neighbor = g.nodes[2].tint;
        let replacement = v.steps[0].model.clone();
        let new = tint(replacement.as_ref().unwrap(), true);
        Arc::make_mut(&mut v.steps)[1].model = replacement;
        let half = next(&mut motion, &v, Some(2), 0.195);
        assert_ne!(half.nodes[1].tint, old);
        assert_ne!(half.nodes[1].tint, new);
        assert_eq!(half.nodes[2].tint, neighbor);
        assert_eq!(half.nodes[2].fx.arrival, 0.);
        let full = next(&mut motion, &v, Some(2), 0.21);
        assert_eq!(full.nodes[1].tint, new);
        assert_eq!(motion.tracks.len(), full.nodes.len());
    }

    #[test]
    fn motion_resets_on_pause_switch_and_reduced_motion() {
        let v = demo();
        let mut motion = Transitions::default();
        for index in 0..500 {
            let choice = Some([1, 2, 7, 8][index % 4]);
            let frame = next(&mut motion, &v, choice, 0.026);
            assert_eq!(motion.tracks.len(), frame.nodes.len());
            assert!(
                frame
                    .nodes
                    .iter()
                    .all(|n| (0.0..=1.0).contains(&n.fx.power) && n.fx.angle.is_finite())
            );
        }
        let mut paused = layout(&v, Some(5), true);
        assert!(!motion.update(v.born, &mut paused, 0.1, false));
        let pos = paused.nodes[4].fx.angle;
        assert!(!motion.update(v.born, &mut paused, 0.1, false));
        assert_eq!(paused.nodes[4].fx.angle, pos);
        assert_eq!(paused.nodes[4].fx.power, 1.);
        assert!(paused.nodes.iter().all(|n| n.fx.arrival == 0.));
        let fresh = Trace::start().snapshot().unwrap();
        let empty = next(&mut motion, &fresh, None, 0.04);
        assert_eq!(motion.tracks.len(), 2);
        assert!(
            empty
                .nodes
                .iter()
                .all(|n| n.fx.power == 0. && n.fx.fade == 1.)
        );
    }
}
