//! Shorter channel names for the screen: "US| USA NETWORK HD" becomes "USA Network".
use crate::catalog::Chan;
use crate::util::fold;
use std::collections::HashMap;

const COUNTRY: [&str; 9] = ["US", "USA", "UK", "CA", "AU", "NZ", "IE", "EN", "ENG"];
/// Says nothing about the channel. 4K and UHD stay: those are usually a separate feed.
const QUALITY: [&str; 14] = ["HD", "FHD", "SD", "HEVC", "H264", "H265", "H.264", "H.265", "1080P", "720P", "60FPS", "RAW", "ᴴᴰ", "ᶠᴴᴰ"];
/// Short words that are not initials. Anything else up to five letters keeps its capitals (ESPN, MSNBC).
const WORDS: [&str; 52] = [
    "THE", "AND", "OF", "FOR", "NEW", "YORK", "NEWS", "FOX", "FOOD", "LIFE", "LOVE", "HOME", "KIDS", "MUSIC", "MOVIE", "WORLD", "SPORT", "GOLF", "COOK", "REAL", "EAST", "WEST", "NORTH", "SOUTH", "GAME", "SHOW", "CRIME", "BRAVO",
    "COURT", "PLAY", "FREE", "TEEN", "BLACK", "TIME", "TRUE", "BABY", "NICK", "COZY", "MIAMI", "TAMPA", "LOS", "SAN", "LAS", "VEGAS", "WILD", "RED", "ZONE", "LIVE", "PLUS", "MAX", "STORY", "GREAT",
];

/// Splits off the country: "US| ESPN", "[UK] ESPN", "US: ESPN".
fn country(s: &str) -> (Option<&str>, &str) {
    let s = s.trim();
    let t = s.trim_start_matches(['|', '[', '(']);
    let n = t.bytes().take_while(u8::is_ascii_uppercase).count();
    let rest = t[n..].trim_start();
    let out = rest.trim_start_matches(['|', ']', ')', ':']).trim();
    if COUNTRY.contains(&&t[..n]) && out.len() < rest.len() && !out.is_empty() { (Some(&t[..n]), out) } else { (None, s) }
}
fn quality(s: &str) -> &str {
    let mut s = s.trim();
    while let Some((a, b)) = s.rsplit_once(char::is_whitespace) {
        if a.trim().is_empty() || !QUALITY.contains(&b.trim_matches(['[', ']', '(', ')']).to_uppercase().as_str()) {
            break;
        }
        s = a.trim_end()
    }
    s
}
/// Capitals only where they belong. Names that already mix cases are left alone.
fn case(s: &str) -> String {
    if s.chars().any(char::is_lowercase) {
        return s.into();
    }
    let word = |(i, w): (usize, &str)| {
        let l: String = w.chars().filter(|c| c.is_alphabetic()).collect();
        if !(WORDS.contains(&l.as_str()) || l.chars().count() > 5 && l != "ESPNEWS") || w.chars().any(|c| c.is_ascii_digit()) {
            return w.to_string();
        }
        if i > 0 && matches!(w, "OF" | "AND" | "FOR" | "THE") {
            return w.to_lowercase();
        }
        let mut first = true;
        w.chars().map(|c| if c.is_alphabetic() && !std::mem::take(&mut first) { c.to_lowercase().collect::<String>() } else { c.to_string() }).collect()
    };
    s.split_whitespace().enumerate().map(word).collect::<Vec<_>>().join(" ")
}
/// Fills `label`. Channels that would look the same keep what tells them apart.
pub fn label(l: &mut [Chan]) {
    let count = |v: &[String]| {
        let mut m: HashMap<String, usize> = HashMap::new();
        v.iter().for_each(|x| *m.entry(fold(x)).or_default() += 1);
        m
    };
    let short: Vec<String> = l.iter().map(|c| case(quality(country(&c.name).1))).collect();
    let mut from: HashMap<String, Vec<Option<&str>>> = HashMap::new();
    for (c, s) in l.iter().zip(&short) {
        let v = from.entry(fold(s)).or_default();
        let k = country(&c.name).0;
        if k.is_some() && !v.contains(&k) {
            v.push(k)
        }
    }
    let n = count(&short);
    let next: Vec<String> = l
        .iter()
        .zip(short)
        .map(|(c, s)| match fold(&s) {
            k if n[&k] == 1 => s,
            // The same channel from two countries: the whole name.
            k if from[&k].len() > 1 => c.name.trim().into(),
            _ => case(country(&c.name).1),
        })
        .collect();
    let n = count(&next);
    for (c, s) in l.iter_mut().zip(next) {
        c.label = if n[&fold(&s)] > 1 { c.name.trim().into() } else { s }
    }
}

#[cfg(test)]
mod t {
    use super::*;
    fn all(v: &[&str]) -> Vec<String> {
        let mut l: Vec<Chan> = v.iter().map(|n| Chan { name: n.to_string(), ..Default::default() }).collect();
        label(&mut l);
        l.iter().map(|c| c.title().to_string()).collect()
    }
    #[test]
    fn names_get_shorter() {
        let v = [
            ("US| USA NETWORK HD", "USA Network"),
            ("US| THE WEATHER CHANNEL FHD", "The Weather Channel"),
            ("US: ABC 7 NEW YORK", "ABC 7 New York"),
            ("[UK] SKY CINEMA [HD]", "SKY Cinema"),
            ("ESPN", "ESPN"),
            ("US| MSNBC ᴴᴰ", "MSNBC"),
            ("US| ESPN2 HD", "ESPN2"),
            ("US| A&E HEVC", "A&E"),
            ("US| HBO 4K", "HBO 4K"),
            ("Hallmark Channel", "Hallmark Channel"),
            ("FOX NEWS", "Fox News"),
            ("DAYS OF CRIME", "DAYS of Crime"),
            ("Canal São Jorge HD", "Canal São Jorge"),
            ("US|", "US|"),
            ("HD", "HD"),
            ("", ""),
            ("CNBC: WORLD", "CNBC: World"),
        ];
        assert_eq!(all(&v.map(|x| x.0)), v.map(|x| x.1));
    }
    #[test]
    fn lookalikes_keep_what_tells_them_apart() {
        assert_eq!(all(&["US| ESPN HD", "US| ESPN FHD", "US| ESPN"]), ["ESPN HD", "ESPN FHD", "ESPN"]);
        assert_eq!(all(&["US| FOX NEWS HD", "UK| FOX NEWS HD"]), ["US| FOX NEWS HD", "UK| FOX NEWS HD"]);
        assert_eq!(all(&["US| USA NETWORK HD", "USA NETWORK"]), ["USA Network HD", "USA Network"]);
        assert_eq!(all(&["CNN HD", "CNN HD"]), ["CNN HD", "CNN HD"]);
    }
}
