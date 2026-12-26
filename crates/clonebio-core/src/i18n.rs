//! Localisation framework: a message catalogue loader and a pseudo-locale for testing. Nothing here translates the interface.
//! Port of `main:app/js/core/i18n.js`.
//!
//! - `Catalogue::new(catalogues, fallback)`: `t("key", params)` gives the message with `{placeholders}` filled; `key_one` / `key_other` (and the other plural
//!   categories) are chosen by the plural rules of the locale for `params.n`; a key missing everywhere comes back as the key in square brackets and is listed
//!   by `missing()`.
//! - `placeholders(text)`: the names used in a message.
//! - `pseudo(text)`: the text with every letter replaced by an accented one, padded about 40% longer and wrapped in the brackets; `{placeholders}` untouched.
//! - `pseudo_catalogue(source)`: `{ locale: "en-XA", messages }` for a whole catalogue.
//! - `lint(source, other)`: keys missing from other, extra keys, and placeholders that differ from the source's.
//!
//! Catalogues are JSON values (`{ locale, messages }`), as the JS reads them.
//!
//! Plural categories: the JS asks `Intl.PluralRules`. Here the rules of the languages the program is likely to ship (CLDR cardinal rules) are written out:
//! en, de, nl, sv, da, nb, fi, et, it, es, pt, fr, ca, ja, zh, ko, vi, th, id, ms, ru, uk, pl, cs, sk. Any other well-formed language gets the category
//! "other" (the JS gives that language's own CLDR categories, or those of the machine's default locale for a language it does not know), and a malformed tag gets
//! "other" too, as in the JS where `Intl.PluralRules` throws and "other" is kept.

use serde_json::{Map, Value};
use std::collections::BTreeSet;

const FROM: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
const TO: &str = "áƀçďéƒğħíĵķĺɱñóƥɋŕšţúʋŵẋýžÁƁÇĎÉƑĞĦÍĴĶĹṀÑÓƤɊŔŠŢÚƲŴẊÝŽ";

/// How much longer the pseudo-locale makes the text.
pub const GROWTH: f64 = 0.4;

fn is_word(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }

/// Where a `{name}` placeholder starts at `i` (the index after its closing brace), if one does.
fn placeholder_at(ch: &[char], i: usize) -> Option<usize> {
    if ch.get(i) != Some(&'{') { return None }
    let mut j = i + 1;
    while j < ch.len() && is_word(ch[j]) { j += 1 }
    if j > i + 1 && ch.get(j) == Some(&'}') { Some(j + 1) } else { None }
}

/// The names used in a message, once each, in sorted (UTF-16) order.
pub fn placeholders(text: &str) -> Vec<String> {
    let ch: Vec<char> = text.chars().collect();
    let mut set = BTreeSet::new();
    let mut i = 0;
    while i < ch.len() {
        if let Some(end) = placeholder_at(&ch, i) { set.insert(ch[i + 1..end - 1].iter().collect::<String>()); i = end } else { i += 1 }
    }
    set.into_iter().collect()
}

/// The text with every letter replaced by an accented one, padded about 40% longer and wrapped in the brackets; `{placeholders}` untouched.
pub fn pseudo(text: &str) -> String {
    let (from, to): (Vec<char>, Vec<char>) = (FROM.chars().collect(), TO.chars().collect());
    let ch: Vec<char> = text.chars().collect();
    let (mut out, mut letters, mut i) = (String::new(), 0usize, 0usize);
    while i < ch.len() {
        if let Some(end) = placeholder_at(&ch, i) { out.extend(&ch[i..end]); i = end; continue }
        match from.iter().position(|&f| f == ch[i]) { Some(k) => { letters += 1; out.push(to[k]) } None => out.push(ch[i]) }
        i += 1;
    }
    let pad = "·".repeat((letters as f64 * GROWTH).ceil() as usize);
    format!("⟦{out}{pad}⟧")
}

