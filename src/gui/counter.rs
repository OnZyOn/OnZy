//! One clipped wheel per decimal place. New targets continue from the current position.
use eframe::egui::*;

#[derive(Clone, Copy, Default)]
struct Wheel {
    from: f32,
    to: f32,
    start: f64,
    duration: f32,
}
impl Wheel {
    fn position(self, now: f64) -> f32 {
        if self.duration == 0. {
            return self.to;
        }
        let t = ((now - self.start) as f32 / self.duration).clamp(0., 1.);
        self.from + (self.to - self.from) * (1. - (1. - t).powi(3))
    }
    fn retarget(&mut self, digit: u8, up: bool, now: f64) {
        let goal = digit as f32;
        let pos = self.position(now).rem_euclid(10.);
        let travel = if up {
            (goal - pos).rem_euclid(10.)
        } else {
            -(pos - goal).rem_euclid(10.)
        };
        self.from = goal - travel;
        self.to = goal;
        self.start = now;
        self.duration = 0.18 + 0.026 * travel.abs();
    }
}

#[derive(Clone, Default)]
struct Counter {
    value: u64,
    wheels: Vec<Wheel>,
}
impl Counter {
    fn update(&mut self, value: u64, now: f64) {
        if value == self.value && !self.wheels.is_empty() {
            return;
        }
        let initial = self.wheels.is_empty();
        let mut old = self.value;
        let mut next = value;
        let mut i = 0;
        loop {
            let d = (next % 10) as u8;
            if self.wheels.len() == i {
                self.wheels.push(Wheel::default());
            }
            let wheel = &mut self.wheels[i];
            if initial {
                wheel.to = d as f32;
            } else if old % 10 != next % 10 {
                wheel.retarget(d, value > self.value, now);
            }
            old /= 10;
            next /= 10;
            i += 1;
            if next == 0 {
                break;
            }
        }
        self.wheels.truncate(i);
        self.value = value;
    }
}

pub(super) fn draw(
    ui: &mut Ui,
    key: impl std::hash::Hash,
    value: u64,
    font: FontId,
    reduced: bool,
) -> Response {
    let id = Id::new(("rolling-token-count", key));
    let now = ui.input(|i| i.time);
    let mut counter = ui.data(|d| d.get_temp::<Counter>(id)).unwrap_or_default();
    if counter.value != value || counter.wheels.is_empty() {
        counter.update(value, now);
        ui.data_mut(|d| d.insert_temp(id, counter.clone()));
    }
    let stride = font.size * 0.61;
    let separator = onzy::lang::current().thousands();
    let gap = font.size * 0.27;
    let group_width = gap * ((counter.wheels.len() - 1) / 3) as f32;
    let height = font.size + 5.;
    let (r, response) = ui.allocate_exact_size(
        vec2(stride * counter.wheels.len() as f32 + group_width, height),
        Sense::hover(),
    );
    response
        .widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, onzy::lang::integer(value)));
    let painter = ui.painter_at(r);
    let color = ui.visuals().text_color();
    for (i, wheel) in counter.wheels.iter().enumerate() {
        let x = r.right() - (i as f32 + 0.5) * stride - (i / 3) as f32 * gap;
        if i > 0 && i.is_multiple_of(3) && !separator.is_whitespace() {
            painter.text(
                pos2(x + (stride + gap) / 2., r.center().y),
                Align2::CENTER_CENTER,
                separator,
                font.clone(),
                color,
            );
        }
        let position = if reduced {
            wheel.to
        } else {
            wheel.position(now)
        };
        let base = position.floor() as i32;
        let offset = position.fract();
        let digit = |n: i32, y: f32| {
            painter.text(
                pos2(x, r.center().y + y * height),
                Align2::CENTER_CENTER,
                n.rem_euclid(10).to_string(),
                font.clone(),
                color,
            );
        };
        digit(base, -offset);
        if offset > 0. {
            digit(base + 1, 1. - offset);
        }
        if !reduced && now < wheel.start + wheel.duration as f64 {
            ui.ctx().request_repaint();
        }
    }
    response
}

#[test]
fn rollover_and_corrections() {
    let mut c = Counter::default();
    c.update(199, 0.);
    c.update(200, 1.);
    for w in &c.wheels {
        assert_eq!(w.to - w.from, 1.);
        assert!(w.position(1.05) > w.from && w.position(1.05) < w.to);
    }
    let current = c.wheels[0].position(1.06).rem_euclid(10.);
    c.update(218, 1.06);
    assert!((c.wheels[0].position(1.06).rem_euclid(10.) - current).abs() < 0.001);
    c.update(197, 2.);
    assert!(c.wheels.iter().all(|w| w.from > w.to));
    c.update(0, 3.);
    assert_eq!(c.wheels.len(), 1);
    assert_eq!(c.wheels[0].position(4.), 0.);
}
