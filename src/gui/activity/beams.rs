//! Top to bottom execution graph. Rows follow the scheduler; no layout timers
//! start a task. Animation only changes paths and the light travelling on them.
use super::*;
use onzy::lang::{tr, trf};
use std::f32::consts::{PI, TAU};
mod motion;
use motion::{Effect, Transitions, ease};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    Idle,
    Plan,
    Single,
    Branch,
    Parallel,
    Verify,
    Merge,
    Request,
    Wait,
    Done,
    Failed,
    Stopped,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Leader,
    Worker,
    Script,
    Tool,
    Verify,
    Output,
}

struct Node<'a> {
    kind: Kind,
    step: Option<&'a Step>,
    caption: &'a str,
    detail: &'a str,
    status: Status,
    tint: Color32,
    point: Pos2,
    row: usize,
    parents: Vec<usize>,
    fx: Effect,
}
impl Node<'_> {
    fn column(&self, col: usize, total: usize) -> (f32, f32) {
        if self.kind == Kind::Script {
            return if total == 3 {
                (5. / 6., 1. / 3.)
            } else {
                (0.76, 0.46)
            };
        }
        ((col as f32 + 0.5) / total as f32, 1. / total as f32)
    }
    fn number(&self) -> Option<usize> {
        self.step.and_then(|s| s.phase.number())
    }
    fn checking(&self) -> bool {
        self.kind == Kind::Verify
            || self
                .step
                .is_some_and(|s| matches!(s.phase, Phase::Work(_, "Kontrola")))
    }
}
struct Map<'a> {
    nodes: Vec<Node<'a>>,
    rows: usize,
}
fn layout<'a>(view: &'a Snapshot, selected: Option<u64>, dark: bool) -> Map<'a> {
    let events = &view.steps;
    let seek = events.iter().find(|e| Some(e.id) == selected);
    let status = |e: &Step| playback_state(e, seek);
    let leader = view.leader.as_ref();
    let plan = events.iter().find(|e| e.phase == Phase::Plan);
    let review = events.iter().rev().find(|e| e.phase == Phase::Review);
    let neutral = color(dark, 0x596573, 0xb4bdc7);
    let primary = leader.map_or(neutral, |m| tint(m, dark));
    let mut nodes = vec![Node {
        kind: Kind::Leader,
        step: plan,
        caption: leader.map_or("OnZy", name),
        detail: if leader.is_some() {
            tr("Řídicí model")
        } else {
            tr("Zahájení")
        },
        status: plan.map_or(Status::Done, status),
        tint: primary,
        point: Pos2::ZERO,
        row: 0,
        parents: vec![],
        fx: Effect::default(),
    }];
    let mut row = 0;
    let mut tail = vec![0];
    let mut batch = None;
    let mut leaves = Vec::new();
    // A coordinator may list a dependent step before another ready one.
    // Order worker blocks by execution batch, preserving chronology for tools.
    let mut ordered: Vec<&Step> = vec![];
    for e in events.iter() {
        if matches!(e.phase, Phase::Plan | Phase::Review) {
            continue;
        }
        if let Phase::Work(n, _) = e.phase
            && let Some(slot) = ordered.iter_mut().find(|old| old.phase.number() == Some(n))
        {
            if status(e) != Status::Pending {
                *slot = e;
            }
            continue;
        }
        ordered.push(e);
    }
    for block in ordered.split_mut(|e| e.phase.number().is_none()) {
        block.sort_by_key(|e| (e.batch, e.phase.number()));
        for wave in block.chunk_by_mut(|a, b| a.batch == b.batch) {
            if !wave.iter().any(|e| e.script.is_some()) {
                continue;
            }
            let mut workers = wave
                .iter()
                .copied()
                .filter(|e| e.script.is_none())
                .collect::<std::collections::VecDeque<_>>();
            let mut scripts = wave
                .iter()
                .copied()
                .filter(|e| e.script.is_some())
                .collect::<std::collections::VecDeque<_>>();
            for row in wave.chunks_mut(3) {
                for (i, e) in row.iter_mut().enumerate() {
                    *e = if i < 2 {
                        workers.pop_front().or_else(|| scripts.pop_front())
                    } else {
                        scripts.pop_front().or_else(|| workers.pop_front())
                    }
                    .unwrap();
                }
            }
        }
    }
    for e in ordered {
        let kind = match e.phase {
            _ if e.script.is_some() => Kind::Script,
            Phase::Independent => Kind::Verify,
            Phase::Approval(_) | Phase::Tool(_) | Phase::Delay if e.model.is_none() => Kind::Tool,
            _ => Kind::Worker,
        };
        let group = e.phase.number().map(|_| e.batch);
        let same = group.is_some()
            && group == batch
            && tail.len() < 3
            && nodes.last().is_none_or(|n| n.kind != Kind::Script);
        let mut parents = Vec::new();
        if e.phase.number().is_some() {
            for n in &e.after {
                if let Some(parent) = nodes
                    .iter()
                    .rposition(|old| old.number() == Some(*n) && (!same || old.row < row))
                {
                    parents.push(parent);
                    leaves.retain(|i| *i != parent);
                }
            }
            if parents.is_empty() {
                parents.push(0)
            }
        } else if kind == Kind::Verify {
            // The independent solver only receives the original input.
            parents.push(0);
        } else {
            parents.clone_from(&tail);
            leaves.retain(|i| !parents.contains(i));
        }
        let title = e
            .script
            .as_deref()
            .unwrap_or_else(|| e.model.as_ref().map_or(e.phase.label(), name));
        let detail = match e.phase {
            _ if kind == Kind::Script => tr("Skripty"),
            Phase::Approval(_) => tr("Schválení"),
            Phase::Delay => tr("Čekání"),
            Phase::Tool(_) if e.model.is_none() => tr("Nástroj"),
            _ => e.phase.label(),
        };
        // Keep lengthy tool sessions compact, retaining every call in the list.
        let collapse = kind == Kind::Tool
            && row > 0
            && nodes.last().is_some_and(|prev| {
                prev.kind == kind
                    && prev.status == Status::Done
                    && matches!(prev.step.map(|s| s.phase), Some(Phase::Tool(_)))
                    && matches!(e.phase, Phase::Tool(_))
                    && prev.caption.split(" · ").next() == title.split(" · ").next()
            });
        if collapse {
            let last = nodes.last_mut().unwrap();
            last.step = Some(e);
            last.caption = title;
            last.detail = detail;
            last.status = status(e);
            last.tint = step_color(e, dark);
            leaves.push(nodes.len() - 1);
            continue;
        }
        if !same {
            row += 1;
            tail.clear();
        }
        batch = group;
        tail.push(nodes.len());
        leaves.push(nodes.len());
        nodes.push(Node {
            kind,
            step: Some(e),
            caption: title,
            detail,
            status: status(e),
            tint: step_color(e, dark),
            row,
            point: Pos2::ZERO,
            parents,
            fx: Effect::default(),
        });
    }
    let finished = seek.is_none() && view.end.is_some();
    let outcome = if finished {
        view.status
    } else {
        review.map_or(Status::Pending, status)
    };
    let receiver = review.and_then(|s| s.model.as_ref());
    let detail = match outcome {
        Status::Done => tr("Dokončeno"),
        Status::Stopped => tr("Zastaveno"),
        Status::Failed => tr("Chyba"),
        _ if receiver.is_some() => tr("Závěrečná kontrola"),
        _ => tr("Výsledek"),
    };
    if leaves.is_empty() {
        leaves.push(0);
    }
    nodes.push(Node {
        kind: Kind::Output,
        step: review,
        caption: receiver.map_or(tr("Výsledek"), name),
        detail,
        status: outcome,
        tint: receiver.map_or(primary, |m| tint(m, dark)),
        point: Pos2::ZERO,
        row: row + 1,
        parents: leaves,
        fx: Effect::default(),
    });
    Map {
        nodes,
        rows: row + 2,
    }
}

