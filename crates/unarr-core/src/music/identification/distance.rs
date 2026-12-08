//! Lidarr's `Distance`: weighted penalties, normalised by their maximum.

use crate::music::decision::mapping::levenshtein_coefficient;

/// `Distance.Weights`.
pub fn weight(key: &str) -> f64 {
    match key {
        "source" => 2.0,
        "artist" => 3.0,
        "album" => 3.0,
        "media_count" => 1.0,
        "media_format" => 1.0,
        "year" => 1.0,
        "country" => 0.5,
        "label" => 0.5,
        "catalog_number" => 0.5,
        "album_disambiguation" => 0.5,
        "album_id" => 5.0,
        "tracks" => 2.0,
        "missing_tracks" => 0.6,
        "unmatched_tracks" => 0.9,
        "track_title" => 3.0,
        "track_artist" => 2.0,
        "track_index" => 1.0,
        "track_length" => 2.0,
        "recording_id" => 10.0,
        _ => 0.0,
    }
}

/// The penalties by key, in the order they were first added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Distance {
    pub penalties: Vec<(&'static str, Vec<f64>)>,
}

/// `string.RemoveAccent`: the non-spacing marks of the canonical
/// decomposition taken out.
pub fn remove_accent(s: &str) -> String {
    crate::parser::title::remove_accent(s)
}

/// `Distance.Clean`: lower case, accents off, letters and digits only.
fn clean(s: &str) -> String {
    remove_accent(&s.to_lowercase())
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

impl Distance {
    pub fn new() -> Distance {
        Distance::default()
    }

    /// `Reasons`: the keys with a penalty, `_` read as a space.
    pub fn reasons(&self) -> String {
        let keys: Vec<String> = self
            .penalties
            .iter()
            .filter(|(_, v)| v.iter().cloned().fold(f64::MIN, f64::max) > 0.0)
            .map(|(k, _)| k.replace('_', " "))
            .collect();
        if keys.is_empty() {
            String::new()
        } else {
            format!("[{}]", keys.join(", "))
        }
    }

    fn max_of<'a>(it: impl Iterator<Item = &'a (&'static str, Vec<f64>)>) -> f64 {
        it.map(|(k, v)| v.len() as f64 * weight(k)).sum()
    }

    fn raw_of<'a>(it: impl Iterator<Item = &'a (&'static str, Vec<f64>)>) -> f64 {
        it.map(|(k, v)| v.iter().sum::<f64>() * weight(k)).sum()
    }

    pub fn max_distance(&self) -> f64 {
        Self::max_of(self.penalties.iter())
    }

    pub fn raw_distance(&self) -> f64 {
        Self::raw_of(self.penalties.iter())
    }

    pub fn normalized_distance(&self) -> f64 {
        let max = self.max_distance();
        if max > 0.0 {
            self.raw_distance() / max
        } else {
            0.0
        }
    }

    /// `NormalizedDistanceExcluding(keys)`.
    pub fn normalized_distance_excluding(&self, keys: &[&str]) -> f64 {
        let kept = || self.penalties.iter().filter(|(k, _)| !keys.contains(k));
        let max = Self::max_of(kept());
        if max > 0.0 {
            Self::raw_of(kept()) / max
        } else {
            0.0
        }
    }

    pub fn add(&mut self, key: &'static str, dist: f64) {
        match self.penalties.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(dist),
            None => self.penalties.push((key, vec![dist])),
        }
    }

    pub fn add_ratio(&mut self, key: &'static str, value: f64, target: f64) {
        let dist = if target > 0.0 {
            value.min(target).max(0.0) / target
        } else {
            0.0
        };
        self.add(key, dist);
    }

    pub fn add_number(&mut self, key: &'static str, value: i64, target: i64) {
        let diff = (value - target).abs();
        if diff > 0 {
            for _ in 0..diff {
                self.add(key, 1.0);
            }
        } else {
            self.add(key, 0.0);
        }
    }

    pub fn add_string(&mut self, key: &'static str, value: Option<&str>, target: Option<&str>) {
        let v = clean(value.unwrap_or(""));
        let t = clean(target.unwrap_or(""));
        if v.trim().is_empty() && !t.trim().is_empty() {
            self.add(key, 1.0);
        } else if v.trim().is_empty() && t.trim().is_empty() {
            self.add(key, 0.0);
        } else {
            self.add(key, 1.0 - levenshtein_coefficient(&v, &t));
        }
    }

    pub fn add_bool(&mut self, key: &'static str, expr: bool) {
        self.add(key, if expr { 1.0 } else { 0.0 });
    }

    pub fn add_equality<T: PartialEq>(&mut self, key: &'static str, value: &T, options: &[T]) {
        self.add(key, if options.contains(value) { 0.0 } else { 1.0 });
    }

    /// `AddPriority(key, value, options)`.
    pub fn add_priority<T: PartialEq>(&mut self, key: &'static str, value: &T, options: &[T]) {
        let unit = 1.0
            / if options.is_empty() {
                1.0
            } else {
                options.len() as f64
            };
        match options.iter().position(|o| o == value) {
            None => self.add(key, 1.0),
            Some(i) => self.add(key, i as f64 * unit),
        }
    }

    /// `AddPriority(key, values, options)`.
    pub fn add_priority_any<T: PartialEq>(&mut self, key: &'static str, values: &[T], options: &[T]) {
        for (i, o) in options.iter().enumerate() {
            if values.contains(o) {
                self.add(key, i as f64 / options.len() as f64);
                return;
            }
        }
        self.add(key, 1.0);
    }
}
