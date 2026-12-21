use eframe::egui::*;
use onzy::lang::tr;
use std::{collections::BTreeMap, f32::consts::TAU, time::Duration};

fn hash(name: &str) -> u32 {
    name.bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619))
}

// Service order matches the four sections in the model sidebar.
pub(super) fn color_for(service: usize, name: &str, dark: bool) -> Color32 {
    let h = hash(name);
    let rgb = match (service, name) {
        (0, "opus") => 0xf13e36,
        (0, "sonnet") => 0xff6824,
        (0, "haiku") => 0xff9d19,
        (1, "gpt-6.3-astra") => 0x4262ee,
        (1, "gpt-6.2-sol") => 0x167df7,
        (1, "gpt-6.1-terra") => 0x229ff5,
        (1, "gpt-6-luna") => 0x48bff2,
        (2, "gemini-4-hydrogen-medium") => 0x119865,
        (2, "gemini-helium-medium") => 0x32c66c,
        (2, "auto") => 0x80c73b,
        (3, _) => {
            let index = onzy::local::catalog()
                .iter()
                .position(|m| m["source"] == name)
                .map_or(32 + h % 80, |i| i as u32);
            let shade = ((index * 47) % 112) as u8;
            return Color32::from_gray(if dark { 255 - shade } else { 94 + shade });
        }
        _ => {
            let base = [0.01, 0.54, 0.28][service];
            return ecolor::Hsva::new(
                base + 0.075 * (h & 255) as f32 / 255.,
                0.70 + ((h >> 8) & 31) as f32 * 0.008,
                0.91,
                1.,
            )
            .into();
        }
    };
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub(super) struct Ring<'a> {
    pub name: &'a str,
    active: bool,
    color: Color32,
}

/// Keep the current activity distinct from the user's saved selection.
pub(super) fn highlight(
    ui: &Ui,
    mark: Rect,
    id: Id,
    running: bool,
    accent: Color32,
    reduced: bool,
) -> f32 {
    let strength = if reduced || !ui.input(|i| i.focused) {
        f32::from(running)
    } else {
        ui.ctx().animate_bool_with_time(id, running, 0.32)
    };
    if strength > 0. {
        let r = Rect::from_min_max(
            pos2(mark.left() - 3., mark.center().y - 9.),
            pos2(ui.max_rect().right(), mark.center().y + 9.),
        );
        ui.painter()
            .rect_filled(r, 5, accent.gamma_multiply(0.14 * strength));
    }
    strength
}

fn display_name(id: &str) -> &str {
    let local = onzy::local::catalog().iter().find(|m| m["source"] == id);
    super::classic::model_label(id, local.is_some(), || {
        local.map_or(id, |m| onzy::s(&m["name"]))
    })
}
impl<'a> Ring<'a> {
    pub fn new(name: &'a str, active: bool, color: Color32) -> Self {
        Self {
            name,
            active,
            color,
        }
    }
}

#[derive(Default)]
struct Motion {
    energy: f32,
    velocity: f32,
    phase: f64,
}

impl Motion {
    fn advance(&mut self, active: bool, dt: f32) {
        // Critically damped response. Keep velocity and phase across rapid changes.
        let rate = if active { 12. } else { 6. };
        let target = if active { 1. } else { 0. };
        let delta = self.energy - target;
        let slope = self.velocity + rate * delta;
        let decay = (-rate * dt).exp();
        self.energy = (target + (delta + slope * dt) * decay).clamp(0., 1.);
        self.velocity = (self.velocity - rate * slope * dt) * decay;
        self.phase += f64::from(dt * (0.6 + 6.6 * self.energy));
    }