#[derive(Default)]
pub(super) struct Animation {
    last_time: Option<f64>,
    tick: f32,
    transitions: Transitions,
    followed: Option<(Instant, usize, Option<u64>)>,
}
impl Animation {
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        view: &Snapshot,
        selected: Option<u64>,
        still: bool,
    ) -> Option<u64> {
        let dark = ui.visuals().dark_mode;
        let mut graph = layout(view, selected, dark);
        let count = graph.rows;
        let min_height = if count >= 5 { 94. } else { 103. };
        let height = ui.available_height().max(min_height * count as f32);
        let now = ui.input(|i| i.time);
        let lapse = now - self.last_time.replace(now).unwrap_or(now);
        let dt = lapse.clamp(0., 0.07) as f32;
        let busy = graph.nodes.iter().any(|n| n.status == Status::Running);
        let waiting = graph.nodes.iter().any(|n| {
            n.status == Status::Running
                && n.step
                    .is_some_and(|s| matches!(s.phase, Phase::Approval(_) | Phase::Delay))
        });
        let animate = !waiting
            && !still
            && ui.input(|i| i.focused)
            && (selected.is_some() || !matches!(view.status, Status::Stopped | Status::Failed));
        let settling = self
            .transitions
            .update(view.born, &mut graph, dt, animate && lapse <= 0.7);
        let moving = animate && (busy || settling);
        // Follow the current wave once. The user can then scroll freely,
        // including while paused or during a long model response.
        let target = selected
            .and_then(|id| {
                graph
                    .nodes
                    .iter()
                    .position(|n| n.step.is_some_and(|s| s.id == id))
            })
            .or_else(|| {
                graph
                    .nodes
                    .iter()
                    .rposition(|n| n.status == Status::Running)
            })
            .or_else(|| view.end.map(|_| graph.nodes.len() - 1));
        let follow = target.filter(|&i| {
            let key = (view.born, graph.nodes[i].row, selected);
            self.followed.replace(key) != Some(key)
        });
        if moving {
            self.tick = (self.tick + dt).rem_euclid(TAU * 10. / 3.6);
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        let mut hit = None;
        ScrollArea::vertical()
            .id_salt(("flow-map", view.born))
            .scroll_bar_visibility(
                eframe::egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
            )
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                let p = ui.painter_at(r);
                let pad = if count <= 4 { 61. } else { 52. };
                let dy = (height - 2. * pad) / (count - 1) as f32;
                let radius = (dy * 0.16).clamp(13., 23.);
                let mut widths = vec![0; count];
                for n in &graph.nodes {
                    widths[n.row] += 1;
                }
                let mut cols = vec![0; count];
                for n in &mut graph.nodes {
                    let (x, _) = n.column(cols[n.row], widths[n.row]);
                    n.point = r.min
                        + vec2(
                            r.width() * x,
                            pad + dy * n.row as f32
                                - 5. * (1. - ease(n.fx.fade))
                                - if n.row == count - 1 { 12. } else { 0. },
                        );
                    cols[n.row] += 1;
                }
                let canvas = Canvas {
                    p: &p,
                    r,
                    radius,
                    time: self.tick,
                    moving,
                    dark,
                };
                for (i, node) in graph.nodes.iter().enumerate() {
                    let mut rails = [0_usize; 2];
                    for &parent in &node.parents {
                        let source = &graph.nodes[parent];
                        let side = usize::from(node.point.x + source.point.x > 2. * r.center().x);
                        if source.row + 1 < node.row {
                            rails[side] += 1;
                        }
                        if source.point.y <= p.clip_rect().bottom()
                            && node.point.y >= p.clip_rect().top()
                        {
                            canvas.beam(source, node, i + parent, rails[side].saturating_sub(1));
                        }
                    }
                }
                for (i, n) in graph.nodes.iter().enumerate() {
                    if follow == Some(i) && height > p.clip_rect().height() {
                        let bounds = Rect::from_center_size(n.point, vec2(1., 2. * (radius + 35.)));
                        if !p.clip_rect().contains_rect(bounds) {
                            if still {
                                ui.scroll_to_rect_animation(
                                    bounds,
                                    None,
                                    style::ScrollAnimation::none(),
                                );
                            } else {
                                ui.scroll_to_rect(bounds, None);
                            }
                        }
                    }
                    if !p.clip_rect().expand(65.).contains(n.point) {
                        continue;
                    }
                    let width = r.width() * n.column(0, widths[n.row]).1;
                    canvas.node(n, width);
                    if let Some(e) = n.step {
                        let playable = view.end.is_some() && e.status != Status::Skipped;
                        let zone = Rect::from_center_size(
                            n.point + vec2(0., if n.row == 0 { -11. } else { 12. }),
                            vec2(width - 3., radius * 2. + 34.),
                        );
                        let response = ui.interact(
                            zone,
                            Id::new(("flow-node", view.born, e.id)),
                            if playable {
                                Sense::click()
                            } else {
                                Sense::hover()
                            },
                        );
                        let duration = e
                            .end
                            .unwrap_or_else(|| view.elapsed())
                            .saturating_sub(e.start);
                        let extra = if e.status == Status::Pending {
                            String::new()
                        } else {
                            format!(" · {}", clock(duration))
                        };
                        let mut tip = format!(
                            "{}\n{} · {}{extra}",
                            n.caption,
                            n.detail,
                            status_name(n.status)
                        );
                        if !e.after.is_empty() {
                            tip.push_str(&trf("\nNavazuje na {}", &[&(dependencies(e))]));
                        }
                        let response = response.on_hover_text(tip);
                        if playable && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
                        {
                            hit = Some(e.id);
                        }
                    }
                }
            });
        hit
    }
}
struct Canvas<'a> {
    p: &'a Painter,
    r: Rect,
    radius: f32,
    time: f32,
    moving: bool,
    dark: bool,
}
impl Canvas<'_> {
    fn beam(&self, from: &Node<'_>, to: &Node<'_>, i: usize, rail: usize) {
        let first = from.kind == Kind::Leader;
        let start = from.point + vec2(0., self.radius + if first { 2. } else { 34. });
        let end = to.point - vec2(0., self.radius + 2.);
        let pending = matches!(to.status, Status::Pending | Status::Skipped);
        let active = to.status == Status::Running;
        let returning = to.kind == Kind::Output;
        let tool = to.kind == Kind::Tool;
        let verify = to.checking();
        let span = (end.y - start.y).max(0.);
        let skipped = to.row > from.row + 1;
        let margin = 5. + rail.min(4) as f32 * 8.;
        let side = if to.point.x + from.point.x > 2. * self.r.center().x {
            self.r.right() - margin
        } else {
            self.r.left() + margin
        };
        let t = self.time;
        let smooth = ease;
        let power = to.fx.power;
        let fade = smooth(from.fx.fade.min(to.fx.fade));
        let phase = i as f32 * 1.54;
        let pos = |u: f32| {
            let x = if skipped {
                let fraction = (53. / span.max(1.)).min(0.38);
                start.x
                    + (side - start.x) * smooth(u / fraction)
                    + (end.x - side) * smooth((u - 1. + fraction) / fraction)
            } else {
                start.x + (end.x - start.x) * smooth(u)
            };
            let bend = if skipped { 1.8 } else { 1.4 + 5.2 * power };
            let wave = (u * PI).sin()
                * bend
                * (u * TAU * (if verify { 3. } else { 1.45 }) - t * 3.6 + phase).sin();
            pos2(x + wave, start.y + span * u)
        };
        let weight = fade
            * if pending {
                if self.dark { 0.32 } else { 0.46 }
            } else {
                let rest = if self.dark { 0.49 } else { 0.65 };
                rest + (1. - rest) * power
            };
        let receiver = if pending && returning {
            from.tint
        } else {
            to.tint
        };
        let age = to.fx.age;
        let first_pulse = age <= 0.35;
        // All incoming paths meet at the same instant, regardless of length.
        let packet = if first_pulse {
            smooth(age / 0.35)
        } else {
            let speed = if tool {
                1.38
            } else if returning {
                1.07
            } else {
                0.84
            };
            ((age - 0.35) * speed).fract()
        };
        let pulse = if active && self.moving {
            if first_pulse {
                1.
            } else {
                power * (0.65 + 0.35 * (packet * PI).sin())
            }
        } else {
            0.
        };
        let segments = if skipped { 112 } else { 72 };
        let mut mesh = Mesh::default();
        mesh.reserve_vertices((segments + 1) * 5);
        mesh.reserve_triangles(segments * 8);
        let mut prev = start;
        for j in 0..=segments {
            let u = j as f32 / segments as f32;
            let here = pos(u);
            let next = pos(((j + 1) as f32 / segments as f32).min(1.));
            let normal = (next - prev).normalized().rot90();
            prev = here;
            let distance = packet - u;
            let trace = if distance < 0. {
                (1. + distance * 27.).max(0.)
            } else {
                (1. - distance * 3.6).max(0.).powi(2)
            };
            let energy = trace * pulse;
            let ink = from.tint.lerp_to_gamma(
                receiver,
                smooth(if returning { u * 1.45 - 0.42 } else { u * 1.5 }),
            );
            let width = 1. + power * 0.9 + energy * 2.2;
            let gap = if (pending || tool) && (u * span / 10.).fract() < 0.29 {
                0.15
            } else {
                1.
            };
            let col = ink.gamma_multiply(weight * gap);
            let light = ink
                .lerp_to_gamma(
                    Color32::WHITE,
                    if self.dark {
                        0.16 + energy * 0.8
                    } else {
                        energy * 0.32
                    },
                )
                .gamma_multiply(weight * gap);
            let edge = col.gamma_multiply(0.16 + power * 0.2 + energy * 0.12);
            let idx = mesh.vertices.len() as u32;
            for (off, pigment) in [
                (-width - 5., Color32::TRANSPARENT),
                (-width, edge),
                (0., light),
                (width, edge),
                (width + 5., Color32::TRANSPARENT),
            ] {
                mesh.colored_vertex(here + normal * off, pigment);
            }
            if j > 0 {
                for k in idx..idx + 4 {
                    mesh.add_triangle(k - 5, k, k + 1);
                    mesh.add_triangle(k - 5, k + 1, k - 4);
                }
            }
        }
        self.p.add(Shape::mesh(mesh));
        if pulse > 0. {
            let pt = pos(packet);
            let glow = from.tint.lerp_to_gamma(receiver, smooth(packet));
            let light = pulse * (0.35 + 0.65 * fade);
            self.p
                .circle_filled(pt, 7.5, glow.gamma_multiply(0.18 * light));
            self.p
                .circle_filled(pt, 4., glow.gamma_multiply(0.5 * light));
            self.p.circle_filled(
                pt,
                2.35,
                glow.lerp_to_gamma(Color32::WHITE, 0.85)
                    .gamma_multiply(light),
            );
        }
    }
    fn node(&self, n: &Node<'_>, width: f32) {
        let p = self.p;
        let power = n.fx.power;
        let arrival = n.fx.arrival;
        let fade = ease(n.fx.fade);
        let r = self.radius * (0.92 + 0.08 * fade + 0.075 * arrival);
        let c = n.point;
        let fg = color(self.dark, 0x1f1f1c, 0xf2f2ef);
        let muted = color(self.dark, 0x585a59, 0xbdbdb7);
        let bg = color(self.dark, 0xf5f5f2, 0x1a1a18);
        let active = n.status == Status::Running;
        let pending = matches!(n.status, Status::Pending | Status::Skipped);
        let lead = n.kind == Kind::Leader;
        let tool = n.kind == Kind::Tool;
        let ink = match n.status {
            Status::Failed => color(self.dark, 0xbc3026, 0xff7171),
            Status::Stopped | Status::Skipped => muted,
            Status::Done if n.kind == Kind::Output => color(self.dark, 0x158355, 0x58d599),
            _ => n.tint,
        };
        let angle = n.fx.angle;
        let base = fade * if pending { 0.45 } else { 1. };
        if arrival > 0.01 {
            let spread = r * (1.03 + 0.43 * (1. - arrival));
            p.circle_stroke(
                c,
                spread,
                Stroke::new(1.7_f32, ink.gamma_multiply(arrival * 0.68)),
            );
        }
        if power > 0.01 || lead || arrival > 0.01 {
            for j in (1..=4).rev() {
                let intensity = (if lead { 0.03 } else { 0. }) + 0.063 * power + 0.045 * arrival;
                p.circle_filled(c, r * (1. + j as f32 * 0.16), ink.gamma_multiply(intensity));
            }
        }
        p.circle_filled(c, r, bg);
        p.circle_filled(c, r, ink.gamma_multiply(0.083 * base));
        p.circle_stroke(
            c,
            r,
            Stroke::new(1.3_f32, ink.gamma_multiply(base * (0.74 - power * 0.28))),
        );
        if power > 0.01 {
            // Two travelling arcs, with counter-rotation during verification.
            for j in 0..2 {
                let dir = if j == 1 && n.checking() { -1. } else { 1. };
                let point = |u: f32| {
                    let a = angle * dir + j as f32 * PI - u * 2.58 * dir;
                    let ripple = 0.11 * (a * 3. + angle + j as f32).sin()
                        + 0.055 * (a * 5. - angle * 2.).sin();
                    c + Vec2::angled(a) * r * (1.03 + ripple)
                };
                let orbit: Vec<_> = (0..=45).map(|k| point(k as f32 / 45.)).collect();
                p.add(Shape::line(
                    orbit.clone(),
                    Stroke::new(5.5_f32 + arrival * 2., ink.gamma_multiply(0.18 * power)),
                ));
                p.add(Shape::line(
                    orbit,
                    Stroke::new(1.9_f32, ink.gamma_multiply(power)),
                ));
                p.circle_filled(
                    point(0.),
                    2.55,
                    ink.lerp_to_gamma(Color32::WHITE, 0.64)
                        .gamma_multiply(power),
                );
            }
        }
        let marker = if self.dark {
            ink.lerp_to_gamma(fg, 0.2)
        } else {
            ink.lerp_to_gamma(fg, 0.28)
        };
        let pen = Stroke::new(2_f32, marker);
        if n.status == Status::Failed {
            for d in [vec2(4., 4.), vec2(4., -4.)] {
                p.line_segment([c - d, c + d], pen);
            }
        } else if lead {
            p.text(
                c,
                Align2::CENTER_CENTER,
                "★",
                FontId::proportional(r * 1.12),
                marker,
            );
        } else if n.status == Status::Done {
            p.add(Shape::line(
                vec![c + vec2(-5.3, 0.), c + vec2(-1.6, 4.), c + vec2(6., -4.)],
                pen,
            ));
        } else if matches!(n.status, Status::Stopped | Status::Skipped)
            || n.step
                .is_some_and(|s| matches!(s.phase, Phase::Approval(_) | Phase::Delay))
        {
            for x in [-2.7, 2.7] {
                p.rect_filled(
                    Rect::from_center_size(c + vec2(x, 0.), vec2(2.4, 10.)),
                    1,
                    marker,
                );
            }
        } else if n.kind == Kind::Script {
            p.text(
                c,
                Align2::CENTER_CENTER,
                "</>",
                FontId::monospace(r * 0.72),
                marker,
            );
        } else if tool {
            let points = (0..6)
                .map(|i| c + Vec2::angled(i as f32 * TAU / 6.) * r * 0.48)
                .collect();
            p.add(Shape::closed_line(points, pen));
            p.circle_filled(c, 2., marker);
        } else if let Some(num) = n.number() {
            p.text(
                c,
                Align2::CENTER_CENTER,
                num.to_string(),
                bold(13.),
                if pending { muted } else { fg },
            );
        } else {
            for i in -1..=1 {
                p.circle_filled(
                    c + vec2(i as f32 * 5., 0.),
                    1.65,
                    if pending { muted } else { marker },
                );
            }
        }
        let text = |label: &str, y: f32, font: FontId, ink: Color32| {
            let mut line = text::LayoutJob::simple_singleline(label.to_owned(), font, ink);
            line.wrap = text::TextWrapping::truncate_at_width((width - 5.).max(1.));
            let g = p.layout_job(line);
            p.galley(pos2(c.x - g.size().x / 2., y - g.size().y / 2.), g, ink);
        };
        let small = width < 104.;
        let title = if small { 11.5 } else { 13. };
        let caption = if lead {
            c.y - self.radius - 27.
        } else {
            c.y + self.radius + 12.
        };
        let sub = if lead {
            c.y - self.radius - 13.
        } else {
            c.y + self.radius + 26.
        };
        text(
            n.caption,
            caption,
            bold(title),
            if pending { muted } else { fg }.gamma_multiply(0.4 + fade * 0.6),
        );
        let counterpart;
        let detail = if n.caption == n.detail
            || pending && n.kind != Kind::Output
            || matches!(n.status, Status::Failed | Status::Stopped)
        {
            status_name(n.status)
        } else if n.checking()
            && let Some(s) = n.step
            && let [other] = s.after.as_slice()
        {
            counterpart = trf("Kontrola #{}", &[&(other)]);
            &counterpart
        } else {
            n.detail
        };
        text(
            detail,
            sub,
            FontId::proportional(if small { 10.5 } else { 11.5 }),
            if active || n.status == Status::Failed {
                marker
            } else {
                muted
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scripts_take_yellow_right_hand_nodes_and_keep_dependencies() {
        let mut panel = Panel::default();
        panel.preview("branch");
        let mut view = panel.preview.unwrap();
        let data = Arc::make_mut(&mut view.steps);
        for (step, name) in data[1..3].iter_mut().zip(["/words", "/sum"]) {
            step.script = Some(name.into());
            step.model = None;
        }
        let graph = layout(&view, None, true);
        let scripts = graph
            .nodes
            .iter()
            .filter(|n| n.kind == Kind::Script)
            .collect::<Vec<_>>();
        assert_eq!(scripts.len(), 2);
        assert_ne!(scripts[0].row, scripts[1].row);
        for node in scripts {
            assert_eq!(node.tint, Color32::from_rgb(255, 214, 51));
            let row = graph
                .nodes
                .iter()
                .filter(|n| n.row == node.row)
                .collect::<Vec<_>>();
            assert!(node.column(row.len() - 1, row.len()).0 > 0.7);
            assert!(node.caption.starts_with('/'));
            assert_eq!(node.parents, [0]);
        }
        let reducer = graph.nodes.iter().find(|n| n.number() == Some(4)).unwrap();
        assert_eq!(
            reducer
                .parents
                .iter()
                .map(|&i| graph.nodes[i].caption)
                .collect::<Vec<_>>(),
            ["/words", "/sum"]
        );
    }
    #[test]
    fn rows_follow_waves_not_plan_order() {
        let mut panel = Panel::default();
        panel.preview("branch");
        let mut view = panel.preview.unwrap();
        let data = Arc::make_mut(&mut view.steps);
        data.swap(2, 4);
        let map = layout(&view, None, true);
        assert_eq!(map.rows, 4);
        assert_eq!(
            map.nodes.iter().map(|n| n.row).collect::<Vec<_>>(),
            [0, 1, 1, 1, 2, 3]
        );
        assert_eq!(map.nodes[4].parents, [1, 2]);
        assert_eq!(map.nodes[5].parents, [3, 4]);
        assert_eq!(map.nodes[4].status, Status::Pending);
        assert!(map.nodes[1..4].iter().all(|n| n.status == Status::Running));
        assert_eq!(map.nodes[3].tint, orbit::color_for(3, "gpt-oss:20b", true));
        let p = layout(&view, Some(1), false);
        assert!(p.nodes[1..].iter().all(|n| n.status == Status::Pending));
    }
    #[test]
    fn one_independent_branch_and_one_final_node() {
        let mut panel = Panel::default();
        panel.preview("review");
        let view = panel.preview.unwrap();
        let g = layout(&view, None, true);
        assert_eq!(g.nodes[4].parents, [0]);
        assert_eq!(g.nodes[5].parents, [1, 2, 3, 4]);
        assert_eq!(g.nodes[5].status, Status::Running);
        assert_eq!(g.nodes[5].caption, g.nodes[0].caption);
    }
    #[test]
    fn compacted_tool_calls_still_reach_output() {
        let trace = Trace::start();
        for _ in 0..15 {
            trace
                .begin(Phase::Tool("Playwright · čtení"), &V::Null)
                .finish(true);
        }
        let view = trace.snapshot().unwrap();
        let g = layout(&view, None, true);
        assert_eq!(g.rows, 3);
        assert_eq!(g.nodes[2].parents, [1]);
        assert_eq!(view.steps.len(), 15);
        trace.begin(Phase::Tool("Graphify"), &V::Null).finish(true);
        let next = trace.snapshot().unwrap();
        let g = layout(&next, None, true);
        assert_eq!(g.rows, 4);
        assert!(g.nodes[1].caption.starts_with("Playwright"));
        assert_eq!(g.nodes[2].caption, "Graphify");
        assert_eq!(g.nodes[3].parents, [2]);
    }
}

#[cfg(test)]
#[test]
fn pair_checks_other_answer_and_retry_keeps_same_position() {
    let pair = Scene::Pair.snapshot();
    let graph = layout(&pair, Some(4), true);
    assert_eq!(graph.nodes[3].parents, [2]);
    assert_eq!(graph.nodes[4].parents, [1]);
    assert_eq!(graph.nodes[3].caption, graph.nodes[1].caption);
    assert_eq!(graph.nodes[4].caption, graph.nodes[2].caption);
    assert!(
        graph.nodes[3..5]
            .iter()
            .all(|n| n.checking() && n.status == Status::Running)
    );
    assert_eq!(graph.nodes.last().unwrap().parents, [3, 4]);
    let retry = Scene::Retry.snapshot();
    let before = layout(&retry, Some(2), true);
    let after = layout(&retry, Some(3), true);
    assert_eq!(before.nodes.len(), after.nodes.len());
    assert_eq!(before.nodes[1].row, after.nodes[1].row);
    assert_ne!(before.nodes[1].tint, after.nodes[1].tint);
}
