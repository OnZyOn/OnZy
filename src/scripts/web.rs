use super::*;

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use url::Url;
fn url(text: &str) -> Result<Url> {
    let parsed = Url::parse(text.trim())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(tr("Zadejte adresu HTTP nebo HTTPS.").into());
    }
    Ok(parsed)
}
fn untrack(s: &str) -> Result<String> {
    let mut u = url(s)?;
    if let Some(q) = u.query() {
        let cleaned = q
            .split('&')
            .filter(|p| {
                let key = p.split('=').next().unwrap_or("").to_ascii_lowercase();
                !key.starts_with("utm_")
                    && !matches!(
                        key.as_str(),
                        "gclid"
                            | "fbclid"
                            | "msclkid"
                            | "dclid"
                            | "gbraid"
                            | "wbraid"
                            | "mc_cid"
                            | "mc_eid"
                    )
            })
            .collect::<Vec<_>>()
            .join("&");
        u.set_query((!cleaned.is_empty()).then_some(&cleaned));
    }
    Ok(u.into())
}
fn rgb(s: &str) -> Result<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.is_ascii() {
        return Err(tr("Neplatná hodnota.").into());
    }
    Ok([
        u8::from_str_radix(&h[0..2], 16)?,
        u8::from_str_radix(&h[2..4], 16)?,
        u8::from_str_radix(&h[4..], 16)?,
    ])
}
fn octets(s: &str) -> Result<[u8; 3]> {
    numbers(s)?
        .into_iter()
        .map(u8::try_from)
        .collect::<std::result::Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| tr("Neplatná hodnota.").into())
}

pub(super) const ITEMS: &[Operation] = &[
    tool!(
        "base64",
        "Zakóduj text do Base64",
        "hello",
        "aGVsbG8=",
        |s| Ok(STANDARD.encode(s))
    ),
    tool!(
        "unbase64",
        "Dekóduj Base64 jako UTF-8",
        "aGVsbG8=",
        "hello",
        |s| Ok(String::from_utf8(STANDARD.decode(s.trim())?)?)
    ),
    tool!(
        "base64url",
        "Zakóduj text jako Base64URL bez výplně",
        "hello",
        "aGVsbG8",
        |s| Ok(URL_SAFE_NO_PAD.encode(s))
    ),
    tool!(
        "unbase64url",
        "Dekóduj Base64URL bez výplně",
        "aGVsbG8",
        "hello",
        |s| Ok(String::from_utf8(URL_SAFE_NO_PAD.decode(s.trim())?)?)
    ),
    tool!(
        "hex-text",
        "Vypiš bajty UTF-8 šestnáctkově",
        "ČA",
        "c4 8c 41",
        |s| Ok(s
            .bytes()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" "))
    ),
    tool!(
        "unhex-text",
        "Dekóduj šestnáctkové bajty do UTF-8",
        "c4 8c 41",
        "ČA",
        |s| {
            let h: String = s.split_whitespace().collect();
            if !h.is_ascii() || !h.len().is_multiple_of(2) {
                return Err(tr("Neplatná hodnota.").into());
            }
            Ok(String::from_utf8(
                (0..h.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&h[i..i + 2], 16))
                    .collect::<std::result::Result<Vec<_>, _>>()?,
            )?)
        }
    ),
    tool!(
        "unicode",
        "Vypiš kódové body Unicode",
        "AČ",
        "U+0041 U+010C",
        |s| Ok(s
            .chars()
            .map(|c| format!("U+{:04X}", c as u32))
            .collect::<Vec<_>>()
            .join(" "))
    ),
    tool!(
        "universal-text",
        "Převeď body U+ na znaky",
        "U+0041 U+010C",
        "AČ",
        |s| s
            .split_whitespace()
            .map(|w| Ok(char::try_from(u32::from_str_radix(
                w.strip_prefix("U+").ok_or(tr("Neplatná hodnota."))?,
                16
            )?)?))
            .collect()
    ),
    tool!(
        "html",
        "Escapuj text pro HTML",
        "A & <B>",
        "A &amp; &lt;B&gt;",
        |s| Ok(quick_xml::escape::escape(s).into_owned())
    ),
    tool!(
        "unhtml",
        "Dekóduj XML entity",
        "&lt;b&gt;&amp;&#65;",
        "<b>&A",
        |s| Ok(quick_xml::escape::unescape(s)?.into_owned())
    ),
    tool!(
        "hostname",
        "Zjisti název hostitele URL",
        "https://example.org:8080/a",
        "example.org",
        |s| Ok(url(s)?.host_str().unwrap_or_default().into())
    ),
    tool!(
        "origin",
        "Zjisti původ URL včetně portu",
        "https://example.org:8080/a",
        "https://example.org:8080",
        |s| Ok(url(s)?.origin().ascii_serialization())
    ),
    tool!(
        "path",
        "Vypiš cestu URL bez parametrů",
        "https://example.org/a?b=1",
        "/a",
        |s| Ok(url(s)?.path().into())
    ),
    tool!(
        "query",
        "Vypiš dekódované parametry URL",
        "https://a.org/?q=a+b&x=3",
        "q=a b\nx=3",
        |s| Ok(url(s)?
            .query_pairs()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n"))
    ),
    tool!(
        "untrack",
        "Odstraň reklamní parametry URL",
        "https://e.org/?utm_medium=x&a=1#g",
        "https://e.org/?a=1#g",
        untrack
    ),
    tool!(
        "urls",
        "Vyhledej webové odkazy v textu",
        "Web https://example.org/doc.",
        "https://example.org/doc",
        |s| Ok(s
            .split_whitespace()
            .map(|w| w.trim_matches(['(', ')', '[', ']', '<', '>', '"', ',', ';', '.']))
            .filter(|w| url(w).is_ok())
            .collect::<Vec<_>>()
            .join("\n"))
    ),
    tool!(
        "domains",
        "Vypiš jedinečné domény z webových adres",
        "https://a.org/a https://a.org/b https://b.org",
        "a.org\nb.org",
        |s| {
            let mut hosts = std::collections::BTreeSet::new();
            for u in s.split_whitespace() {
                hosts.insert(url(u)?.host_str().unwrap_or_default().to_owned());
            }
            Ok(hosts.into_iter().collect::<Vec<_>>().join("\n"))
        }
    ),
    tool!(
        "rgb",
        "Převeď barvu #RRGGBB na RGB",
        "#FF8000",
        "255 128 0",
        |s| {
            let [r, g, b] = rgb(s)?;
            Ok(format!("{r} {g} {b}"))
        }
    ),
    tool!(
        "color",
        "Převeď tři složky RGB na HEX",
        "0 128 255",
        "#0080FF",
        |s| {
            let [r, g, b] = octets(s)?;
            Ok(format!("#{r:02X}{g:02X}{b:02X}"))
        }
    ),
    tool!(
        "invert-color",
        "Invertuj barvu #RRGGBB",
        "#FF8000",
        "#007FFF",
        |s| {
            let [r, g, b] = rgb(s)?.map(|c| 255 - c);
            Ok(format!("#{r:02X}{g:02X}{b:02X}"))
        }
    ),
];
