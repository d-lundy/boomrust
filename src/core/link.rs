//! Takes out of a link what only tells a website who sent somebody there.

/// Parts of addresses that only follow people. The names are public: each belongs to a service for
/// advertising or newsletters, and no page needs one to show its content.
const TRACKERS: [&str; 32] = [
    "_hsenc",
    "_hsmi",
    "_openstat",
    "dclid",
    "epik",
    "fbclid",
    "gad_campaignid",
    "gad_source",
    "gbraid",
    "gclid",
    "gclsrc",
    "hsctatracking",
    "igsh",
    "igshid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "msclkid",
    "oly_anon_id",
    "oly_enc_id",
    "rdt_cid",
    "s_kwcid",
    "scclid",
    "srsltid",
    "ttclid",
    "twclid",
    "vero_conv",
    "vero_id",
    "wbraid",
    "wickedid",
    "yclid",
];
/// `si` follows people only here. Elsewhere it can mean anything.
const SHARED_BY: [&str; 4] = ["youtube.com", "youtu.be", "spotify.com", "spotify.link"];

/// The link without them. Everything else stays letter by letter. `None` if there is nothing to take out.
pub fn cleaned(link: &str) -> Option<String> {
    let link = link.trim();
    if !super::history::is_link(link) {
        return None;
    }
    // What comes after `#` never reaches the website.
    let (address, fragment) = link.split_at(link.find('#').unwrap_or(link.len()));
    let (page, query) = address.split_once('?')?;
    let host = host(page);
    let is_shared = SHARED_BY.iter().any(|site| {
        let before = host.strip_suffix(site);
        before.is_some_and(|before| before.is_empty() || before.ends_with('.'))
    });
    let is_tracker = |part: &&str| {
        let name = part.split('=').next().unwrap_or_default();
        let name = name.to_ascii_lowercase();
        name.starts_with("utm_") || TRACKERS.contains(&name.as_str()) || (is_shared && name == "si")
    };
    let parts: Vec<&str> = query.split('&').collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|part| !is_tracker(part))
        .collect();
    if kept.len() == parts.len() {
        return None;
    }
    let mark = if kept.is_empty() { "" } else { "?" };
    Some(format!("{page}{mark}{}{fragment}", kept.join("&")))
}

/// `page` is everything before the `?`.
fn host(page: &str) -> String {
    let after = page.split_once("//").map_or("", |(_, rest)| rest);
    let place = after.split('/').next().unwrap_or_default();
    let place = place.rsplit('@').next().unwrap_or_default();
    let name = place.split(':').next().unwrap_or_default();
    name.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn only_trackers_go() {
        for (link, clean) in [
            ("https://a.example/?utm_source=x", "https://a.example/"),
            (
                "https://a.example/p?id=7&utm_source=x&UTM_Medium=y&page=2#part?utm_a=1",
                "https://a.example/p?id=7&page=2#part?utm_a=1",
            ),
            (
                "https://a.example/p?fbclid=1&q=a%20b&q=&flag",
                "https://a.example/p?q=a%20b&q=&flag",
            ),
            ("https://youtu.be/abc?si=x&t=5", "https://youtu.be/abc?t=5"),
            (
                " http://www.YouTube.com:80/watch?v=1&si=x\n",
                "http://www.YouTube.com:80/watch?v=1",
            ),
        ] {
            assert_eq!(cleaned(link).as_deref(), Some(clean), "{link}");
        }
        for link in [
            "https://a.example/?si=x",
            "https://notyoutube.com/?si=x",
            "https://a.example/?q=utm_source",
            "https://a.example/#utm_source=x",
            "https://a.example/?",
            "https://a.example/utm_source=1",
            "Look at https://a.example/?utm_source=x",
            "utm_source=x",
        ] {
            assert_eq!(cleaned(link), None, "{link}");
        }
    }

    proptest! {
        #[test]
        fn it_is_done_after_once(
            parts in prop::collection::vec("(utm_[a-z]{0,3}|fbclid|si|id|[a-zé%&#?=]{0,5})(=[a-z0-9]{0,4})?", 0..6),
        ) {
            let link = format!("https://a.example/p?{}", parts.join("&"));
            if let Some(clean) = cleaned(&link) {
                prop_assert!(clean.len() < link.len());
                prop_assert_eq!(cleaned(&clean), None);
            }
        }

        #[test]
        fn any_text_is_fine(text in "\\PC{0,60}") {
            let _ = cleaned(&text);
            let _ = cleaned(&format!("https://{text}"));
        }
    }
}