/// `Object.keys` order: array-index keys first, ascending, then the others as they were written.
fn keys_of(m: &Map<String, Value>) -> Vec<&String> {
    let index = |k: &str| -> Option<u64> { if k == "0" || (!k.is_empty() && !k.starts_with('0') && k.chars().all(|c| c.is_ascii_digit())) { k.parse::<u64>().ok().filter(|&n| n < 4294967295) } else { None } };
    let mut ints: Vec<(u64, &String)> = m.keys().filter_map(|k| index(k).map(|n| (n, k))).collect();
    ints.sort_by_key(|x| x.0);
    ints.into_iter().map(|x| x.1).chain(m.keys().filter(|k| index(k).is_none())).collect()
}

fn messages_of(c: &Value) -> Map<String, Value> { c.get("messages").and_then(|m| m.as_object()).cloned().unwrap_or_default() }

/// The pseudo-locale of a whole catalogue.
pub fn pseudo_catalogue(source: &Value) -> Value {
    let src = messages_of(source);
    let mut messages = Map::new();
    for k in keys_of(&src) { messages.insert(k.clone(), Value::String(pseudo(&crate::scene::js_str(&src[k])))); }
    serde_json::json!({ "locale": "en-XA", "messages": messages })
}

/// Problems with a catalogue against the source: keys missing from `other`, placeholders that differ, and extra keys.
pub fn lint(source: &Value, other: &Value) -> Vec<String> {
    let (s, o) = (messages_of(source), messages_of(other));
    let mut problems = vec![];
    for k in keys_of(&s) {
        match o.get(k) {
            None => problems.push(format!("missing: {k}")),
            Some(ov) => if placeholders(&crate::scene::js_str(&s[k])) != placeholders(&crate::scene::js_str(ov)) { problems.push(format!("placeholders differ: {k}")) },
        }
    }
    for k in keys_of(&o) { if !s.contains_key(k) { problems.push(format!("extra: {k}")) } }
    problems
}

/// The plural category `Intl.PluralRules(locale).select(n)` gives, for the languages listed in the module notes ("other" for any other).
pub fn plural_category(locale: &str, n: f64) -> &'static str {
    let tag = locale.replace("en-XA", "en");
    // a well-formed language tag: subtags of letters and digits separated by hyphens, the first of two or three letters
    let mut subtags = tag.split('-');
    let lang = subtags.next().unwrap_or("");
    let ok = (2..=3).contains(&lang.len()) && lang.chars().all(|c| c.is_ascii_alphabetic()) && subtags.all(|s| (1..=8).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric()));
    if !ok || !n.is_finite() { return "other" }
    let n = n.abs();
    let text = crate::scene::js_num(n);
    // i: the integer part and v: how many places after the point show, once rounded to three places (the default of `Intl.PluralRules`, half away from
    // zero on the shortest decimal form) and trailing zeros dropped. A number written with an exponent is a whole number, or rounds to zero.
    let (i, v) = if let Some((_, exp)) = text.split_once('e') { if exp.starts_with('-') { (0.0, 0usize) } else { (n, 0usize) } } else {
        match text.split_once('.') {
            None => (n, 0),
            Some((a, b)) => {
                let mut int: f64 = a.parse().unwrap_or(0.0);
                let mut frac: Vec<u8> = b.bytes().map(|c| c - b'0').collect();
                if frac.len() > 3 {
                    let up = frac[3] >= 5;
                    frac.truncate(3);
                    if up {
                        let mut k = 3;
                        loop { if k == 0 { int += 1.0; break } k -= 1; if frac[k] == 9 { frac[k] = 0 } else { frac[k] += 1; break } }
                    }
                }
                while frac.last() == Some(&0) { frac.pop(); }
                (int, frac.len())
            }
        }
    };
    let whole = v == 0;
    // CLDR 'many' for the romance languages: a whole number of millions
    let millions = whole && !text.contains('e') && i != 0.0 && i % 1_000_000.0 == 0.0;
    let (m10, m100) = (i % 10.0, i % 100.0);
    match lang.to_ascii_lowercase().as_str() {
        "en" | "de" | "nl" | "sv" => if i == 1.0 && whole { "one" } else { "other" },
        "ca" => if i == 1.0 && whole { "one" } else if millions { "many" } else { "other" },
        "da" => if (whole && i == 1.0) || (!whole && (i == 0.0 || i == 1.0)) { "one" } else { "other" },
        "nb" | "fi" | "et" => if i == 1.0 && whole { "one" } else { "other" },
        "es" => if i == 1.0 && whole { "one" } else if millions { "many" } else { "other" },
        "it" => if i == 1.0 && whole { "one" } else if millions { "many" } else { "other" },
        "pt" => if (i == 0.0 || i == 1.0) && !tag.split('-').skip(1).any(|s| s.eq_ignore_ascii_case("PT")) || (i == 1.0 && whole) { "one" } else if millions { "many" } else { "other" },
        "fr" => if i == 0.0 || i == 1.0 { "one" } else if millions { "many" } else { "other" },
        "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" => "other",
        "ru" | "uk" => {
            if !whole { "other" }
            else if m10 == 1.0 && m100 != 11.0 { "one" }
            else if (2.0..=4.0).contains(&m10) && !(12.0..=14.0).contains(&m100) { "few" }
            else { "many" }
        }
        "pl" => {
            if !whole { "other" }
            else if i == 1.0 { "one" }
            else if (2.0..=4.0).contains(&m10) && !(12.0..=14.0).contains(&m100) { "few" }
            else { "many" }
        }
        "cs" | "sk" => if !whole { "many" } else if i == 1.0 { "one" } else if (2.0..=4.0).contains(&i) { "few" } else { "other" },
        _ => "other",
    }
}

