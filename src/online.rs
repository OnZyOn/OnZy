//! Groq Cloud text models offered on the Free plan.
#[cfg(windows)]
use crate::win_keys::*;
use crate::{
    provider::{Live, Reply},
    *,
};
#[cfg(unix)]
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use std::{
    io::{Read, Seek, Write},
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const SERVICE: &str = "local.onzy.app.v04.groq";
const KEY: &str = "https://api.groq.com/openai/v1/models";
const CHAT: &str = "https://api.groq.com/openai/v1/chat/completions";

pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub use_for: &'static str,
}
pub const MODELS: &[Model] = &[
    Model {
        id: "openai/gpt-oss-120b",
        name: "GPT-OSS 120B",
        use_for: "Analýza a složité otázky",
    },
    Model {
        id: "qwen/qwen3.8-27b",
        name: "Qwen 3.8 27B",
        use_for: "Programování a vícejazyčný chat",
    },
    Model {
        id: "openai/gpt-oss-20b",
        name: "GPT-OSS 20B",
        use_for: "Rychlé odpovědi a shrnutí",
    },
];
pub fn lookup(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}
pub fn selected(settings: &V) -> impl DoubleEndedIterator<Item = &'static Model> + '_ {
    MODELS
        .iter()
        .filter(|m| list(&settings["onlineFree"]).iter().any(|id| id == m.id))
}
fn catalog_ids(data: &V) -> Result<Vec<&'static str>> {
    let rows = data["data"].as_array().ok_or("Neplatný katalog Groq.")?;
    Ok(MODELS
        .iter()
        .filter(|model| {
            rows.iter()
                .any(|v| v["id"] == model.id && v["active"] != false)
        })
        .map(|m| m.id)
        .collect())
}
pub fn available(settings: &V) -> Result<Vec<&'static str>> {
    let id = selected(settings)
        .next()
        .ok_or("Nejprve připojte model.")?
        .id;
    let data = request(&key(id)?, None, &AtomicBool::new(false))?;
    catalog_ids(&serde_json::from_str(&data)?)
}
/// A separate credential can be stored for each model.
pub fn verified(settings: &V, stop: &AtomicBool) -> Vec<String> {
    let mut by_key = std::collections::HashMap::new();
    let mut result = vec![];
    if !engine::permitted(settings, "groq") {
        return result;
    }
    for model in selected(settings) {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        if let Ok(secret) = key(model.id) {
            let available = by_key.entry(secret).or_insert_with_key(|token| {
                request(token, None, stop)
                    .and_then(|raw| catalog_ids(&serde_json::from_str(&raw)?))
                    .unwrap_or_default()
            });
            if available.contains(&model.id) {
                result.push(model.id.to_owned());
            }
        }
    }
    result
}
fn key(id: &str) -> Result<String> {
    lookup(id).ok_or("Neznámý model")?;
    let data = get_generic_password(SERVICE, id)
        .map_err(|_| "Klíč není dostupný. Přihlaste model v katalogu Free.")?;
    Ok(String::from_utf8(data).map_err(|_| "Nečitelný klíč")?)
}
pub fn connect(id: &str, secret: String, reuse: Option<&str>) -> Result<()> {
    lookup(id).ok_or("Neznámý model")?;
    let secret = if let Some(source) = reuse {
        key(source)?
    } else {
        secret
    };
    let secret = secret.trim();
    let raw = request(secret, None, &AtomicBool::new(false))?;
    let data: V = serde_json::from_str(&raw).map_err(|_| "Ověření klíče se nezdařilo.")?;
    if !catalog_ids(&data)?.contains(&id) {
        return Err("Tento účet nemá zvolený model k dispozici.".into());
    }
    set_generic_password(SERVICE, id, secret.as_bytes())
        .map_err(|_| "Uložení do zabezpečeného úložiště se nezdařilo.")?;
    availability::clear(id);
    Ok(())
}
// Former OpenRouter credentials are only accessible for explicit local removal.
pub fn remove_legacy_keys() -> Result<()> {
    for id in [
        "z-ai/glm-5.3:free",
        "nvidia/nemotron-3-ultra-550b-a55b:free",
        "prime-intellect/intellect-4:free",
        "google/gemma-4-31b-it:free",
        "nvidia/nemotron-3.5-super-vl:free",
        "google/gemma-4-26b-a4b-it:free",
        "recursive/flint-v1.1:free",
        "nvidia/nemotron-3.5-lightning:free",
        "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free",
        "liquid/lfm-3-1.7b:free",
    ] {
        match delete_generic_password("local.onzy.app.v04.openrouter", id) {
            Ok(()) => (),
            #[cfg(unix)]
            Err(e) if e.code() == -25300 => (),
            Err(_) => return Err("Některé klíče se nepodařilo odstranit.".into()),
        }
    }
    Ok(())
}
pub fn disconnect(id: &str) -> Result<()> {
    lookup(id).ok_or("Neznámý model")?;
    match delete_generic_password(SERVICE, id) {
        Ok(()) => Ok(()),
        #[cfg(unix)]
        Err(e) if e.code() == -25300 => Ok(()),
        _ => Err("Klíč se nepodařilo odebrat z úložiště.".into()),
    }
}
fn request(
    secret: &str,
    chat: Option<(&str, &str, bool, Option<&AnswerPreview>)>,
    stop: &AtomicBool,
) -> Result<String> {
    if std::env::var_os("ONZY_OFFLINE").is_some() {
        return Err("Offline režim".into());
    }
    if !secret.starts_with("gsk_")
        || !secret
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err("Zadejte platný API klíč Groq.".into());
    }
    let mut cmd = crate::system::curl_command();
    // Authorization is supplied through a pipe, never in process arguments or files.
    cmd.args([
        "-q",
        "--silent",
        "--no-buffer",
        "--connect-timeout",
        "10",
        "--max-time",
        if chat.is_some() { "180" } else { "15" },
        "--max-filesize",
        "16777216",
        "--header",
        "@-",
        "--write-out",
        "\n%{http_code}",
    ]);
    let headers = tempfile::NamedTempFile::new()?;
    cmd.arg("--dump-header").arg(headers.path());
    let mut body = None;
    let mut live = None;
    if let Some((id, prompt, stream, preview)) = chat {
        lookup(id).ok_or("Nepovolený model")?;
        let mut file = tempfile::NamedTempFile::new()?;
        serde_json::to_writer(&mut file, &payload(id, prompt, stream))?;
        file.flush()?;
        cmd.args([
            "--header",
            "Content-Type: application/json",
            "--data-binary",
        ])
        .arg(format!("@{}", file.path().display()))
        .arg(CHAT);
        body = Some(file);
        live = Some((Live::start(id), meter::Meter::new(prompt).preview(preview)));
    } else {
        cmd.arg(KEY);
    }
    let mut out = tempfile::tempfile()?;
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(out.try_clone()?)
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take()
        && writeln!(pipe, "Authorization: Bearer {secret}").is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Připojení selhalo.".into());
    }
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Zastaveno".into());
        }
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                return Err("Groq je nedostupný. Zkontrolujte připojení.".into());
            }
            break;
        }
        if let Some((activity, meter)) = &mut live {
            meter.poll(&out, "groq");
            activity.update(meter.total(), false);
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    drop(body);
    out.rewind()?;
    let mut raw = String::new();
    out.take(16777220).read_to_string(&mut raw)?;
    let (data, status) = raw.rsplit_once('\n').ok_or("Chybí stav služby.")?;
    if status == "200" {
        return Ok(data.to_owned());
    }
    let error = serde_json::from_str::<V>(data).unwrap_or_default();
    let headers = std::fs::read_to_string(headers.path()).unwrap_or_default();
    Err(api_error(status, &error["error"], &headers))
}

