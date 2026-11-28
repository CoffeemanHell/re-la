//! How alike songs feel: re-with's sound prints (each number against the library's spread) and moods (Navidrome's
//! tags; a song without any gets Energetic or Mellow from re-with's energy, at half weight, as the sound tells little
//! more). Measured on a real library: prints of one album sit closer than random pairs (AUC ≈ 0.7); moods guessed
//! from the nearest prints were no better than guessing the commonest words, so they are not guessed so.

use crate::dj::index::{Index, PRINT, Song};
use std::collections::HashMap;

/// Each print number's weight (12 bands, brightness, flatness, onsets, loudness range, major, pulse, moves, tempo):
/// fitted on a real library so songs of one album come out closest.
const W: [f32; PRINT] = [
    0.0576, 0.0576, 0.0576, 0.0576, 0.0576, 0.0576, 0.0576, 0.0576, 0.0576, 0.0576, 0.0576, 0.0576, 0.0737, 0.1382, 0.0, 0.0276, 0.0184,
    0.0184, 0.0184, 0.0138,
];
/// re-with's energy at or over which a song without mood tags counts as Energetic, at or under which as Mellow.
const ENERGETIC: f32 = 0.85;
const MELLOW: f32 = 0.3;
/// What a guessed mood counts for, against a tag.
const MADE: f32 = 0.5;

pub struct Feel {
    sd: [f32; PRINT],
    /// how telling each mood word is: rare ones more than ones half the library has
    idf: HashMap<u32, f32>,
    energetic: Option<u32>,
    mellow: Option<u32>,
}

impl Feel {
    /// The library's spread of prints and of moods.
    pub fn of(ix: &Index) -> Feel {
        let (mut sum, mut sq, mut n) = ([0f64; PRINT], [0f64; PRINT], 0usize);
        let mut count: HashMap<u32, u32> = HashMap::new();
        let mut tagged = 0u32;
        for s in &ix.songs {
            if let Some(p) = s.sound.and_then(|x| x.print) {
                for i in 0..PRINT {
                    sum[i] += f64::from(p[i]);
                    sq[i] += f64::from(p[i]).powi(2);
                }
                n += 1;
            }
            if !s.moods.is_empty() {
                tagged += 1;
                for &m in &s.moods {
                    *count.entry(m).or_default() += 1;
                }
            }
        }
        let mean: [f32; PRINT] = std::array::from_fn(|i| (sum[i] / n.max(1) as f64) as f32);
        let sd: [f32; PRINT] = std::array::from_fn(|i| ((sq[i] / n.max(1) as f64 - f64::from(mean[i]).powi(2)).max(0.0).sqrt() as f32).max(1e-6));
        let idf: HashMap<u32, f32> = count.into_iter().map(|(m, c)| (m, (1.0 + tagged as f32 / c as f32).ln())).collect();
        // only a word the library's mood tags use: the word list also holds artists, albums and genres
        let used = |w: &str| ix.word_id(w).filter(|m| idf.contains_key(m));
        let (energetic, mellow) = (used("Energetic"), used("Mellow"));
        Feel { sd, idf, energetic, mellow }
    }

    /// How alike two songs sound, 0..1 (a song of the same album ~0.5, a random one ~0.3); None without both prints.
    pub fn like(&self, a: &Song, b: &Song) -> Option<f32> {
        let (pa, pb) = (a.sound?.print?, b.sound?.print?);
        let d2: f32 = (0..PRINT).map(|i| W[i] * ((pa[i] - pb[i]) / self.sd[i]).powi(2)).sum();
        Some((-d2).exp())
    }

    /// The song's moods with what each counts for: its tags, else one guessed from its energy.
    pub fn moods(&self, s: &Song) -> Vec<(u32, f32)> {
        if !s.moods.is_empty() {
            return s.moods.iter().map(|&m| (m, 1.0)).collect();
        }
        let e = s.sound.map_or(-1.0, |x| x.energy);
        let made = if e >= ENERGETIC { self.energetic } else if (0.0..=MELLOW).contains(&e) { self.mellow } else { None };
        made.map(|m| vec![(m, MADE)]).unwrap_or_default()
    }

    /// The moods of these songs, each word with the most any of them gives it.
    pub fn context(&self, songs: &[&Song]) -> HashMap<u32, f32> {
        let mut c: HashMap<u32, f32> = HashMap::new();
        for s in songs {
            for (m, w) in self.moods(s) {
                let v = c.entry(m).or_default();
                *v = v.max(w);
            }
        }
        c
    }

    /// How much of the song's moods the context shares, rare words counting more, 0..1 (a guessed mood, of the song or
    /// of the context, counts for its weight); None when either has none.
    pub fn moods_near(&self, s: &Song, context: &HashMap<u32, f32>) -> Option<f32> {
        let mine = self.moods(s);
        if mine.is_empty() || context.is_empty() {
            return None;
        }
        let idf = |m: u32| self.idf.get(&m).copied().unwrap_or(1.0);
        let all: f32 = mine.iter().map(|&(m, _)| idf(m)).sum();
        let shared: f32 = mine.iter().map(|&(m, w)| w * context.get(&m).copied().unwrap_or(0.0) * idf(m)).sum();
        Some(shared / all.max(1e-6))
    }

