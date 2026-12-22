//! Live usage from provider events. Keep the estimates out of the billing log.
use crate::{V, s};
use std::fs::File;
use std::sync::{Arc, Mutex};

/// One desktop turn. No history, diagnostics or worker can subscribe by model name.
#[derive(Clone, Default)]
pub struct AnswerPreview(Option<Arc<Mutex<String>>>);

impl AnswerPreview {
    pub fn start() -> Self {
        Self(Some(Arc::default()))
    }

    pub fn text(&self) -> Option<String> {
        let text = self.0.as_ref()?.lock().ok()?;
        (!text.is_empty()).then(|| text.clone())
    }

    pub(crate) fn reset(&self) {
        if let Some(inner) = &self.0
            && let Ok(mut text) = inner.lock()
        {
            text.clear();
        }
    }

    fn event(&self, service: &str, v: &V) {
        let Some(inner) = &self.0 else { return };
        // Explicitly whitelist public answer deltas. Never forward reasoning,
        // arguments, tool results, usage, error messages or command output.
        let delta = match service {
            "local" => s(&v["response"]),
            "groq" => s(&v["choices"][0]["delta"]["content"]),
            "claude"
                if v["event"]["type"] == "content_block_delta"
                    && v["event"]["delta"]["type"] == "text_delta" =>
            {
                s(&v["event"]["delta"]["text"])
            }
            "copilot" if v["type"] == "assistant.message_delta" => s(&v["data"]["deltaContent"]),
            _ => return,
        };
        if !delta.is_empty()
            && let Ok(mut text) = inner.lock()
        {
            let remaining = (64 * 1024usize).saturating_sub(text.len());
            text.push_str(&delta[..delta.floor_char_boundary(remaining.min(delta.len()))]);
        }
    }
}

#[derive(Default)]
pub(crate) struct Meter {
    preview: AnswerPreview,
    prompt: u64,
    chars: u64,
    reported: u64,
    previous: u64,
    offset: u64,
    pending: Vec<u8>,
}
fn n(v: &V) -> u64 {
    v.as_u64().unwrap_or_default()
}
fn chars(v: &V) -> u64 {
    s(v).chars().count() as u64
}
fn usage(u: &V) -> u64 {
    n(&u["input_tokens"])
        + n(&u["output_tokens"])
        + n(&u["cache_read_input_tokens"])
        + n(&u["cache_creation_input_tokens"])
}
impl Meter {
    pub fn preview(mut self, preview: Option<&AnswerPreview>) -> Self {
        if let Some(preview) = preview {
            preview.reset();
            self.preview = preview.clone();
        }
        self
    }
    pub fn new(prompt: &str) -> Self {
        Self {
            prompt: (prompt.chars().count() as u64).div_ceil(4),
            ..Default::default()
        }
    }
    pub fn total(&self) -> u64 {
        self.previous + self.reported.max(self.prompt + self.chars.div_ceil(4))
    }
    // Never disturb the shared file cursor of the subprocess. Retain incomplete UTF-8/JSON lines.
    pub fn poll(&mut self, out: &File, service: &str) {
        let mut buf = [0; 16384];
        for _ in 0..64 {
            let Ok(size) = crate::system::read_at(out, &mut buf, self.offset) else {
                break;
            };
            if size == 0 {
                break;
            }
            self.offset += size as u64;
            for part in buf[..size].split_inclusive(|&c| c == b'\n') {
                if self.pending.len() < 2 * 1024 * 1024 {
                    self.pending.extend_from_slice(part);
                }
                if part.ends_with(b"\n") {
                    let payload = self.pending.strip_prefix(b"data:").unwrap_or(&self.pending);
                    if let Ok(v) = serde_json::from_slice::<V>(payload) {
                        self.event(service, &v);
                    }
                    self.pending.clear();
                }
            }
            if size < buf.len() {
                break;
            }
        }
    }
    pub fn event(&mut self, service: &str, v: &V) {
        self.preview.event(service, v);
        let kind = s(&v["type"]);
        match service {
            "groq" => {
                let delta = &v["choices"][0]["delta"];
                self.chars += chars(&delta["content"]) + chars(&delta["reasoning"]);
                self.reported = self
                    .reported
                    .max(n(&v["usage"]["total_tokens"]))
                    .max(n(&v["x_groq"]["usage"]["total_tokens"]));
            }
            "local" => {
                self.chars += chars(&v["response"]) + chars(&v["thinking"]);
                self.reported = n(&v["prompt_eval_count"]) + n(&v["eval_count"]);
            }
            "claude" => {
                let ev = &v["event"];
                match s(&ev["type"]) {
                    "message_start" => {
                        if self.reported > 0 || self.chars > 0 {
                            self.previous = self.total();
                            self.chars = 0;
                            self.prompt = 0;
                        }
                        let u = &ev["message"]["usage"];
                        self.prompt = self
                            .prompt
                            .max(usage(u).saturating_sub(n(&u["output_tokens"])));
                        self.reported = usage(u);
                    }
                    "content_block_delta" => {
                        let d = &ev["delta"];
                        self.chars +=
                            chars(&d["text"]) + chars(&d["thinking"]) + chars(&d["partial_json"]);
                    }
                    "message_delta" => {
                        self.reported = self.prompt + n(&ev["usage"]["output_tokens"])
                    }
                    _ if kind == "assistant" => {
                        self.reported = self.reported.max(usage(&v["message"]["usage"]))
                    }
                    _ => {}
                }
            }
            "chatgpt" => match kind {
                "item.completed" => {
                    let it = &v["item"];
                    self.chars += chars(&it["text"])
                        + chars(&it["command"])
                        + chars(&it["aggregated_output"]);
                }
                "turn.completed" => self.reported = usage(&v["usage"]),
                _ => {}
            },
            "copilot" => match kind {
                "assistant.message_delta" => self.chars += chars(&v["data"]["deltaContent"]),
                "assistant.usage" => {
                    self.reported += n(&v["data"]["inputTokens"]) + n(&v["data"]["outputTokens"])
                }
                _ => {}
            },
            "gemini" => {
                if kind == "message" && v["role"] == "assistant" {
                    self.chars += chars(&v["content"]);
                }
                self.reported = self.reported.max(usage(&v["result"]["usage"]));
            }
            _ => {}
        }
    }
}