fn payload(id: &str, prompt: &str, stream: bool) -> V {
    let mut body =
        json!({"model":id,"messages":[{"role":"user","content":prompt}],"stream":stream});
    if !stream {
        body["max_completion_tokens"] = json!(4096);
    }
    body
}

#[derive(Debug)]
struct BadRequest(String);
impl std::fmt::Display for BadRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for BadRequest {}

fn api_error(status: &str, err: &V, headers: &str) -> Box<dyn std::error::Error + Send + Sync> {
    let description = match status {
        "400" => "Neplatný požadavek",
        "401" => "Zkontrolujte přihlášení a API klíč",
        "403" => "Poskytovatel odmítl přístup",
        "429" => "Služba dočasně omezuje požadavky",
        "404" | "503" => "Bezplatná verze modelu je momentálně nedostupná",
        _ => "Požadavek se nezdařil",
    };
    let mut message = format!("Groq · HTTP {status} · {description}.");
    // Do not store raw provider metadata, request bodies or authentication errors.
    let detail = s(&err["message"]);
    if !matches!(status, "401" | "403")
        && !detail.contains("sk-")
        && !detail.contains("gsk_")
        && !detail.to_lowercase().contains("bearer")
        && !detail.is_empty()
    {
        message.push(' ');
        message.extend(detail.chars().filter(|c| !c.is_control()).take(300));
    }
    match status {
        "400" => Box::new(BadRequest(message)),
        "429" | "503" => {
            let seconds = headers
                .lines()
                .rev()
                .filter_map(|line| line.split_once(':'))
                .find(|(k, _)| k.eq_ignore_ascii_case("retry-after"))
                .and_then(|(_, v)| {
                    v.trim().parse::<u64>().ok().or_else(|| {
                        chrono::DateTime::parse_from_rfc2822(v.trim())
                            .ok()
                            .map(|t| (t.timestamp() - chrono::Utc::now().timestamp()).max(1) as u64)
                    })
                })
                .unwrap_or(60);
            Box::new(availability::Problem { message, seconds })
        }
        _ => message.into(),
    }
}

