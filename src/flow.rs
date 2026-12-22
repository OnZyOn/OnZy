//! One short-lived execution trace per run. Never record prompts, tool arguments,
//! file paths, URLs, credentials or responses. A snapshot never blocks a provider.
use crate::{V, list, s};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CAPACITY: usize = 160;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Model {
    pub provider: String,
    pub name: String,
}
impl Model {
    fn read(value: &V) -> Option<Self> {
        let name = s(&value["model"]);
        (!name.is_empty()).then(|| Self {
            provider: s(&value["provider"]).chars().take(24).collect(),
            name: name.chars().filter(|c| !c.is_control()).take(100).collect(),
        })
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Phase {
    Plan,
    Work(usize, &'static str),
    Answer,
    Independent,
    Review,
    Test,
    Tool(&'static str),
    Approval(&'static str),
    Delay,
    Restored(usize),
}
impl Phase {
    pub fn label(self) -> &'static str {
        crate::lang::tr(match self {
            Self::Plan => "Rozdělení úkolu",
            Self::Work(_, kind) => kind,
            Self::Answer => "Odpověď",
            Self::Independent => "Nezávislé řešení",
            Self::Review => "Závěrečná kontrola",
            Self::Test => "Zkouška spojení",
            Self::Tool(label) | Self::Approval(label) => label,
            Self::Delay => "Odložený start",
            Self::Restored(_) => "Obnoveno",
        })
    }
    pub fn number(self) -> Option<usize> {
        match self {
            Self::Work(n, _) | Self::Restored(n) => Some(n),
            _ => None,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    Running,
    Done,
    Failed,
    Stopped,
    Skipped,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub id: u64,
    pub script: Option<String>,
    pub phase: Phase,
    pub model: Option<Model>,
    pub after: Vec<usize>,
    pub batch: usize,
    pub start: Duration,
    pub end: Option<Duration>,
    pub status: Status,
}
#[derive(Clone)]
pub struct Snapshot {
    pub born: Instant,
    pub leader: Option<Model>,
    pub steps: Arc<Vec<Step>>,
    pub status: Status,
    pub end: Option<Duration>,
    pub dropped: usize,
    serial: u64,
}
impl Snapshot {
    fn insert(
        &mut self,
        phase: Phase,
        model: Option<Model>,
        status: Status,
        after: Vec<usize>,
        batch: usize,
    ) -> u64 {
        let rows = Arc::make_mut(&mut self.steps);
        if rows.len() == CAPACITY {
            // Evict old terminal events only. Never lose an open span's handle.
            let Some(i) = rows.iter().position(|e| e.end.is_some()) else {
                return 0;
            };
            rows.remove(i);
            self.dropped += 1;
        }
        self.serial += 1;
        let start = self.born.elapsed();
        rows.push(Step {
            id: self.serial,
            script: None,
            phase,
            model,
            after,
            batch,
            start,
            end: (status == Status::Done).then_some(start),
            status,
        });
        self.serial
    }
    pub fn elapsed(&self) -> Duration {
        self.end.unwrap_or_else(|| self.born.elapsed())
    }
}

/// Clones share a single run, including scoped worker threads. A default trace
/// is disabled, so the CLI and simulated providers cannot leak into a live run.
#[derive(Clone, Default)]
pub struct Trace(Option<Arc<Mutex<Snapshot>>>);
impl Trace {
    pub fn start() -> Self {
        Self(Some(Arc::new(Mutex::new(Snapshot {
            born: Instant::now(),
            leader: None,
            steps: Arc::default(),
            status: Status::Running,
            end: None,
            dropped: 0,
            serial: 0,
        }))))
    }
    pub fn snapshot(&self) -> Option<Snapshot> {
        self.0.as_ref()?.lock().ok().map(|view| view.clone())
    }
    fn change(&self, edit: impl FnOnce(&mut Snapshot)) {
        if let Some(inner) = &self.0
            && let Ok(mut view) = inner.lock()
            && view.end.is_none()
        {
            edit(&mut view)
        }
    }
    pub(crate) fn leader(&self, model: &V) {
        self.change(|v| v.leader = Model::read(model));
    }
    pub fn script(&self, key: &str) -> Span {
        let mut id = 0;
        self.change(|v| {
            id = v.insert(Phase::Tool("Skripty"), None, Status::Running, vec![], 0);
            if id != 0
                && let Some(step) = Arc::make_mut(&mut v.steps).last_mut()
            {
                step.script = script_label(key);
            }
        });
        Span {
            trace: self.clone(),
            id,
        }
    }
    pub(crate) fn schedule(&self, steps: &[V], workers: &[V], results: &[V], width: usize) {
        self.change(|v| {
            // Derive the visual rows with the same scheduler as execution. This
            // also reserves separate rows for workers sharing a local device.
            let mut ready = results
                .iter()
                .map(|r| if r.is_null() { V::Null } else { V::Bool(true) })
                .collect::<Vec<_>>();
            let mut batches = vec![0; steps.len()];
            for batch in 1..=steps.len() {
                let next = crate::routing::wave(steps, &ready, workers, width);
                if next.is_empty() {
                    break;
                }
                for i in next {
                    batches[i] = batch;
                    ready[i] = V::Bool(true);
                }
            }
            for (i, node) in steps.iter().enumerate() {
                let restored = !results[i].is_null();
                let script = script_label(s(&node["script"]))
                    .or_else(|| script_label(s(&results[i]["script"])));
                let who = if script.is_some() {
                    None
                } else if restored {
                    Some(&results[i]["model"])
                } else {
                    node["assigned"]
                        .as_u64()
                        .and_then(|n| workers.get(n as usize))
                };
                let deps = list(&node["dependsOn"])
                    .iter()
                    .filter_map(V::as_u64)
                    .map(|d| d as usize + 1)
                    .collect();
                let phase = if restored {
                    Phase::Restored(i + 1)
                } else if script.is_some() {
                    Phase::Work(i + 1, "Skripty")
                } else {
                    work(i + 1, s(&node["kind"]))
                };
                let id = v.insert(
                    phase,
                    who.and_then(Model::read),
                    if restored {
                        Status::Done
                    } else {
                        Status::Pending
                    },
                    deps,
                    batches[i],
                );
                if id != 0
                    && let Some(step) = Arc::make_mut(&mut v.steps).last_mut()
                {
                    step.script = script;
                }
            }
        });
    }
    pub fn begin(&self, phase: Phase, model: &V) -> Span {
        let mut id = 0;
        self.change(|v| {
            let model = Model::read(model);
            let mut after = Vec::new();
            let mut batch = 0;
            if let Phase::Work(..) = phase
                && let Some(previous) = v.steps.iter().rposition(|e| e.phase == phase)
            {
                let row = &mut Arc::make_mut(&mut v.steps)[previous];
                if row.status == Status::Pending {
                    row.status = Status::Running;
                    row.model = model;
                    row.start = v.born.elapsed();
                    id = row.id;
                    return;
                }
                after.clone_from(&row.after);
                batch = row.batch;
            }
            id = v.insert(phase, model, Status::Running, after, batch);
        });
        Span {
            trace: self.clone(),
            id,
        }
    }
    pub fn measure<T, E>(
        &self,
        phase: Phase,
        model: &V,
        op: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let span = self.begin(phase, model);
        let result = op();
        span.finish(result.is_ok());
        result
    }
    pub fn tool<T, E>(
        &self,
        name: &'static str,
        op: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        self.measure(Phase::Tool(name), &V::Null, op)
    }
    pub fn finish(&self, status: Status) {
        if !matches!(status, Status::Done | Status::Failed | Status::Stopped) {
            return;
        }
        self.change(|view| {
            let end = view.born.elapsed();
            view.end = Some(end);
            view.status = status;
            for step in Arc::make_mut(&mut view.steps)
                .iter_mut()
                .filter(|s| s.end.is_none())
            {
                step.status = if step.status == Status::Pending {
                    Status::Skipped
                } else if status == Status::Failed {
                    Status::Failed
                } else {
                    Status::Stopped
                };
                step.end = Some(end);
            }
        })
    }
}
fn script_label(key: &str) -> Option<String> {
    (!key.is_empty()
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_|".contains(&c)))
    .then(|| format!("/{}", &key[..key.len().min(128)]))
}
pub(crate) fn work(number: usize, kind: &str) -> Phase {
    Phase::Work(
        number,
        match kind {
            "coding" => "Programování",
            "writing" => "Psaní",
            "analysis" => "Analýza",
            _ => "Dílčí úkol",
        },
    )
}
#[must_use]
pub struct Span {
    trace: Trace,
    id: u64,
}
impl Span {
    pub fn finish(mut self, success: bool) {
        self.close(if success {
            Status::Done
        } else {
            Status::Failed
        });
    }
    fn close(&mut self, status: Status) {
        if self.id == 0 {
            return;
        }
        self.trace.change(|v| {
            if let Some(row) = Arc::make_mut(&mut v.steps)
                .iter_mut()
                .find(|row| row.id == self.id)
            {
                row.status = status;
                row.end = Some(v.born.elapsed());
            }
        });
        self.id = 0;
    }
}
impl Drop for Span {
    fn drop(&mut self) {
        self.close(Status::Stopped);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    #[test]
    fn concurrent_steps_distinguish_assignments_retries_and_resumes() {
        let run = Trace::start();
        let models = [
            json!({"model":"opus","provider":"claude","endpoint":"never-store"}),
            json!({"model":"gpt-6.2-sol","provider":"chatgpt"}),
        ];
        let plan = [
            json!({"assigned":0,"kind":"analysis","instructions":"never-store"}),
            json!({"assigned":1,"kind":"writing","dependsOn":[0]}),
            json!({"assigned":0,"kind":"coding","dependsOn":[0]}),
        ];
        run.schedule(
            &plan,
            &models,
            &[json!({"model":models[0]}), V::Null, V::Null],
            3,
        );
        let old = run.snapshot().unwrap();
        let barrier = std::sync::Barrier::new(3);
        std::thread::scope(|scope| {
            for i in [1, 2] {
                let b = &barrier;
                let r = &run;
                let phase = work(i + 1, s(&plan[i]["kind"]));
                let model = &models[i % 2];
                scope.spawn(move || {
                    let span = r.begin(phase, model);
                    b.wait();
                    b.wait();
                    span.finish(i == 1);
                });
            }
            barrier.wait();
            let during = run.snapshot().unwrap();
            barrier.wait();
            assert_eq!(
                during
                    .steps
                    .iter()
                    .filter(|s| s.status == Status::Running)
                    .count(),
                2
            );
            assert_eq!(during.steps[0].phase, Phase::Restored(1));
            assert_eq!(during.steps[1].after, [1]);
            assert_eq!(old.steps[1].status, Status::Pending);
        });
        run.begin(work(3, "coding"), &models[1]).finish(true);
        run.finish(Status::Done);
        let final_state = run.snapshot().unwrap();
        assert_eq!(final_state.steps[2].status, Status::Failed);
        assert_eq!(final_state.steps[3].after, [1]);
        assert_eq!(final_state.steps[3].status, Status::Done);
        assert_eq!(
            final_state.steps[3].model.as_ref().unwrap().name,
            "gpt-6.2-sol"
        );
        assert!(!format!("{:?}", final_state.steps).contains("never-store"));
        assert_eq!(final_state.elapsed(), final_state.end.unwrap());
    }
    #[test]
    fn disconnected_and_late_events_never_reanimate() {
        let run = Trace::start();
        let pending = run.begin(Phase::Answer, &V::Null);
        run.schedule(&[json!({"kind":"quick"})], &[], &[V::Null], 1);
        run.finish(Status::Failed);
        pending.finish(true);
        run.begin(Phase::Plan, &V::Null).finish(true);
        run.finish(Status::Done);
        let view = run.snapshot().unwrap();
        assert_eq!(view.steps.len(), 2);
        assert_eq!(view.status, Status::Failed);
        assert_eq!(view.steps[1].status, Status::Skipped);
        assert_eq!(view.steps[0].status, Status::Failed);
    }
    #[test]
    fn retention_is_bounded_even_when_nested() {
        let run = Trace::start();
        let outer = run.begin(Phase::Tool("Documents"), &V::Null);
        for _ in 0..(CAPACITY * 10) {
            run.begin(Phase::Answer, &V::Null).finish(true);
        }
        drop(outer);
        let v = run.snapshot().unwrap();
        assert_eq!(v.steps.len(), CAPACITY);
        assert_eq!(v.dropped, 9 * CAPACITY + 1);
        assert_eq!(v.steps[0].status, Status::Stopped);
        assert!(v.steps.iter().all(|e| e.end.is_some()));
    }
}
