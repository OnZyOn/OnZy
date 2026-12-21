//! Direct read-only HA fallback. Tokens are never sent to an assistant or put on the command line.
use super::*;

const FILE: &str = "home-assistant.json";

pub fn address(db: &Store) -> String {
    db.load(FILE, json!({}))
        .ok()
        .and_then(|cfg| base(s(&cfg["url"])).ok())
        .unwrap_or_else(|| "http://homeassistant.local:8123".into())
}
fn base(raw: &str) -> Result<String> {
    let url = url::Url::parse(&native::endpoint(raw)?)?;
    if !matches!(url.path(), "/" | "/api/mcp" | "/api/mcp/") {
        return Err("Zadejte základní adresu Home Assistant včetně http:// nebo https://.".into());
    }
    Ok(url.origin().ascii_serialization())
}
pub fn save(db: &Store, raw: &str) -> Result<String> {
    let address = base(raw)?;
    db.save(FILE, &json!({"url":address}))?;
    Ok(address)
}
fn states(raw: &str, filter: &str) -> Result<String> {
    let entries =
        serde_json::from_str::<Vec<V>>(raw).map_err(|_| "Home Assistant nevrátil seznam stavů.")?;
    let filter = filter.trim().to_lowercase();
    let mut found = Vec::new();
    for row in entries {
        let id = s(&row["entity_id"]);
        let label = s(&row["attributes"]["friendly_name"]);
        if id.is_empty()
            || !(id.to_lowercase().contains(&filter) || label.to_lowercase().contains(&filter))
        {
            continue;
        }
        found.push(format!(
            "{id} · {label} · {} {}",
            s(&row["state"]),
            s(&row["attributes"]["unit_of_measurement"])
        ));
    }
    found.sort();
    if found.is_empty() {
        return Ok("Žádné odpovídající entity.".into());
    }
    let count = found.len();
    found.truncate(100);
    Ok(format!(
        "Home Assistant · {} z {count}\n{}",
        found.len(),
        found.join("\n")
    ))
}

pub(super) fn read(raw: &str, token: &str, filter: &str, stop: &AtomicBool) -> Result<Update> {
    let origin = base(raw)?;
    let token = token.trim();
    if token.is_empty()
        || token.len() > 4096
        || !token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~=".contains(&c))
    {
        return Err("Neplatný přístupový token Home Assistant.".into());
    }
    if stop.load(Ordering::Relaxed) {
        return Err("Zastaveno.".into());
    }
    let mut cmd = system::curl_command();
    system::prepare(&mut cmd);
    let mut child = cmd
        .args([
            "-q",
            "--silent",
            "--globoff",
            "--noproxy",
            "*",
            "--max-time",
            "20",
            "--max-filesize",
            "16777216",
            "--header",
            "@-",
            "--write-out",
            "\n%{http_code}",
            &format!("{origin}/api/states"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if !child
        .stdin
        .take()
        .is_some_and(|mut pipe| writeln!(pipe, "Authorization: Bearer {token}").is_ok())
    {
        system::stop(&mut child);
        let _ = child.wait();
        return Err("Nelze předat přihlášení.".into());
    }
    let mut output = child.stdout.take().ok_or("Chybí výstup.")?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut data = String::new();
        (&mut output).take(16_777_221).read_to_string(&mut data)?;
        Ok::<_, std::io::Error>(data)
    });
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if stop.load(Ordering::Relaxed) {
            system::stop(&mut child);
            let _ = child.wait();
            return Err("Zastaveno.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let data = reader.join().map_err(|_| "Čtení se přerušilo.")??;
    if !status.success() {
        return Err("Připojení k Home Assistant selhalo. Zkontrolujte adresu a síť.".into());
    }
    let (body, code) = data.rsplit_once('\n').ok_or("Chybí stav HTTP.")?;
    match code {
        "200" => Ok(Update::Answer(states(body, filter)?)),
        "401" => Err("Home Assistant · 401 · obnovte token a přihlaste se znovu.".into()),
        "403" => Err("Home Assistant · 403 · zkontrolujte oprávnění účtu a síťová omezení.".into()),
        "404" => Err("Home Assistant · 404 · zkontrolujte základní adresu a port.".into()),
        _ => Err(format!("Home Assistant · HTTP {code}").into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_origin_is_saved() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = Store(tmp.path().into());
        save(&db, "http://ha.local:8123/api/mcp")?;
        assert!(save(&db, "https://ha.local/?auth=xx").is_err());
        assert_eq!(address(&db), "http://ha.local:8123");
        Ok(())
    }
    #[test]
    fn state_filter_omits_private_attributes() -> Result<()> {
        let text = states(
            r#"[{"entity_id":"sensor.temp","state":"23","attributes":{"friendly_name":"Dům","unit_of_measurement":"°C","private":"secret"}},{"entity_id":"person.other"}]"#,
            "DŮM",
        )?;
        assert!(text.contains("23 °C") && !text.contains("secret") && !text.contains("person"));
        Ok(())
    }
}

#[test]
fn fetches_states_from_local_fixture_without_redirects() -> Result<()> {
    exercise()
}
pub(crate) fn exercise() -> Result<()> {
    use std::io::Read;
    for status in ["200 OK", "401 Unauthorized", "403 Forbidden", "302 Found"] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}", listener.local_addr()?);
        let remote = std::thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            let start = Instant::now();
            let mut client = loop {
                if let Ok((client, _)) = listener.accept() {
                    break client;
                }
                assert!(start.elapsed() < Duration::from_secs(8));
                std::thread::sleep(Duration::from_millis(10));
            };
            client.set_nonblocking(false).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(8)))
                .unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                client.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            let request = String::from_utf8(request).unwrap();
            assert!(request.starts_with("GET /api/states "));
            assert!(request.contains("Authorization: Bearer test.fixture"));
            let body = r#"[{"entity_id":"light.kitchen","state":"off"}]"#;
            write!(
                client,
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let result = read(&url, "test.fixture", "kitchen", &AtomicBool::new(false));
        remote.join().unwrap();
        if status == "200 OK" {
            assert!(matches!(result?, Update::Answer(s) if s.contains("light.kitchen")));
        } else {
            if !matches!(result,Err(ref err) if !err.to_string().contains("test.fixture") && err.to_string().contains(&status[..3]))
            {
                return Err("Chybí správná diagnostika HTTP.".into());
            }
        }
    }
    Ok(())
}
