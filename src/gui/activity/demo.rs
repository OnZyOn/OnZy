//! Examples use the same event format and playback controls as a real run.
//! No provider, account, task queue or persistent data is touched.
use super::*;
use onzy::lang::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Scene {
    Split,
    Pair,
    Tools,
    Independent,
    Retry,
}
impl Scene {
    pub(super) const ALL: [Self; 5] = [
        Self::Split,
        Self::Pair,
        Self::Tools,
        Self::Independent,
        Self::Retry,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Split => tr("Rozdělení práce"),
            Self::Pair => tr("Vzájemná kontrola"),
            Self::Tools => tr("Nástroje"),
            Self::Independent => tr("Druhý názor"),
            Self::Retry => tr("Náhradní model"),
        }
    }

    pub(super) fn snapshot(self) -> Snapshot {
        let model = |service: &str, id: &str| Model {
            provider: service.into(),
            name: id.into(),
        };
        let opus = model("claude", "opus");
        let sonnet = model("claude", "sonnet");
        let sol = model("chatgpt", "gpt-6.2-sol");
        let gemini = model("gemini", "gemini-helium-medium");
        let local = model("local", "gpt-oss:20b");
        let leader = match self {
            Self::Pair => model("chatgpt", "gpt-6.3-astra"),
            Self::Independent => model("gemini", "gemini-4-hydrogen-medium"),
            Self::Retry => sol.clone(),
            _ => opus,
        };
        let mut view = Trace::start().snapshot().unwrap();
        view.leader = Some(leader.clone());
        let mut steps = Vec::new();
        let mut add = |phase, who: Option<&Model>, start, end, batch, after: &[usize]| {
            steps.push(Step {
                script: match phase {
                    Phase::Work(4, "Skripty") => Some("/words".into()),
                    Phase::Work(5, "Skripty") => Some("/sum".into()),
                    _ => None,
                },
                id: steps.len() as u64 + 1,
                phase,
                model: who.cloned(),
                status: Status::Done,
                start: Duration::from_secs(start),
                end: Some(Duration::from_secs(end)),
                batch,
                after: after.to_vec(),
            });
        };
        add(Phase::Plan, Some(&leader), 0, 4, 0, &[]);
        let review = match self {
            Self::Split => {
                add(Phase::Work(1, "Programování"), Some(&sol), 4, 8, 1, &[]);
                add(Phase::Work(2, "Analýza"), Some(&gemini), 4, 9, 1, &[]);
                add(Phase::Work(3, "Psaní"), Some(&local), 4, 10, 1, &[]);
                add(Phase::Work(4, "Skripty"), None, 4, 6, 1, &[]);
                add(Phase::Work(5, "Skripty"), None, 4, 7, 1, &[]);
                add(
                    Phase::Work(6, "Kontrola"),
                    Some(&model("local", "ministral-3:3b")),
                    11,
                    13,
                    2,
                    &[1, 2, 4, 5],
                );
                14
            }
            Self::Pair => {
                add(Phase::Work(1, "Analýza"), Some(&sonnet), 4, 8, 1, &[]);
                add(Phase::Work(2, "Analýza"), Some(&gemini), 4, 8, 1, &[]);
                // Two finished answers cross. Neither verifier waits on the
                // other verifier, so this is not a cyclic dependency.
                add(Phase::Work(3, "Kontrola"), Some(&sonnet), 8, 13, 2, &[2]);
                add(Phase::Work(4, "Kontrola"), Some(&gemini), 8, 13, 2, &[1]);
                13
            }
            Self::Tools => {
                add(Phase::Tool("Playwright · čtení"), None, 4, 6, 0, &[]);
                add(Phase::Tool("Graphify"), None, 6, 9, 0, &[]);
                add(Phase::Answer, Some(&local), 9, 15, 0, &[]);
                15
            }
            Self::Independent => {
                add(Phase::Work(1, "Analýza"), Some(&local), 4, 9, 1, &[]);
                add(Phase::Work(2, "Analýza"), Some(&sol), 4, 9, 1, &[]);
                add(
                    Phase::Work(3, "Analýza"),
                    Some(&model("copilot", "auto")),
                    4,
                    9,
                    1,
                    &[],
                );
                add(Phase::Independent, Some(&sonnet), 9, 16, 0, &[]);
                16
            }
            Self::Retry => {
                add(Phase::Work(1, "Analýza"), Some(&gemini), 4, 6, 1, &[]);
                add(Phase::Work(1, "Analýza"), Some(&local), 6, 10, 1, &[]);
                10
            }
        };
        add(Phase::Review, Some(&leader), review, review + 3, 0, &[]);
        if self == Self::Retry {
            steps[1].status = Status::Failed;
        }
        view.steps = Arc::new(steps);
        view.end = Some(Duration::from_secs(review + 3));
        view.status = Status::Done;
        view
    }
}

impl Panel {
    pub(super) fn play_demo(&mut self, scene: Scene, now: f64) {
        let view = scene.snapshot();
        self.viewed = Some(view.born);
        self.preview = Some(view);
        self.demo = Some(scene);
        self.details = false;
        self.selected = Some(1);
        self.advance = Some(now + 1.55);
    }

    pub(super) fn picker(&mut self, ui: &mut Ui, current: Scene, busy: bool) -> bool {
        let mut scene = current;
        let close = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                ui.small(tr("Ukázka"))
                    .on_hover_text(tr("Zkušební data bez volání služeb a spotřeby tokenů."));
                ComboBox::from_id_salt("activity-demo")
                    .selected_text(RichText::new(current.label()).size(12.))
                    .width((ui.available_width() - 54.).clamp(115., 153.))
                    .show_ui(ui, |ui| {
                        for item in Scene::ALL {
                            ui.selectable_value(&mut scene, item, item.label());
                        }
                    });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.small_button(tr("Zavřít")).clicked()
                })
                .inner
            })
            .inner;
        if close || busy {
            self.demo = None;
            self.preview = None;
            self.advance = None;
            self.selected = None;
        } else if current != scene {
            self.play_demo(scene, ui.input(|i| i.time));
        } else {
            return false;
        }
        ui.ctx().request_repaint();
        true
    }
}
