//! Separación, normalización y agrupación de nombres de artistas.
use super::*;

// "A / B", "A y B", "A | B", "A and B", "A, B", "A & B" -> ["A", "B"]
// Los nombres protegidos se sustituyen antes de separar para que una coma
// interna, como la de "Tyler, The Creator", no se interprete como separador.
pub(super) fn split_artists(s: &str) -> Vec<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return vec![];
    }
    if protected_artist_name(trimmed).is_some() {
        return vec![trimmed.to_string()];
    }

    const MARK: char = '\u{e000}';
    const END: char = '\u{e001}';
    let mut working = trimmed.to_string();
    let mut saved: Vec<(String, String)> = Vec::new();
    for &(canonical, _) in PROTECTED_NAMES {
        let needle = canonical.to_ascii_lowercase();
        loop {
            let lower = working.to_ascii_lowercase();
            let Some(start) = lower.find(&needle) else {
                break;
            };
            let end = start + needle.len();
            let token = format!("{MARK}{}{END}", saved.len());
            saved.push((token.clone(), working[start..end].to_string()));
            working.replace_range(start..end, &token);
        }
    }

    let mut parts = vec![working];
    for sep in ["/", "|", "&", ",", " y ", " and "] {
        let mut next = Vec::new();
        for part in parts {
            let lower = part.to_ascii_lowercase(); // mismo largo en bytes
            let mut start = 0;
            while let Some(i) = lower[start..].find(sep) {
                next.push(part[start..start + i].to_string());
                start += i + sep.len();
            }
            next.push(part[start..].to_string());
        }
        parts = next;
    }
    let mut out: Vec<String> = Vec::new();
    for part in parts {
        let mut t = part.trim().to_string();
        for (token, original) in &saved {
            t = t.replace(token, original);
        }
        if !t.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            out.push(t);
        }
    }
    if out.is_empty() {
        vec![s.trim().to_string()]
    } else {
        out
    }
}

const PROTECTED_NAMES: &[(&str, &str)] = &[
    ("Crosby, Stills, Nash & Young", "crosbystillsnashyoung"),
    ("Emerson, Lake & Palmer", "emersonlakepalmer"),
    ("Earth, Wind & Fire", "earthwindfire"),
    ("Tyler, The Creator", "tylerthecreator"),
];

pub(super) fn protected_artist_name(s: &str) -> Option<&'static str> {
    let key = artist_key(s).into_iter().collect::<String>();
    match key.as_str() {
        "tylerthecreator" => Some("Tyler, The Creator"),
        "earthwindfire" => Some("Earth, Wind & Fire"),
        "crosbystillsnashyoung" => Some("Crosby, Stills, Nash & Young"),
        "emersonlakepalmer" => Some("Emerson, Lake & Palmer"),
        _ => None,
    }
}

pub(super) fn canonical_artist_cache_path() -> PathBuf {
    home().join(".cache/teto-player/artistas-canonicos.json")
}