#[test]
fn only_answer_deltas_for_the_current_turn_are_visible() {
    let stream = AnswerPreview::start();
    let mut meter = Meter::new("").preview(Some(&stream));
    meter.event("local", &crate::json!({"thinking":"private"}));
    meter.event("claude",&crate::json!({"event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"secret"}}}));
    meter.event("chatgpt",&crate::json!({"type":"item.completed","item":{"type":"command_execution","aggregated_output":"secret"}}));
    assert!(stream.text().is_none());
    meter.event("claude",&crate::json!({"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Vý"}}}));
    meter.event(
        "local",
        &crate::json!({"response":"sle","thinking":"private"}),
    );
    meter.event(
        "groq",
        &crate::json!({"choices":[{"delta":{"content":"de","reasoning":"private"}}]}),
    );
    meter.event(
        "copilot",
        &crate::json!({"type":"assistant.message_delta","data":{"deltaContent":"k"}}),
    );
    assert_eq!(stream.text().as_deref(), Some("Výsledek"));
    let _next_attempt = Meter::new("").preview(Some(&stream));
    assert!(stream.text().is_none());
    Meter::new("").event("local", &crate::json!({"response":"worker"}));
    assert!(stream.text().is_none());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;
    #[test]
    fn complete_lines_only() -> crate::Result<()> {
        let mut out = tempfile::tempfile()?;
        let mut meter = Meter::new("ahoj");
        write!(
            out,
            "{}\n{{\"response\":\"žlu",
            json!({"model":"metadata longer than actual message"})
        )?;
        meter.poll(&out, "local");
        assert_eq!(meter.total(), 1);
        writeln!(out, "ťoučký\"}}")?;
        meter.poll(&out, "local");
        meter.poll(&out, "local");
        assert_eq!(meter.total(), 4); // 4 input characters and 9 output characters, rounded separately.
        Ok(())
    }
    #[test]
    fn partial_usage_is_not_added_twice() {
        let mut meter = Meter::new("ahoj");
        for event in [
            json!({"type":"message_start","message":{"usage":{"input_tokens":10,"cache_read_input_tokens":12}}}),
            json!({"type":"content_block_delta","delta":{"text":"abcd"}}),
            json!({"type":"message_delta","usage":{"output_tokens":4}}),
        ] {
            meter.event("claude", &json!({"event":event}));
        }
        assert_eq!(meter.total(), 26);
        meter.event(
            "claude",
            &json!({"type":"assistant","message":{"usage":{"input_tokens":22,"output_tokens":4}}}),
        );
        assert_eq!(meter.total(), 26);
    }
}
