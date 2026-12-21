//! Selección conservadora de un fragmento a partir de datos reales de YouTube.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

pub(super) fn choose(value: &Value) -> Option<u32> {
    let points = value.as_array()?;
    if points.len() < 10 || points.len() > 10_000 {
        return None;
    }
    let mut bins = Vec::with_capacity(points.len());
    for p in points {
        let (a, b, v) = (
            p["start_time"].as_f64()?,
            p["end_time"].as_f64()?,
            p["value"].as_f64()?,
        );
        if !a.is_finite()
            || !b.is_finite()
            || !v.is_finite()
            || a < 0.0
            || b <= a
            || !(0.0..=1.0).contains(&v)
        {
            return None;
        }
        if let Some((_, prev, _)) = bins.last() {
            if (a - *prev as f64).abs() > 1.0 {
                return None;
            }
        } else if a > 1.0 {
            return None;
        }
        bins.push((a, b, v));
    }
    let duration = bins.last()?.1;
    if duration < 15.0 || duration > 86_400.0 {
        return None;
    }
    let min = bins.iter().map(|x| x.2).fold(f64::INFINITY, f64::min);
    let max = bins.iter().map(|x| x.2).fold(f64::NEG_INFINITY, f64::max);
    if max - min < 0.05 {
        return None;
    }
    bins.iter()
        .map(|b| b.0.min(duration - 15.0))
        .map(|start| {
            let score: f64 = bins
                .iter()
                .map(|(a, b, v)| (b.min(start + 15.0) - a.max(start)).max(0.0) * v)
                .sum();
            (start, score)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(start, _)| start.floor() as u32)
}

pub(super) fn load(url: &str, cache: &Path) -> Option<u32> {
    if let Ok(raw) = fs::read_to_string(cache) {
        return serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| choose(&v));
    }
    let output = Command::new("timeout")
        .args([
            "--kill-after=1",
            "25",
            "yt-dlp",
            "--ignore-config",
            "--no-playlist",
            "--skip-download",
            "--no-warnings",
            "--print",
            "%(heatmap)j",
            "--",
            url,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let data: Value = serde_json::from_slice(&output.stdout).ok()?;
    let _ = super::queue::atomic_write(cache, &data.to_string());
    choose(&data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn selects_real_peak_and_rejects_missing_or_flat_data() {
        let points: Vec<Value> = (0..30)
            .map(|i| json!({"start_time":i,"end_time":i+1,"value":if i >= 15 {0.9} else {0.1}}))
            .collect();
        assert_eq!(choose(&json!(points)), Some(15));
        let flat: Vec<Value> = (0..30)
            .map(|i| json!({"start_time":i,"end_time":i+1,"value":0.2}))
            .collect();
        assert_eq!(choose(&json!(flat)), None);
        assert_eq!(choose(&Value::Null), None);
        assert_eq!(
            choose(&json!([{"start_time":0,"end_time":1,"value":2}])),
            None
        );
    }
}
