use super::*;
use std::{
    io::{Read, Write},
    net::TcpStream,
};
fn request(host: &str, path: &str, body: Option<&str>, extra: &str) -> String {
    let mut stream = TcpStream::connect(host).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let method = if body.is_some() { "POST" } else { "GET" };
    let data = body.unwrap_or("");
    write!(stream,"{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nX-OnZy: 1\r\nContent-Length: {}\r\n{extra}\r\n{data}",data.len()).unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    out
}
fn cookie(raw: &str) -> String {
    assert!(raw.starts_with("HTTP/1.1 200"));
    let field = raw.lines().find(|h| h.starts_with("Set-Cookie:")).unwrap();
    assert!(field.contains("HttpOnly") && field.contains("SameSite=Strict"));
    field
        .split_once(": ")
        .unwrap()
        .1
        .split(';')
        .next()
        .unwrap()
        .to_string()
}
fn reach(phone: &Phone, host: &str, token: &str) {
    std::thread::scope(|scope| {
        let call = scope.spawn(|| request(host, "/state", None, &format!("Cookie: {token}\r\n")));
        for _ in 0..150 {
            if let Some(msg) = phone.next() {
                assert!(matches!(msg.operation, Operation::State(_)));
                msg.reply.send((200, json!({"threads":[]}))).unwrap();
                break;
            }
            std::thread::sleep(Duration::from_millis(10))
        }
        let response = call.join().unwrap();
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("threads"));
        assert!(response.contains("ETag:"));
    });
}
#[test]
fn phone_qr_is_one_use_and_access_is_revocable() -> onzy::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store::init(temp.path().into(), None)?;
    let (p, url) = test_listener(&db, false, false)?;
    let (host, code) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once("/#")
        .unwrap();
    let pair = json!({"code":code}).to_string();
    probe(host)?;
    assert!(request(host, "/state", None, "").starts_with("HTTP/1.1 401"));
    assert!(
        request(
            host,
            "/pair",
            Some(&pair),
            "Origin: https://example.org\r\n"
        )
        .starts_with("HTTP/1.1 403")
    );
    assert!(request(host, "/pair", Some("{}"), "").starts_with("HTTP/1.1 403"));
    let token = cookie(&request(host, "/pair", Some(&pair), ""));
    assert!(!db.0.join(LINK).exists());
    assert!(request(host, "/pair", Some(&pair), "").starts_with("HTTP/1.1 403"));
    assert!(request(host, "/state", None, "Cookie: onzy=wrong\r\n").starts_with("HTTP/1.1 401"));
    reach(&p, host, &token);
    assert!(
        request(host, "/logout", Some("{}"), &format!("Cookie: {token}\r\n"))
            .starts_with("HTTP/1.1 200")
    );
    assert!(p.revoked());
    assert!(p.link.status().session.is_none());
    Ok(())
}
#[test]
fn interrupted_state_request_is_retryable_without_repairing() -> onzy::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store::init(temp.path().into(), None)?;
    let (p, url) = test_listener(&db, false, false)?;
    let (host, code) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once("/#")
        .unwrap();
    let token = cookie(&request(
        host,
        "/pair",
        Some(&json!({"code":code}).to_string()),
        "",
    ));
    std::thread::scope(|scope| {
        let call = scope.spawn(|| request(host, "/state", None, &format!("Cookie: {token}\r\n")));
        let msg = p.rx.recv_timeout(Duration::from_secs(3)).unwrap();
        p.link.update("Obnovuji připojení…", false);
        msg.reply.send((200, json!({"threads":["stale"]}))).unwrap();
        let raw = call.join().unwrap();
        assert!(raw.starts_with("HTTP/1.1 503"));
        assert!(!raw.contains("stale"));
    });
    assert!(!p.revoked());
    assert!(p.link.status().session.is_some());
    Ok(())
}
#[test]
fn phone_pairing_deadlines_and_persistent_record() -> onzy::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store::init(temp.path().into(), None)?;
    let p = Phone::create(&Context::default(), &db, true, true, None);
    assert!(p.link.status().started.is_some());
    p.link.status().started = Some(Instant::now() - Duration::from_secs(301));
    assert!(p.link.expired());
    let key = id();
    let mut session = Session {
        hash: digest(&key),
        endpoint: Endpoint {
            ip: "10.10.0.5".parse()?,
            prefix: 24,
            network: "a1234567deadbeef".into(),
        },
        until: timestamp() + 3600,
        peer: "10.10.0.9".to_string(),
    };
    session.persist(&db)?;
    assert!(!std::fs::read_to_string(db.0.join(LINK))?.contains(&key));
    assert!(Session::load(&db).is_some());
    session.until = timestamp() - 1;
    session.persist(&db)?;
    assert!(Session::load(&db).is_none());
    Ok(())
}
#[test]
#[ignore = "Uses a local private ZeroTier adapter with an isolated profile, no remote device"]
fn phone_zerotier_reconnect() -> onzy::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store::init(temp.path().into(), None)?;
    let (p, url) = test_listener(&db, true, false)?;
    let (host, code) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once("/#")
        .unwrap();
    let raw = request(host, "/pair", Some(&json!({"code":code}).to_string()), "");
    let token = cookie(&raw);
    assert!(raw.contains("Max-Age=2592000"));
    reach(&p, host, &token);
    let old = Arc::downgrade(&p.link);
    drop(p);
    for _ in 0..200 {
        if old.strong_count() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(old.strong_count(), 0);
    let (restored, addr) = test_listener(&db, true, true)?;
    assert_eq!(addr, format!("http://{host}/#"));
    let (host, code) = addr
        .strip_prefix("http://")
        .unwrap()
        .split_once("/#")
        .unwrap();
    assert!(code.is_empty());
    reach(&restored, host, &token);
    restored.link.disconnect()?;
    assert!(!db.0.join(LINK).exists());
    Ok(())
}