    fn curve(&self, name: &str, center: Pos2, radius: f32) -> Vec<Pos2> {
        let id = hash(name);
        let seed = (id % 65536) as f32 / 65536. * TAU;
        let peaks = 5. + ((id >> 24) % 3) as f32;
        let t = self.phase as f32;
        let e = self.energy;
        let drift = t * (0.84 + 0.05 * seed);
        (0..160)
            .map(|k| {
                let a = k as f32 * TAU / 160.;
                let slow = 0.072 * (2. * a + drift + seed).sin()
                    + 0.046 * (3. * a - 0.7 * drift + 2. * seed).sin()
                    + 0.018 * (4. * a + 1.3 * drift - seed).cos();
                let fast = 0.15 * (peaks * a - drift + seed).sin()
                    + 0.085 * ((peaks + 3.) * a + 1.26 * drift - 2. * seed).sin()
                    + 0.045 * (14. * a - 1.6 * drift + seed).cos();
                center + Vec2::angled(a) * radius * (1. + slow * (1. - 0.65 * e) + fast * e)
            })
            .collect()
    }
}
#[derive(Default)]
pub(super) struct Orbit {
    motions: BTreeMap<String, Motion>,
    last_time: Option<f64>,
}
impl Orbit {
    pub fn preview(&mut self, now: f64) {
        for name in ["sonnet", "gpt-6.2-sol"] {
            self.motions.insert(
                name.into(),
                Motion {
                    energy: 1.,
                    phase: 2.,
                    velocity: 0.,
                },
            );
        }
        self.last_time = Some(now);
    }
    fn sync(&mut self, rings: &[Ring], now: f64) {
        let dt = (now - self.last_time.replace(now).unwrap_or(now)).clamp(0., 0.1) as f32;
        self.motions
            .retain(|name, _| rings.iter().any(|r| r.name == name));
        for ring in rings {
            if !self.motions.contains_key(ring.name) {
                self.motions.insert(ring.name.to_owned(), Motion::default());
            }
            self.motions
                .get_mut(ring.name)
                .unwrap()
                .advance(ring.active, dt);
        }
    }
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        rings: &[Ring],
        busy: bool,
        listening: bool,
        reduced: bool,
    ) -> bool {
        self.sync(rings, ui.input(|i| i.time));
        if reduced {
            for ring in rings {
                if let Some(m) = self.motions.get_mut(ring.name) {
                    m.phase = 0.;
                    m.energy = if ring.active { 1. } else { 0. };
                    m.velocity = 0.;
                }
            }
        }
        let size = (ui.available_height() - 25.).clamp(115., 166.);
        let radius = size * 0.36;
        let peak = self.motions.values().map(|m| m.energy).fold(0., f32::max);
        let mut layers: Vec<_> = rings
            .iter()
            .map(|ring| (ring, &self.motions[ring.name]))
            .collect();
        layers.sort_by(|a, b| a.1.energy.total_cmp(&b.1.energy));
        let response = ui
            .vertical_centered(|ui| {
                let (r, response) = ui.allocate_exact_size(
                    Vec2::splat(size),
                    if busy { Sense::hover() } else { Sense::click() },
                );
                let center = r.center();
                let p = ui.painter();
                let opacity = 0.62 * (10. / rings.len().max(10) as f32).sqrt() * (1. - 0.55 * peak);
                for (ring, motion) in &layers {
                    let e = motion.energy;
                    let curve = motion.curve(ring.name, center, radius);
                    if e > 0.01 {
                        p.add(Shape::closed_line(
                            curve.clone(),
                            Stroke::new(3. + 6. * e, ring.color.gamma_multiply(0.13 * e)),
                        ));
                    }
                    p.add(Shape::closed_line(
                        curve,
                        Stroke::new(
                            1.25 + 1.65 * e,
                            ring.color.gamma_multiply(opacity + (1. - opacity) * e),
                        ),
                    ));
                }
                let fg = ui.visuals().text_color();
                let count = rings.iter().filter(|r| r.active).count();
                if peak < 1. {
                    super::classic::symbol(
                        ui,
                        if listening { "mic.fill" } else { "mic" },
                        center,
                        20.,
                        fg.gamma_multiply(0.72 * (1. - peak)),
                    );
                }
                if peak > 0.01 {
                    let tint = if count == 1 {
                        rings.iter().find(|r| r.active).unwrap().color
                    } else {
                        fg
                    };
                    super::classic::symbol(ui, "waveform", center, 20., tint.gamma_multiply(peak));
                }
                if listening {
                    ui.weak(tr("Poslouchám…"));
                } else if count > 0 {
                    let names = rings
                        .iter()
                        .filter(|r| r.active)
                        .map(|r| display_name(r.name))
                        .collect::<Vec<_>>();
                    let caption = if count == 1 {
                        format!("Pracuje · {}", names[0])
                    } else {
                        onzy::lang::trf("Aktivní modely · {}", &[&count])
                    };
                    ui.add(Label::new(RichText::new(caption).weak()).truncate())
                        .on_hover_text(names.join("\n"));
                } else if busy {
                    ui.weak(tr("Čekám…"));
                } else {
                    ui.weak(tr("Klepněte a mluvte"));
                }
                response
            })
            .inner;
        if !reduced && !rings.is_empty() && ui.input(|i| i.focused) {
            ui.ctx().request_repaint_after(Duration::from_millis(
                if peak > 0.01 || rings.iter().any(|r| r.active) {
                    16
                } else {
                    50
                },
            ));
        }
        if busy {
            false
        } else {
            response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tr("Diktovat"))
                .clicked()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_waves_move_around_the_same_radius() {
        let mut m = Motion::default();
        for name in ["opus", "auto", "gpt-6-luna"] {
            let before = m.curve(name, Pos2::ZERO, 60.);
            m.advance(false, 0.05);
            let after = m.curve(name, Pos2::ZERO, 60.);
            assert_ne!(before, after);
            let avg = after.iter().map(|p| p.to_vec2().length()).sum::<f32>() / after.len() as f32;
            assert!((avg - 60.).abs() < 0.001);
        }
    }
    #[test]
    fn parallel_models_settle_independently() {
        let mut orbit = Orbit::default();
        for frame in 0..180 {
            let rings = [("opus", frame < 60), ("gpt-6-luna", true), ("auto", false)]
                .map(|(name, on)| Ring::new(name, on, Color32::WHITE));
            orbit.sync(&rings, frame as f64 / 60.);
            let a = orbit.motions["opus"].energy;
            let b = orbit.motions["gpt-6-luna"].energy;
            if frame == 1 {
                assert!(a > 0. && a < 0.05);
            }
            if frame == 59 {
                assert!(a > 0.99 && b > 0.99);
            }
            if frame == 70 {
                assert!(a > 0.3 && a < 0.9 && b > 0.99);
            }
            if frame == 179 {
                assert!(a < 0.001 && b > 0.99);
            }
            assert_eq!(orbit.motions["auto"].energy, 0.);
        }
    }
    #[test]
    fn service_palettes() {
        for dark in [false, true] {
            let mut seen = std::collections::HashSet::new();
            for (i, names) in [
                &["opus", "sonnet", "haiku"][..],
                &[
                    "gpt-6.3-astra",
                    "gpt-6.2-sol",
                    "gpt-6.1-terra",
                    "gpt-6-luna",
                ],
                &["gemini-4-hydrogen-medium", "gemini-helium-medium", "auto"],
            ]
            .iter()
            .enumerate()
            {
                for name in *names {
                    let c = color_for(i, name, dark);
                    assert!(seen.insert(c));
                    assert!(match i {
                        0 => c.r() > c.g() && c.r() > c.b(),
                        1 => c.b() > c.g() && c.b() > c.r(),
                        _ => c.g() > c.b() && c.g() > c.r(),
                    });
                }
            }
            for m in onzy::local::catalog() {
                let c = color_for(3, onzy::s(&m["source"]), dark);
                assert!(seen.insert(c));
                assert!(c.r() == c.g() && c.g() == c.b());
            }
        }
    }
}