/// A catalogue set with a current locale and a record of the keys that were asked for and not found.
#[derive(Debug, Clone)]
pub struct Catalogue { catalogues: Value, fallback: String, current: String, missing: BTreeSet<String> }

impl Catalogue {
    /// `createCatalogue(catalogues, { fallback })`: the fallback is `"en"` unless one is given (and not empty).
    pub fn new(catalogues: Value, fallback: Option<&str>) -> Catalogue {
        let fallback = match fallback { Some(f) if !f.is_empty() => f.to_string(), _ => "en".to_string() };
        Catalogue { catalogues, current: fallback.clone(), fallback, missing: BTreeSet::new() }
    }

    /// Switches to a locale the catalogues hold, or to the fallback. Gives the locale now in use.
    pub fn set_locale(&mut self, l: &str) -> String {
        let known = matches!(self.catalogues.get(l), Some(c) if !c.is_null() && c.as_bool() != Some(false));
        self.current = if known { l.to_string() } else { self.fallback.clone() };
        self.current.clone()
    }

    pub fn locale(&self) -> &str { &self.current }

    fn lookup(&self, key: &str) -> Option<&Value> {
        for l in [&self.current, &self.fallback] {
            if let Some(m) = self.catalogues.get(l.as_str()).and_then(|c| c.get("messages")).and_then(|m| m.as_object()) {
                if let Some(v) = m.get(key) { return if v.is_null() { None } else { Some(v) } }
            }
        }
        None
    }

    /// The message for `key`, with `{placeholders}` filled from `params`; a number `params.n` picks the plural form (`key_one`, `key_other`, ...).
    pub fn t(&mut self, key: &str, params: Option<&Value>) -> String {
        let mut k = key.to_string();
        if let Some(Value::Number(n)) = params.and_then(|p| p.get("n")) {
            let n = n.as_f64().unwrap_or(f64::NAN);
            let cat = plural_category(&self.current, n);
            let pk = format!("{key}_{}", if self.lookup(&format!("{key}_{cat}")).is_some() { cat } else { "other" });
            if self.lookup(&pk).is_some() { k = pk }
        }
        let Some(m) = self.lookup(&k).map(crate::scene::js_str) else { self.missing.insert(key.to_string()); return format!("[{key}]") };
        let ch: Vec<char> = m.chars().collect();
        let (mut out, mut i) = (String::new(), 0usize);
        while i < ch.len() {
            if let Some(end) = placeholder_at(&ch, i) {
                let name: String = ch[i + 1..end - 1].iter().collect();
                match params.and_then(|p| p.get(&name)) { Some(v) => out.push_str(&crate::scene::js_str(v)), None => out.extend(&ch[i..end]) }
                i = end;
            } else { out.push(ch[i]); i += 1 }
        }
        out
    }

    /// The keys asked for and not found, sorted.
    pub fn missing(&self) -> Vec<String> {
        let mut v: Vec<String> = self.missing.iter().cloned().collect();
        v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        v
    }
}