pub(super) fn load_canonical_artist_cache() -> HashMap<String, String> {
    fs::read_to_string(canonical_artist_cache_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub(super) fn save_canonical_artist_cache(cache: &HashMap<String, String>) {
    let path = canonical_artist_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(cache) {
        let _ = fs::write(path, text);
    }
}

#[cfg(test)]
mod artist_tests {
    use super::{canonical_artists, split_artists};
    use std::collections::HashMap;

    #[test]
    fn splits_artists() {
        assert_eq!(split_artists("A / B"), vec!["A", "B"]);
        assert_eq!(split_artists("Ana y Luis"), vec!["Ana", "Luis"]);
        assert_eq!(
            split_artists("A | B & C, D and E"),
            vec!["A", "B", "C", "D", "E"]
        );
        assert_eq!(split_artists("Yandel"), vec!["Yandel"]);
        assert_eq!(
            split_artists("Artista desconocido"),
            vec!["Artista desconocido"]
        );
        assert_eq!(
            split_artists("tyler, the creator"),
            vec!["tyler, the creator"]
        );
        assert_eq!(
            split_artists("Tyler, The Creator"),
            vec!["Tyler, The Creator"]
        );
        assert_eq!(
            split_artists("Drake, The Weeknd"),
            vec!["Drake", "The Weeknd"]
        );
        assert_eq!(
            split_artists("Tyler, The Creator & Frank Ocean"),
            vec!["Tyler, The Creator", "Frank Ocean"]
        );
        assert_eq!(
            split_artists("Earth, Wind & Fire / someone"),
            vec!["Earth, Wind & Fire", "someone"]
        );
        assert_eq!(
            split_artists("Drake, The Weeknd & Future"),
            vec!["Drake", "The Weeknd", "Future"]
        );
        let mut counts = HashMap::new();
        counts.insert("tyler, the creator".to_string(), 3);
        assert_eq!(
            canonical_artists(counts)["tyler, the creator"],
            "Tyler, The Creator"
        );
    }
}

// quita tildes y símbolos: "Beyoncé " -> "beyonce"
pub(super) fn artist_key(s: &str) -> Vec<char> {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

// ¿se diferencian en 1 letra como máximo? (cambiada, sobrante o faltante)
pub(super) fn within_one_edit(a: &[char], b: &[char]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if long.len() - short.len() > 1 {
        return false;
    }
    let mut i = 0;
    while i < short.len() && short[i] == long[i] {
        i += 1;
    }
    if i == short.len() {
        return true;
    }
    if short.len() == long.len() {
        short[i + 1..] == long[i + 1..]
    } else {
        short[i..] == long[i + 1..]
    }
}

// "McKlopedia Offical" -> "McKlopedia" (quita Official/Oficial/VEVO/Topic... al final)
pub(super) fn strip_noise(name: &str) -> String {
    let mut tokens: Vec<&str> = name.split_whitespace().collect();
    while tokens.len() > 1 {
        let key: String = artist_key(tokens[tokens.len() - 1]).into_iter().collect();
        let chars: Vec<char> = key.chars().collect();
        let noise = key.is_empty()
            || ["vevo", "topic", "channel", "canal"].contains(&key.as_str())
            || (chars.len() >= 6
                && (within_one_edit(&chars, &"official".chars().collect::<Vec<_>>())
                    || within_one_edit(&chars, &"oficial".chars().collect::<Vec<_>>())));
        if noise {
            tokens.pop();
        } else {
            break;
        }
    }
    tokens.join(" ")
}

// nombre tal cual salió -> nombre bonito (limpio, el más repetido de los parecidos)
pub(super) fn canonical_artists(counts: HashMap<String, usize>) -> HashMap<String, String> {
    let mut cleaned: HashMap<String, usize> = HashMap::new();
    let mut to_clean: HashMap<String, String> = HashMap::new();
    for (name, n) in counts {
        let clean = match protected_artist_name(&name) {
            Some(protected) => protected.to_string(),
            None => strip_noise(&name),
        };
        *cleaned.entry(clean.clone()).or_default() += n;
        to_clean.insert(name, clean);
    }
    let core = canonical_core(cleaned);
    to_clean
        .into_iter()
        .map(|(name, clean)| {
            let c = core.get(&clean).cloned().unwrap_or(clean);
            (name, c)
        })
        .collect()
}

pub(super) fn canonical_core(counts: HashMap<String, usize>) -> HashMap<String, String> {
    let mut names: Vec<(String, usize)> = counts.into_iter().collect();
    names.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut canon: Vec<(String, Vec<char>)> = Vec::new();
    let mut map = HashMap::new();
    for (name, _) in names {
        let display = protected_artist_name(&name).unwrap_or(&name).to_string();
        let key = artist_key(&display);
        let found = if name == "Artista desconocido" || key.is_empty() {
            None
        } else {
            canon.iter().find(|(_, ck)| {
                *ck == key || (key.len() >= 5 && ck.len() >= 5 && within_one_edit(&key, ck))
            })
        };
        match found {
            Some((c, _)) => {
                map.insert(name, c.clone());
            }
            None => {
                map.insert(name.clone(), display.clone());
                canon.push((display, key));
            }
        }
    }
    map
}

#[cfg(test)]
mod canon_tests {
    use super::*;

    #[test]
    fn merges_close_names() {
        let mut counts = HashMap::new();
        counts.insert("Bad Bunny".to_string(), 5);
        counts.insert("Bad Bunni".to_string(), 1);
        counts.insert("bad bunny".to_string(), 1);
        counts.insert("Beyoncé".to_string(), 2);
        counts.insert("Beyonce".to_string(), 1);
        counts.insert("Ana".to_string(), 3);
        counts.insert("Ane".to_string(), 1);
        let m = canonical_artists(counts);
        assert_eq!(m["Bad Bunni"], "Bad Bunny");
        assert_eq!(m["bad bunny"], "Bad Bunny");
        assert_eq!(m["Beyonce"], "Beyoncé");
        assert_eq!(m["Ane"], "Ane"); // nombres cortos no se juntan
        let mut c2 = HashMap::new();
        c2.insert("McKlopedia".to_string(), 3);
        c2.insert("McKlopedia Offical".to_string(), 2);
        c2.insert("McKlopedia - Topic".to_string(), 1);
        c2.insert("Official".to_string(), 1);
        let m2 = canonical_artists(c2);
        assert_eq!(m2["McKlopedia Offical"], "McKlopedia");
        assert_eq!(m2["McKlopedia - Topic"], "McKlopedia");
        assert_eq!(m2["Official"], "Official"); // si solo es eso, se deja
    }
}