fn parse(raw: &str) -> Result<Reply> {
    let mut text = String::new();
    let mut usage = V::Null;
    let mut finished = false;
    if raw.trim_start().starts_with('{') {
        let v: V = serde_json::from_str(raw)?;
        if let Some(error) = v.get("error").filter(|e| e.is_object()) {
            return Err(api_error(&error["code"].to_string(), error, ""));
        }
        text = s(&v["choices"][0]["message"]["content"]).to_owned();
        usage = v["usage"].clone();
        finished = true;
    }
    for line in raw.lines() {
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        if data.trim() == "[DONE]" {
            finished = true;
            break;
        }
        let v: V = serde_json::from_str(data)?;
        if !v["error"].is_null() || !v["choices"][0]["error"].is_null() {
            let error = if v["error"].is_object() {
                &v["error"]
            } else {
                &v["choices"][0]["error"]
            };
            return Err(api_error(&error["code"].to_string(), error, ""));
        }
        text.push_str(s(&v["choices"][0]["delta"]["content"]));
        if v["x_groq"]["usage"].is_object() {
            usage = v["x_groq"]["usage"].clone();
        } else if v["usage"].is_object() {
            usage = v["usage"].clone();
        }
    }
    if !finished || text.trim().is_empty() {
        return Err("Chybí dokončená odpověď Groq.".into());
    }
    Ok(Reply {
        text,
        usage: json!({"input":usage["prompt_tokens"].as_u64().unwrap_or_default(),"output":usage["completion_tokens"].as_u64().unwrap_or_default(),"cached":usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or_default()}),
    })
}
pub(crate) fn ask(
    id: &str,
    prompt: &str,
    stop: &AtomicBool,
    preview: Option<&AnswerPreview>,
) -> Result<Reply> {
    if stop.load(Ordering::Relaxed) || std::env::var_os("ONZY_OFFLINE").is_some() {
        return Err("Požadavek zastaven.".into());
    }
    let secret = key(id)?;
    chat_request(stop, |stream| {
        request(&secret, Some((id, prompt, stream, preview)), stop)
    })
}