    /// The feel part of a song's score: sounding like the song before it and like what plays now, and sharing their
    /// moods. −0.25..0.4; 0 when nothing is known.
    pub fn part(&self, s: &Song, prev: Option<&Song>, context: &[&Song], moods: &HashMap<u32, f32>) -> f64 {
        let near: Vec<f32> = context.iter().filter_map(|c| self.like(s, c)).collect();
        let near = (!near.is_empty()).then(|| near.iter().sum::<f32>() / near.len() as f32);
        let before = prev.and_then(|p| self.like(s, p));
        let sound = match (near, before) {
            (Some(a), Some(b)) => Some(0.5 * (a + b)),
            (a, b) => a.or(b),
        };
        let sound = sound.map_or(0.0, |v| 0.45 * (f64::from(v) - 0.35));
        let mood = self.moods_near(s, moods).map_or(0.0, |v| 0.4 * (f64::from(v) - 0.3));
        (sound + mood).clamp(-0.25, 0.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dj::index::Sound;
    use serde_json::json;

    fn ix() -> Index {
        let mut ix = Index::open(std::env::temp_dir().join(format!("re-la-feel-{}.json", std::process::id())));
        let song = |id: &str, moods: &[&str]| json!({"id": id, "title": id, "artist": "A", "moods": moods});
        for (id, moods) in [("dark1", &["Dark", "Heavy"][..]), ("dark2", &["Dark", "Heavy"]), ("calm", &["Calm", "Warm"]), ("none", &[]), ("loud", &[])] {
            ix.upsert(&song(id, moods), 1);
        }
        let print = |x: f32| Some(std::array::from_fn(|i| if i < 12 { -1.0 - x * (i as f32 / 12.0) } else { x }));
        for (id, x, e) in [("dark1", 0.1, 0.9), ("dark2", 0.15, 0.9), ("calm", 0.9, 0.2), ("none", 0.5, 0.2), ("loud", 0.12, 0.95)] {
            ix.set_sound(id, Sound { bpm: 100.0, energy: e, intro: e, outro: e, print: print(x), ..Sound::default() });
        }
        ix
    }

    #[test]
    fn alike_sounds_and_moods() {
        let mut ix = ix();
        ix.upsert(&json!({"id": "m", "title": "m", "artist": "Mellow"}), 1);
        let f = Feel::of(&ix);
        let g = |id: &str| ix.get(id).unwrap();
        let (near, far) = (f.like(g("dark1"), g("dark2")).unwrap(), f.like(g("dark1"), g("calm")).unwrap());
        assert!(near > 0.8 && far < 0.2, "{near} {far}");
        assert_eq!(f.like(g("dark1"), &Song::default()), None, "no print");
        let ctx = f.context(&[g("dark1")]);
        assert_eq!(f.moods_near(g("dark2"), &ctx), Some(1.0));
        assert_eq!(f.moods_near(g("calm"), &ctx), Some(0.0));
        // untagged: guessed from energy, at half weight; Mellow is not a word this library's moods use, so none
        // (not even with an artist named so)
        assert_eq!(f.moods(g("none")), vec![]);
        assert!(f.moods(g("loud")).is_empty(), "no Energetic tag in the library either");
        let after_dark = f.part(g("dark2"), Some(g("dark1")), &[g("dark1")], &ctx);
        let calm_after_dark = f.part(g("calm"), Some(g("dark1")), &[g("dark1")], &ctx);
        assert!(after_dark > 0.3 && calm_after_dark < -0.2, "{after_dark} {calm_after_dark}");
        assert_eq!(f.part(&Song::default(), None, &[], &HashMap::new()), 0.0);
    }

    #[test]
    fn guessed_moods_from_energy() {
        let mut ix = ix();
        ix.upsert(&json!({"id": "t", "title": "t", "artist": "B", "moods": ["Energetic", "Mellow"]}), 1);
        // a print too, so the feel part of t after itself is over 0.4 before the clamp
        ix.set_sound("t", Sound { bpm: 100.0, energy: 0.5, intro: 0.5, outro: 0.5, print: Some([0.3; PRINT]), ..Sound::default() });
        let f = Feel::of(&ix);
        let e = ix.word_id("Energetic").unwrap();
        assert_eq!(f.moods(ix.get("loud").unwrap()), vec![(e, MADE)]);
        assert_eq!(f.moods(ix.get("none").unwrap()), vec![(ix.word_id("Mellow").unwrap(), MADE)]);
        // a guessed mood shares at half weight, whichever side it is on
        let tagged = f.context(&[ix.get("t").unwrap()]);
        assert_eq!(f.moods_near(ix.get("loud").unwrap(), &tagged), Some(MADE));
        let guessed = f.context(&[ix.get("loud").unwrap()]);
        let e_only = Song { moods: vec![e], ..Song::default() };
        assert_eq!(f.moods_near(&e_only, &guessed), Some(MADE));
        // the feel part stays in its range
        let p = f.part(ix.get("t").unwrap(), Some(ix.get("t").unwrap()), &[ix.get("t").unwrap()], &tagged);
        assert_eq!(p, 0.4);
    }
}
