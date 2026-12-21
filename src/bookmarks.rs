use onzy::lang::tr;
pub(crate) fn address(raw: &str) -> Option<url::Url> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let url = if raw.contains("://") {
        url::Url::parse(raw).ok()?
    } else if raw.contains('.') && !raw.contains(char::is_whitespace) {
        url::Url::parse(&format!("https://{raw}")).ok()?
    } else {
        let mut u = url::Url::parse("https://www.google.com/search").ok()?;
        u.query_pairs_mut().append_pair("q", raw);
        u
    };
    (matches!(url.scheme(), "http" | "https")
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

use onzy::{V, json, store::Store};
pub(crate) const BOOKMARKS: &str = "bookmarks.json";
pub(crate) fn valid_url(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|v| {
        matches!(v.scheme(), "https" | "http")
            && v.host().is_some()
            && v.username().is_empty()
            && v.password().is_none()
    })
}
pub(crate) fn update(db: &Store, url: &str, title: Option<&str>) -> onzy::Result<V> {
    if !valid_url(url) {
        return Err(tr("Uložit lze pouze adresu HTTP nebo HTTPS bez přihlašovacích údajů.").into());
    }
    let mut data = db.load(BOOKMARKS, json!([]))?;
    let rows = data.as_array_mut().ok_or(tr("Neplatné záložky"))?;
    if let Some(title) = title {
        let title = title.trim();
        let title = if title.is_empty() { url } else { title };
        let item = json!({"url":url,"title":title});
        if let Some(row) = rows.iter_mut().find(|r| r["url"] == url) {
            *row = item
        } else {
            rows.insert(0, item)
        }
    } else {
        rows.retain(|r| r["url"] != url)
    }
    db.save(BOOKMARKS, &data)?;
    Ok(data)
}
#[test]
pub(crate) fn web_address() {
    assert_eq!(address("example.org").unwrap().scheme(), "https");
    assert!(address("file:///tmp/x").is_none());
    assert!(address("https://user@example.com").is_none());
    assert!(address("dvě slova").unwrap().query().is_some());
}

#[test]
pub(crate) fn bookmarks_persist_and_validate() -> onzy::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store(temp.path().to_owned());
    let link = "https://example.org/a?x=1#test";
    update(&db, link, Some("One"))?;
    update(&db, "https://other.example/", Some("Other"))?;
    update(&db, link, Some("Two"))?;
    assert!(update(&db, "file:///tmp/test", Some("invalid")).is_err());
    assert!(update(&db, "https://user@example.com", Some("invalid")).is_err());
    let data = db.load(BOOKMARKS, json!([]))?;
    assert_eq!(onzy::list(&data).len(), 2);
    assert_eq!(data[1]["title"], "Two");
    assert_eq!(onzy::list(&update(&db, link, None)?).len(), 1);
    Ok(())
}