fn chat_request(stop: &AtomicBool, mut send: impl FnMut(bool) -> Result<String>) -> Result<Reply> {
    match send(true) {
        Err(e) if e.is::<BadRequest>() && !stop.load(Ordering::Relaxed) => {
            let raw = send(false).map_err(|next| -> Box<dyn std::error::Error + Send + Sync> {
                if next.is::<BadRequest>() && next.to_string() != e.to_string() {
                    format!("{e} Bez streamování: {next}").into()
                } else {
                    next
                }
            })?;
            parse(&raw)
        }
        other => parse(&other?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_excludes_unknown_and_inactive() {
        let data =
            json!({"data":[{"id":MODELS[0].id},{"id":MODELS[1].id,"active":false},{"id":"paid"}]});
        assert_eq!(catalog_ids(&data).unwrap(), [MODELS[0].id]);
        assert!(selected(&json!({"onlineFree":["x:free"]})).next().is_none());
    }
    #[test]
    fn free_only_and_ranked() {
        let ids = MODELS
            .iter()
            .map(|m| m.id)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(ids.len(), 3);
        assert!(ids.contains("openai/gpt-oss-120b"));
        let cfg = json!({"onlineFree":[MODELS[2].id,"paid",MODELS[0].id,MODELS[2].id]});
        assert_eq!(
            selected(&cfg).map(|m| m.id).collect::<Vec<_>>(),
            [MODELS[0].id, MODELS[2].id]
        );
    }
    #[test]
    fn compatible_retry_preserves_groq_model() {
        let mut calls = vec![];
        let reply = chat_request(&AtomicBool::new(false), |stream| {
            calls.push(stream);
            let body = payload(MODELS[1].id, "test", stream);
            assert_eq!(body["model"], "qwen/qwen3.8-27b");
            assert!(body.get("provider").is_none());
            if stream {
                return Err(api_error(
                    "400",
                    &json!({"message":"stream unsupported"}),
                    "",
                ));
            }
            assert_eq!(body["max_completion_tokens"], 4096);
            Ok(
                json!({"choices":[{"message":{"content":"13"}}],"usage":{"completion_tokens":2}})
                    .to_string(),
            )
        })
        .unwrap();
        assert_eq!(calls, [true, false]);
        assert_eq!(reply.text, "13");
        assert_eq!(reply.usage["output"], 2);
    }

    #[test]
    fn backoff_does_not_repeat_or_expose_headers() {
        let mut calls = 0;
        let err = chat_request(&AtomicBool::new(false), |_| {
            calls += 1;
            Err(api_error(
                "429",
                &json!({"message":"provider busy","metadata":{"raw":"private"}}),
                "HTTP/2 429\r\nRetry-After: 122\r\n",
            ))
        })
        .err()
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(
            err.downcast_ref::<availability::Problem>().unwrap().seconds,
            122
        );
        assert!(err.to_string().contains("provider busy"));
        assert!(!err.to_string().contains("private"));
        assert!(
            !api_error("400", &json!({"message":"sk-or-secret"}), "")
                .to_string()
                .contains("secret")
        );
    }

    #[test]
    fn groq_usage_and_legacy_key() {
        let raw = r#"data: {"choices":[{"delta":{"content":"OK"}}],"x_groq":{"usage":{"prompt_tokens":12,"completion_tokens":9}}}
data: [DONE]"#;
        let reply = parse(raw).unwrap();
        assert_eq!(reply.usage["input"], 12);
        assert_eq!(reply.usage["output"], 9);
        assert!(request("sk-or-legacy", None, &AtomicBool::new(false)).is_err());
    }
    #[test]
    fn streamed_reply() {
        let raw = "data: {\"choices\":[{\"delta\":{\"content\":\"Ahoj\"}}]}\n\ndata: {\"usage\":{\"prompt_tokens\":8,\"completion_tokens\":3}}\ndata: [DONE]";
        let reply = parse(raw).unwrap();
        assert_eq!(reply.text, "Ahoj");
        assert_eq!(reply.usage["input"], 8);
        assert_eq!(reply.usage["output"], 3);
        assert!(parse(raw.trim_end_matches("data: [DONE]")).is_err());
        assert!(parse("data: {\"error\":{}}\ndata: [DONE]").is_err());
    }
}
