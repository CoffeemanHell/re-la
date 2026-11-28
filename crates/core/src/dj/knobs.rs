//! The DJ's numbers. Three are the listener's (the settings windows write them): how strongly to stay in the
//! language that plays, how smooth the flow from song to song should be, and how many songs each refill adds. The rest
//! are fixed.

use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Knobs {
    /// how strongly to stay in the language of what plays, 0-100
    pub language: i32,
    /// how strongly to avoid jumps in tempo and energy from one song to the next, 0-100
    pub smooth: i32,
    /// songs added each time the queue runs low (the next refill follows on from the last of them)
    pub batch: i32,
    /// leaving before this share of a song (and before skip_max_sec) is an early skip
    pub skip_share: f64,
    pub skip_max_sec: f64,
    /// from this share on, a song counts as heard in full
    pub full_share: f64,
    /// a song Navidrome says was played this many days ago or sooner is held back (more so in the first half)
    pub repeat_days: u32,
    /// songs per artist counting the last 10 and those coming up
    pub artist_max: i32,
    /// this many early skips within search_ms: the listener is looking for something else
    pub search_skips: usize,
    pub search_ms: f64,
    /// a sitting ends after this long without a song ending
    pub idle_ms: f64,
    /// share of the sitting's taste left after each song
    pub fade: f32,
}

impl Default for Knobs {
    fn default() -> Knobs {
        Knobs {
            language: 80,
            smooth: 50,
            batch: 5,
            skip_share: 0.3,
            skip_max_sec: 180.0,
            full_share: 0.9,
            repeat_days: 7,
            artist_max: 2,
            search_skips: 2,
            search_ms: 90_000.0,
            idle_ms: 30.0 * 60_000.0,
            fade: 0.7,
        }
    }
}

/// (key, default, min, max) of the DJ options the settings windows show; "back to defaults" resets these.
pub const RANGES: &[(&str, i64, i64, i64)] = &[("radioLanguage", 80, 0, 100), ("djSmooth", 50, 0, 100), ("radioBatch", 5, 1, 30)];

impl Knobs {
    /// From the options; a missing or non-integer value takes the default, one out of range the nearest end.
    pub fn from_options(o: &Map<String, Value>) -> Knobs {
        let get = |k: &str| {
            let (_, def, lo, hi) = RANGES.iter().find(|r| r.0 == k).copied().unwrap_or((k, 0, 0, 0));
            o.get(k).and_then(Value::as_i64).unwrap_or(def).clamp(lo, hi) as i32
        };
        Knobs { language: get("radioLanguage"), smooth: get("djSmooth"), batch: get("radioBatch"), ..Knobs::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_match_constants() {
        let o = crate::player::default_options();
        assert_eq!(Knobs::from_options(&o), Knobs::default());
        assert_eq!(Knobs::from_options(&Map::new()), Knobs::default());
        for (k, def, ..) in RANGES {
            assert_eq!(o.get(*k).and_then(Value::as_i64), Some(*def), "{k} in the default options");
        }
    }

    #[test]
    fn bad_values_fall_back() {
        let o = json!({"radioLanguage": "abc", "djSmooth": 1000, "radioBatch": 0});
        let k = Knobs::from_options(o.as_object().unwrap());
        assert_eq!((k.language, k.smooth, k.batch), (80, 100, 1));
    }
}
