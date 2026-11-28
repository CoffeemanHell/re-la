//! Why the DJ picked a song, in a few words: from the biggest part of its score.

use crate::dj::Parts;
use crate::dj::index::Index;
use crate::dj::session::Tag;

/// A tag as a listener would name it, in English or Turkish.
pub fn tag_label(t: Tag, ix: &Index, en: bool) -> String {
    match t {
        Tag::Genre(w) | Tag::Artist(w) | Tag::Mood(w) => ix.word(w).to_string(),
        Tag::Lang(w) => {
            let code = ix.word(w);
            let names = [("tr", "Turkish", "Türkçe"), ("en", "English", "İngilizce"), ("de", "German", "Almanca"),
                ("es", "Spanish", "İspanyolca"), ("pt", "Portuguese", "Portekizce"), ("fr", "French", "Fransızca")];
            names.iter().find(|n| n.0 == code).map_or(code, |n| if en { n.1 } else { n.2 }).to_string()
        }
        Tag::Decade(d) => {
            let year = u32::from(d) * 10;
            if en {
                format!("{year}s")
            } else {
                // seksenler, doksanlar: the suffix follows the spoken tens
                let lar = matches!((year / 10) % 10, 1 | 3 | 4 | 6 | 9);
                format!("{year}'{}", if lar { "lar" } else { "ler" })
            }
        }
        Tag::Bpm(b) => format!("{} BPM", u32::from(b) * 10),
    }
}

/// The reason under a picked song, in English or Turkish: from the biggest part of its score.
pub fn sentence(en: bool, p: &Parts, fit_tag: Option<String>, genre: Option<String>, lang: Option<String>, seed_title: &str) -> String {
    // flow is a penalty (0: no acoustics to go by); a near-flat one is a modest reason, a jump none at all
    let smooth = if p.flow != 0.0 && p.flow > -0.05 { 0.3 } else { 0.0 };
    let parts = [(p.similar, 0), (p.fit, 1), (p.genre, 2), (p.lang, 3), (smooth, 4), (p.feel, 5)];
    let best = parts.iter().filter(|(v, _)| *v > 0.0).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, i)| *i);
    match best {
        Some(0) if !seed_title.is_empty() => {
            if en { format!("Similar to {seed_title}") } else { format!("{seed_title} şarkısına benzer") }
        }
        Some(1) if let Some(t) = fit_tag => {
            if en { format!("In line with the {t} you just heard") } else { format!("Az önce dinlediğin {t} çizgisinde") }
        }
        Some(2) if let Some(g) = genre => if en { format!("Close to {g}") } else { format!("{g} çizgisine yakın") },
        Some(3) if let Some(l) = lang => if en { format!("More in {l}") } else { format!("{l} devam") },
        Some(4) => if en { "Keeps the flow" } else { "Akışı koruyor" }.into(),
        Some(5) => if en { "Same feel as what plays" } else { "Çalanlarla aynı havada" }.into(),
        _ => if en { "Fits this sitting" } else { "Bu oturuma uygun" }.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_biggest_part() {
        let p = |similar: f64, fit: f64, lang: f64| Parts { similar, fit, lang, flow: -0.6, ..Parts::default() };
        assert_eq!(sentence(false, &p(0.8, 0.2, 0.0), None, None, None, "Song A"), "Song A şarkısına benzer");
        assert_eq!(sentence(false, &p(0.2, 0.9, 0.0), Some("Shoegaze".into()), None, None, "Song A"), "Az önce dinlediğin Shoegaze çizgisinde");
        assert_eq!(sentence(false, &p(0.0, 0.1, 0.9), None, None, Some("Türkçe".into()), ""), "Türkçe devam");
        assert_eq!(sentence(true, &p(0.0, 0.0, 0.0), None, None, None, ""), "Fits this sitting");
        let smooth = Parts { flow: 0.1, ..Parts::default() };
        assert_eq!(sentence(true, &smooth, None, None, None, ""), "Keeps the flow");
        let jumpy = Parts { fit: 0.2, flow: -0.1, ..Parts::default() };
        assert_ne!(sentence(true, &jumpy, None, None, None, ""), "Keeps the flow");
        let alike = Parts { fit: 0.1, feel: 0.3, ..Parts::default() };
        assert_eq!(sentence(false, &alike, None, None, None, ""), "Çalanlarla aynı havada");
    }

    #[test]
    fn decade_suffix() {
        let ix = Index::open(std::env::temp_dir().join("re-la-why-none.json"));
        assert_eq!(tag_label(Tag::Decade(198), &ix, false), "1980'ler");
        assert_eq!(tag_label(Tag::Decade(199), &ix, false), "1990'lar");
    }
}
