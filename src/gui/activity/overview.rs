//! Counts refer to the events already known to OnZy. New work (for example
//! an extra tool call) may appear during execution, so never estimate a percent.
use super::*;
use onzy::lang::{tr, trf};

#[derive(Default, Debug, PartialEq, Eq)]
struct Counts {
    done: usize,
    running: usize,
    waiting: usize,
    errors: usize,
    stopped: usize,
}

impl Counts {
    fn record(&mut self, step: &Step, state: Status) {
        match state {
            Status::Done => self.done += 1,
            Status::Running if matches!(step.phase, Phase::Approval(_) | Phase::Delay) => {
                self.waiting += 1
            }
            Status::Running => self.running += 1,
            Status::Pending => self.waiting += 1,
            Status::Failed => self.errors += 1,
            Status::Stopped | Status::Skipped => self.stopped += 1,
        }
    }
}

pub(super) fn draw(ui: &mut Ui, rows: &[&Step], seek: Option<&Step>) {
    if rows.is_empty() {
        ui.separator();
        return;
    }
    let dark = ui.visuals().dark_mode;
    let muted = color(dark, 0x585a59, 0xbdbdb7);
    let warning = color(dark, 0xac2823, 0xff8585);
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover());
    let p = ui.painter_at(r);
    let mut counts = Counts::default();
    let pitch = r.width() / rows.len() as f32;
    let gap = (pitch * 0.13).min(3.);
    for (i, step) in rows.iter().enumerate() {
        let state = playback_state(step, seek);
        counts.record(step, state);
        let x = r.left() + i as f32 * pitch;
        let (ink, h) = match state {
            Status::Running => (step_color(step, dark), 4.),
            Status::Done => (step_color(step, dark).gamma_multiply(0.65), 2.5),
            Status::Failed => (warning, 3.),
            _ => (muted.gamma_multiply(0.28), 2.),
        };
        let segment =
            Rect::from_center_size(pos2(x + pitch * 0.5, r.bottom() - 2.), vec2(pitch - gap, h));
        p.rect_filled(segment, 2, ink);
    }
    let font = FontId::proportional(11.5);
    let mut right = r.right();
    let mut tip = String::new();
    for (label, n, ink) in [
        (tr("Chyby"), counts.errors, warning),
        (tr("Běží"), counts.running, ui.visuals().strong_text_color()),
        (tr("Čeká"), counts.waiting, muted),
        (tr("Ukončeno"), counts.stopped, muted),
        (tr("Hotovo"), counts.done, muted),
    ] {
        if n == 0 && label != tr("Hotovo") {
            continue;
        }
        let text = if label == tr("Hotovo") {
            trf("Hotovo {}/{}", &[&(n), &(rows.len())])
        } else {
            format!("{label} {n}")
        };
        if !tip.is_empty() {
            tip.push_str(" · ");
        }
        tip.push_str(&text);
        let left = label == tr("Hotovo");
        let g = p.layout_no_wrap(text, font.clone(), ink);
        let x = if left { r.left() } else { right - g.size().x };
        if left || x >= r.left() + 91. {
            let y = r.top() + 8. - g.size().y / 2.;
            p.galley(pos2(x, y), g, ink);
            right = x - 11.;
        }
    }
    if counts.stopped > 0 {
        tip.push_str(tr("\nUkončené kroky byly zastaveny nebo vynechány."));
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, tip.as_str()));
    response.on_hover_text(trf(
        "{}\nPřehled známých kroků. Během práce mohou přibýt další.",
        &[&(tip)],
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counters_follow_replay_and_never_report_stopped_work_as_waiting() {
        let mut panel = Panel::default();
        panel.preview("demo");
        let v = panel.preview.unwrap();
        let mut counts = Counts::default();
        for step in v.steps.iter() {
            counts.record(step, playback_state(step, Some(&v.steps[1])));
        }
        assert_eq!(
            counts,
            Counts {
                done: 1,
                running: 3,
                waiting: 2,
                ..Default::default()
            }
        );
        let mut counts = Counts::default();
        let mut approval = v.steps[1].clone();
        approval.phase = Phase::Approval("Graphify");
        counts.record(&approval, Status::Running);
        counts.record(&approval, Status::Failed);
        counts.record(&approval, Status::Stopped);
        counts.record(&approval, Status::Skipped);
        assert_eq!(
            counts,
            Counts {
                waiting: 1,
                errors: 1,
                stopped: 2,
                ..Default::default()
            }
        );
    }
}
