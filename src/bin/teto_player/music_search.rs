//! Resultados públicos de YouTube. Si cambia el formato, se conserva yt-dlp.
use super::*;

const CACHE_LIMIT: usize = 12;
const MAX_AGE: Duration = Duration::from_secs(600);

#[derive(Default)]
pub(super) struct Recent(VecDeque<(String, Instant, Vec<SearchTrack>)>);

impl Recent {
    pub fn get(&mut self, key: &str) -> Option<Vec<SearchTrack>> {
        self.0.retain(|(_, time, _)| time.elapsed() < MAX_AGE);
        self.0
            .iter()
            .find(|(q, _, _)| q == key)
            .map(|(_, _, tracks)| tracks.clone())
    }

    pub fn insert(&mut self, key: String, tracks: &[SearchTrack]) {
        if tracks.is_empty() {
            return;
        }
        self.0.retain(|(q, _, _)| q != &key);
        self.0.push_front((key, Instant::now(), tracks.to_vec()));
        self.0.truncate(CACHE_LIMIT);
    }
}

pub(super) fn key(query: &str) -> String {
    query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(super) fn find(query: &str) -> Result<Vec<SearchTrack>, String> {
    let mut list = match public_results(query) {
        Some(list) => list,
        None => yt_search_tracks(query)?,
    };
    online::rank_music(&mut list, query);
    list.truncate(10);
    Ok(list)
}

fn public_results(query: &str) -> Option<Vec<SearchTrack>> {
    let out = tool_command("curl")
        .args([
            "-q",
            "-fsS",
            "--compressed",
            "--max-time",
            "4",
            "--max-filesize",
            "4194304",
            "--get",
            "https://www.youtube.com/results",
            "--data-urlencode",
        ])
        .arg(format!("search_query={query}"))
        // Filtro de videos del buscador, sin canales ni listas.
        .args(["--data-raw", "sp=EgIQAQ%253D%253D"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_page(std::str::from_utf8(&out.stdout).ok()?)
}

fn parse_page(page: &str) -> Option<Vec<SearchTrack>> {
    // Leer solo el JSON inicial, sin ejecutar scripts de la página.
    let (_, data) = page.split_once("ytInitialData = ")?;
    let json = serde_json::Deserializer::from_str(data)
        .into_iter::<Value>()
        .next()?
        .ok()?;
    let sections = json
        .pointer(
            "/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents",
        )?
        .as_array()?;
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for section in sections {
        let Some(rows) = section
            .pointer("/itemSectionRenderer/contents")
            .and_then(Value::as_array)
        else {
            continue;
        };
        for row in rows {
            let Some(track) = video(&row["videoRenderer"]) else {
                continue;
            };
            if seen.insert(track.id.clone()) {
                results.push(track);
            }
        }
    }
    (!results.is_empty()).then_some(results)
}

fn video(row: &Value) -> Option<SearchTrack> {
    let id = row["videoId"].as_str()?;
    video_source::youtube_url(&format!("https://youtu.be/{id}"))
        .filter(|url| url.ends_with(&format!("?v={id}")))?;
    let title: String = row["title"]["runs"]
        .as_array()?
        .iter()
        .filter_map(|run| run["text"].as_str())
        .collect();
    if title.trim().is_empty() {
        return None;
    }
    let duration = row["lengthText"]["simpleText"].as_str().and_then(|stamp| {
        stamp.split(':').try_fold(0u32, |n, part| {
            n.checked_mul(60)?.checked_add(part.parse().ok()?)
        })
    });
    Some(SearchTrack {
        id: id.into(),
        title,
        uploader: row["ownerText"]["runs"][0]["text"]
            .as_str()
            .or_else(|| row["shortBylineText"]["runs"][0]["text"].as_str())?
            .into(),
        duration: duration.map(f64::from),
        thumbnail: format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry() -> Value {
        serde_json::json!({"videoId":"sMcWOaJFuw0", "title":{"runs":[{"text":"Care"},{"text":"free"}]},
            "ownerText":{"runs":[{"text":"Kevin MacLeod"}]}, "lengthText":{"simpleText":"1:03:26"}})
    }

    #[test]
    fn page_ignores_ads_duplicates_and_untrusted_ids() {
        let mut bad = entry();
        bad["videoId"] = "sMcWOaJFuw0?x".into();
        let json = serde_json::json!({"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{
        "sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[
            {"videoRenderer":entry()},{"adSlotRenderer":{}},{"videoRenderer":bad},{"videoRenderer":entry()}
        ]}}]}}}}});
        let rows = parse_page(&format!("<script>var ytInitialData = {json};</script>")).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].duration, Some(3806.));
        assert_eq!(rows[0].title, "Carefree");
        assert!(parse_page("ytInitialData = {};").is_none());
        assert!(parse_page("<html>consent</html>").is_none());
    }

    #[test]
    fn recent_results_are_bounded_and_expire_without_recording_empty_lists() {
        let mut cache = Recent::default();
        let track = video(&entry()).unwrap();
        for i in 0..=CACHE_LIMIT {
            cache.insert(i.to_string(), std::slice::from_ref(&track));
        }
        assert!(cache.get("0").is_none());
        cache.insert(key("  GET   You "), &[track]);
        assert!(cache.get("get you").is_some());
        cache.0.front_mut().unwrap().1 -= MAX_AGE;
        assert!(cache.get("get you").is_none());
        cache.insert("empty".into(), &[]);
        assert!(cache.get("empty").is_none());
    }
}
