//! A song's lyrics as the apps show them, worked out once for both: from getLyricsBySongId (OpenSubsonic
//! structuredLyrics, songLyrics v2 with `enhanced`) or SUB/WAVE's lyrics of the track on air.
//!
//! The answer is `{"synced", "offset", "lines"}`; each line is `{"start", "value", "side"}` and, when they apply,
//! `words` ([{start, value}], each word keeping the spaces after it), `who` (the singer), `bg` (backing vocals sung
//! with it), `end`, `bgEnd`, and `gap: true` with `until` for an instrumental break. `side`: -1 the main voice, 1
//! another voice, 0 a group or a break. Times are ms on the song's clock; `offset` > 0 shows lines sooner.
use crate::queue::text;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// Breaks shorter than this stay as they are.
const MIN_GAP: i64 = 5000;
/// shortcut: 300 characters of backing vocals per line, and of a singer's name, keep one row's layout small; a real song
/// has far fewer. Raise it when one is cut
const MAX_TEXT: usize = 300;

/// How many singers' parts without a text of their own show the line's: a broken reply can have thousands.
const MAX_COPIES: usize = 8;

#[derive(Clone, Debug, PartialEq)]
struct Line {
    start: i64,
    value: String,
    words: Option<Vec<(i64, String)>>,
    side: i64,
    who: Option<String>,
    bg: Option<String>,
    end: Option<i64>,
    bg_end: Option<i64>,
    until: Option<i64>, // a break, until then
}

impl Line {
    fn plain(start: i64, value: String, side: i64) -> Line {
        Line { start, value, words: None, side, who: None, bg: None, end: None, bg_end: None, until: None }
    }

    fn gap(start: i64, until: i64) -> Line {
        Line { until: Some(until), ..Line::plain(start, String::new(), 0) }
    }

    /// Backing vocals alone are still singing.
    fn blank(&self) -> bool {
        self.words.is_none() && self.bg.is_none() && self.value.trim().is_empty()
    }

    fn json(&self) -> Value {
        let mut o = Map::new();
        o.insert("start".into(), self.start.into());
        o.insert("value".into(), self.value.clone().into());
        o.insert("side".into(), self.side.into());
        if let Some(w) = &self.words {
            o.insert("words".into(), w.iter().map(|(s, v)| json!({"start": s, "value": v})).collect());
        }
        for (k, v) in [("who", &self.who), ("bg", &self.bg)] {
            if let Some(v) = v {
                o.insert(k.into(), v.clone().into());
            }
        }
        for (k, v) in [("end", self.end), ("bgEnd", self.bg_end), ("until", self.until)] {
            if let Some(v) = v {
                o.insert(k.into(), v.into());
            }
        }
        if self.until.is_some() {
            o.insert("gap".into(), true.into());
        }
        Value::Object(o)
    }
}

/// A time in ms: a number, or a number as text; None for anything else, and beyond 1e12 (30 years), where the breaks'
/// differences could overflow.
fn num(v: &Value) -> Option<i64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).filter(|f: &f64| f.abs() < 1e12).map(|f| f.round() as i64)
}

/// The lyrics in a getLyricsBySongId answer: the main track (else whatever there is), the synced one if any.
pub fn pick(reply: &Value) -> Value {
    let all: Vec<&Value> = reply["lyricsList"]["structuredLyrics"].as_array().into_iter().flatten().filter(|t| t.is_object()).collect();
    let main: Vec<&Value> = all.iter().copied().filter(|t| matches!(text(&t["kind"]).as_str(), "" | "main")).collect();
    let tracks = if main.is_empty() { &all } else { &main };
    match tracks.iter().find(|t| t["synced"] == true).or(tracks.first()) {
        Some(t) => parse(t),
        None => json!({"synced": false, "offset": 0, "lines": []}),
    }
}

/// One track: a structuredLyrics entry (`line`, `cueLine`, `agents`) or SUB/WAVE's lyrics (`lines`, the same line shape).
pub fn parse(track: &Value) -> Value {
    let list = |k: &str| track[k].as_array().into_iter().flatten().filter(|l| l.is_object()).collect::<Vec<_>>();
    let lines: Vec<Line> = list("line")
        .into_iter()
        .chain(list("lines"))
        .map(|l| {
            let mut out = split(num(&l["start"]).unwrap_or(0), &text(&l["value"]));
            out.end = num(&l["end"]).filter(|e| *e > out.start); // an end not after the start is none
            out
        })
        .collect();
    let synced = track["synced"] == true;
    let offset = num(&track["offset"]).unwrap_or(0);
    let cued = with_cues(lines, &list("cueLine"), &list("agents"));
    let lines = if synced { with_gaps(cued, offset) } else { cued };
    json!({"synced": synced, "offset": offset, "lines": lines.iter().map(Line::json).collect::<Vec<_>>()})
}

/// "v1:" / "v2:" / "v1000:" before a line (enhanced LRC duets): its side and the rest; v1000 is everyone.
fn voice(raw: &str) -> Option<(i64, &str)> {
    let rest = raw.trim_start().strip_prefix('v')?;
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let after = rest[digits..].strip_prefix(':').filter(|_| digits > 0)?;
    let side = match &rest[..digits] {
        "1" => -1,
        "1000" => 0,
        _ => 1,
    };
    Some((side, after.trim_start()))
}

/// An enhanced LRC tag `<mm:ss.xx>` at the start of `s`: its time in ms and its length.
fn tag(s: &str) -> Option<(i64, usize)> {
    let inner = s.strip_prefix('<')?;
    let close = inner.bytes().take(32).position(|b| b == b'>')?; // a tag is short: not the rest of a long line each time
    let (min, sec) = inner[..close].split_once(':')?;
    let (whole, frac) = sec.split_once('.').unwrap_or((sec, "0"));
    let digits = |d: &str| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit());
    if !(digits(min) && digits(whole) && digits(frac)) {
        return None;
    }
    let ms = (min.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()?) * 1000.0;
    Some((ms.round() as i64, close + 2))
}

/// A line's text: its voice prefix taken off, and with enhanced LRC a word after each tag; whitespace between tags
/// joins the word before it.
fn split(start: i64, raw: &str) -> Line {
    let (side, value) = voice(raw).unwrap_or((-1, raw));
    let mut words: Vec<(i64, String)> = vec![];
    let take = |words: &mut Vec<(i64, String)>, at: i64, t: &str| {
        if !t.trim().is_empty() {
            words.push((at, t.to_string()));
        } else if let Some(last) = words.last_mut() {
            last.1.push_str(t);
        }
    };
    let (mut at, mut from, mut i, mut tagged) = (start, 0, 0, false);
    while let Some(k) = value[i..].find('<') {
        let p = i + k;
        match tag(&value[p..]) {
            Some((ms, len)) => {
                take(&mut words, at, &value[from..p]);
                (at, from, i, tagged) = (ms, p + len, p + len, true);
            }
            None => i = p + 1,
        }
    }
    if !tagged {
        return Line::plain(start, value.trim().to_string(), side);
    }
    take(&mut words, at, &value[from..]);
    let joined: String = words.iter().map(|w| w.1.as_str()).collect();
    Line { words: (!words.is_empty()).then_some(words), ..Line::plain(start, joined.trim().to_string(), side) }
}

/// cueLine[].cue: timed pieces of line[index], found in order in cueLine.value; a piece not found keeps the line plain.
/// With agents (songLyrics v2) each cueLine is one singer's part: a line sung by several becomes one line per part,
/// backing vocals (role bg) go under the part before them unless the line has no other part.
fn with_cues(lines: Vec<Line>, cue_lines: &[&Value], agents: &[&Value]) -> Vec<Line> {
    let role: HashMap<String, String> = agents.iter().map(|a| (text(&a["id"]), text(&a["role"]))).collect();
    let name: HashMap<String, String> =
        agents.iter().map(|a| (text(&a["id"]), text(&a["name"]).chars().take(MAX_TEXT).collect())).filter(|(_, n): &(_, String)| !n.is_empty()).collect();
    let mut parts: HashMap<i64, Vec<&Value>> = HashMap::new();
    for c in cue_lines {
        parts.entry(num(&c["index"]).unwrap_or(-1)).or_default().push(c);
    }
    let shared = parts.values().any(|p| p.len() > 1);
    let mut out = vec![];
    for (i, l) in lines.into_iter().enumerate() {
        let Some(cs) = parts.get(&(i as i64)) else {
            out.push(l);
            continue;
        };
        let mut got: Vec<Line> = vec![];
        let mut copies = std::iter::repeat_n(&l.value, MAX_COPIES);
        let mut bgs: HashMap<usize, (String, Option<i64>)> = HashMap::new(); // by the part they go under, and their end
        for c in cs {
            let agent = text(&c["agentId"]);
            let r = role.get(&agent).map(String::as_str).unwrap_or("");
            let v = text(&c["value"]);
            // shortcut: backing vocals are shown plain, without word timing; time them word by word when they should
            // light up like the lead
            if r == "bg" && !got.is_empty() {
                let b = bgs.entry(got.len() - 1).or_default();
                if b.0.chars().take(MAX_TEXT).count() < MAX_TEXT && !v.trim().is_empty() {
                    if !b.0.is_empty() {
                        b.0.push(' ');
                    }
                    b.0.push_str(&v);
                }
                if let Some(e) = num(&c["end"]) {
                    b.1 = Some(b.1.map_or(e, |x| x.max(e))); // no break while they still sing
                }
                continue;
            }
            let side = match r {
                "" => l.side,
                "main" => -1,
                "voice" => 1,
                _ => 0,
            };
            let who = name.get(&agent).cloned();
            // a part's text may differ from the line's, and its cues belong to it; a part without one has the line's
            let v = if v.is_empty() {
                let Some(t) = copies.next() else { continue };
                t.clone()
            } else {
                v
            };
            // one of several parts: its own text and start, even without word timing
            let mut base = if cs.len() > 1 {
                Line { who, end: l.end, ..Line::plain(num(&c["start"]).unwrap_or(l.start), v.clone(), side) }
            } else {
                Line { side, who, ..l.clone() }
            };
            // the part's end (Navidrome sends it on cueLine only): breaks after the line are found from it, the later
            // of it and line.end (the line may run on past this part)
            if let Some(e) = num(&c["end"]).filter(|e| *e > base.start) {
                base.end = Some(base.end.map_or(e, |x| x.max(e)));
            }
            let cues: Vec<(i64, String)> =
                c["cue"].as_array().into_iter().flatten().map(|q| (num(&q["start"]).unwrap_or(0), text(&q["value"]))).collect();
            let mut at = 0;
            let pos: Option<Vec<usize>> = cues
                .iter()
                .map(|(_, q)| {
                    let p = at + v[at..].find(q.as_str())?;
                    at = p + q.len();
                    Some(p)
                })
                .collect();
            let Some(pos) = pos.filter(|p| !p.is_empty()) else {
                got.push(base); // no cues, or they do not match the text: a plain line
                continue;
            };
            let words = (0..cues.len())
                .map(|k| (cues[k].0, v[if k == 0 { 0 } else { pos[k] }..pos.get(k + 1).copied().unwrap_or(v.len())].to_string()))
                .collect();
            got.push(Line { value: v, words: Some(words), ..base });
        }
        for (k, mut g) in got.into_iter().enumerate() {
            if let Some((b, end)) = bgs.remove(&k).filter(|(b, _)| !b.is_empty()) {
                g.bg = Some(b.chars().take(MAX_TEXT).collect());
                g.bg_end = end.filter(|e| *e > g.start); // apart from `end`, which the words' progress reads
            }
            out.push(g);
        }
    }
    // a later part must not come before the next line: the lines are read in start order (ties keep their order)
    if shared {
        out.sort_by_key(|l| l.start);
    }
    out
}

/// Instrumental breaks of 5 s or more become lines of their own: before the first line (on the playback clock, so
/// after `offset`), a run of empty LRC lines, and the time after the latest end so far (lines may overlap) up to the
/// next line.
fn with_gaps(lines: Vec<Line>, offset: i64) -> Vec<Line> {
    let Some(first) = lines.first() else { return lines };
    let mut out = vec![];
    if first.start - offset >= MIN_GAP {
        out.push(Line::gap(offset, first.start));
    }
    let mut latest = i64::MIN;
    let mut i = 0;
    while i < lines.len() {
        let l = &lines[i];
        if l.blank() {
            let mut j = i + 1;
            while j < lines.len() && lines[j].blank() {
                j += 1;
            }
            let start = l.start.max(latest); // no break while an earlier line still sings
            match lines.get(j).filter(|n| n.start - start >= MIN_GAP) {
                // the empty lines after it are part of it
                Some(n) => out.push(Line { start, side: 0, until: Some(n.start), ..l.clone() }),
                None => out.extend_from_slice(&lines[i..j]), // too short: the run stays as it is
            }
            i = j;
            continue;
        }
        out.push(l.clone());
        i += 1;
        let Some(end) = l.end.max(l.bg_end) else { continue };
        latest = latest.max(end);
        if let Some(next) = lines.get(i).filter(|n| n.start - latest >= MIN_GAP) {
            out.push(Line::gap(latest, next.start));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(structured: Value) -> Value {
        json!({"lyricsList": {"structuredLyrics": structured}})
    }
    fn values(ly: &Value) -> Vec<&str> {
        ly["lines"].as_array().unwrap().iter().map(|l| l["value"].as_str().unwrap()).collect()
    }
    fn field<'a>(ly: &'a Value, k: &str) -> Vec<&'a Value> {
        ly["lines"].as_array().unwrap().iter().map(|l| &l[k]).collect()
    }
    fn words(l: &Value) -> Vec<(i64, &str)> {
        l["words"].as_array().unwrap().iter().map(|w| (w["start"].as_i64().unwrap(), w["value"].as_str().unwrap())).collect()
    }
    fn synced() -> Value {
        json!({"synced": true, "line": [{"start": 1000, "value": "bir"}, {"start": 5000, "value": "iki"}, {"start": 10000, "value": "üç"}]})
    }

    #[test]
    fn the_synced_main_track_wins() {
        let unsynced = json!({"synced": false, "line": [{"value": "düz"}]});
        let translation = json!({"kind": "translation", "synced": true, "line": [{"start": 0, "value": "çeviri"}]});
        let ly = pick(&reply(json!([unsynced, translation, synced()])));
        assert_eq!((ly["synced"].clone(), values(&ly)), (json!(true), vec!["bir", "iki", "üç"]));
        assert_eq!(values(&pick(&reply(json!([translation])))), ["çeviri"], "only a translation: shown");
        assert_eq!(pick(&json!({})), json!({"synced": false, "offset": 0, "lines": []}));
        assert_eq!(pick(&reply(json!("nope")))["lines"], json!([]));
    }

    #[test]
    fn a_part_without_text_keeps_the_lines() {
        let ly = |cue: Value| {
            parse(&json!({"synced": true, "agents": [{"id": "a", "role": "main"}, {"id": "b", "role": "bg"}],
                "line": [{"start": 0, "value": "Hey there"}],
                "cueLine": [{"index": 0, "agentId": "a", "cue": cue}, {"index": 0, "value": "ooh", "agentId": "b"}]}))
        };
        let timed = ly(json!([{"start": 0, "value": "Hey"}, {"start": 500, "value": "there"}]));
        assert_eq!((values(&timed), &timed["lines"][0]["bg"]), (vec!["Hey there"], &json!("ooh")));
        assert_eq!(words(&timed["lines"][0]), [(0, "Hey "), (500, "there")]);
        assert_eq!(values(&ly(json!([]))), ["Hey there"], "without cues too");
        let both = parse(&json!({"synced": true, "agents": [{"id": "a", "role": "main", "name": "A"}, {"id": "b", "role": "voice", "name": "B"}],
            "line": [{"start": 0, "value": "Hey there"}],
            "cueLine": [{"index": 0, "agentId": "a"}, {"index": 0, "agentId": "b", "start": 400, "cue": [{"start": 400, "value": "there"}]}]}));
        assert_eq!((values(&both), field(&both, "who")), (vec!["Hey there"; 2], vec![&json!("A"), &json!("B")]), "each singer");
        assert_eq!((field(&both, "start"), words(&both["lines"][1])), (vec![&json!(0), &json!(400)], vec![(400, "Hey there")]));
    }

    /// A broken or hostile server's text must not stall the station's worker: read again for every `<`, cue and part, this took 27 s.
    #[test]
    fn huge_broken_text_is_read_in_one_pass() {
        let t = std::time::Instant::now();
        let n = 1 << 20;
        assert_eq!(split(0, &"<".repeat(n)).value.len(), n);
        let cues: Vec<Value> = (0..20_000).map(|_| json!({"start": 0, "value": "y"})).collect();
        let bg: Vec<Value> = (0..20_000).map(|_| json!({"index": 0, "value": "x".repeat(50), "agentId": "b"})).collect();
        let long = "x".repeat(n);
        let mut cue_lines = vec![json!({"index": 0, "value": long, "agentId": "a", "cue": cues}), json!({"index": 0, "value": long, "agentId": "b"})];
        cue_lines.extend(bg);
        let ly = parse(&json!({"agents": [{"id": "b", "role": "bg"}], "line": [{"start": 0, "value": "a"}], "cueLine": cue_lines}));
        assert_eq!(ly["lines"][0]["bg"].as_str().unwrap().len(), MAX_TEXT);
        assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    }

    #[test]
    fn times_out_of_range_are_none() {
        let ly = parse(&json!({"synced": true, "offset": -1e300, "lines": [
            {"start": -1e300, "value": "a", "end": 1e300}, {"start": 1e300, "value": ""}, {"start": "1e300", "value": "b"}]}));
        assert_eq!((&ly["offset"], field(&ly, "start")), (&json!(0), vec![&json!(0); 3]));
    }

    /// Many parts of one long line, or by one singer with a long name, must not multiply the reply in memory.
    #[test]
    fn parts_do_not_multiply_the_text() {
        let long = "x".repeat(10_000);
        let ly = |part: Value| {
            let parts = vec![part; 1000];
            parse(&json!({"agents": [{"id": "a", "role": "main", "name": long}], "line": [{"start": 0, "value": long}], "cueLine": parts}))
        };
        assert_eq!(values(&ly(json!({"index": 0}))), [&long; MAX_COPIES], "not once per part");
        let named = ly(json!({"index": 0, "value": "a", "agentId": "a"}));
        assert_eq!(named["lines"].as_array().unwrap().len(), 1000);
        assert_eq!(named["lines"][0]["who"].as_str().unwrap().len(), MAX_TEXT);
    }

    #[test]
    fn unsynced_lines_stay_plain() {
        let ly = pick(&reply(json!([{"synced": false, "line": [{"value": "bir"}, {"value": ""}, {"value": "iki"}]}])));
        assert_eq!(ly["synced"], false);
        assert_eq!(values(&ly), ["bir", "", "iki"], "no breaks without timing");
    }

    #[test]
    fn offset_and_its_intro_break() {
        let ly = parse(&json!({"synced": true, "offset": 500, "lines": [{"start": 1000, "value": "a"}]}));
        assert_eq!((ly["offset"].clone(), values(&ly)), (json!(500), vec!["a"]));
        let ly = parse(&json!({"synced": true, "offset": 1000, "lines": [{"start": 5000, "value": "a"}]}));
        assert_eq!(values(&ly), ["a"], "shown at 4 s: no intro break");
        let ly = parse(&json!({"synced": true, "offset": -2000, "lines": [{"start": 4000, "value": "a"}]}));
        assert_eq!(ly["lines"][0], json!({"start": -2000, "value": "", "side": 0, "gap": true, "until": 4000}));
    }

    #[test]
    fn lrc_word_tags_become_words() {
        let ly = parse(&json!({"synced": true, "lines": [{"start": 1000, "value": "<00:01.00>Bir <00:01.50>iki & <00:02.25>üç"}]}));
        assert_eq!(ly["lines"][0]["value"], "Bir iki & üç");
        assert_eq!(words(&ly["lines"][0]), [(1000, "Bir "), (1500, "iki & "), (2250, "üç")], "words keep their spaces");
        let ly = parse(&json!({"synced": true, "lines": [{"start": 0, "value": "a <b> <1:x> c"}]}));
        assert!(ly["lines"][0].get("words").is_none(), "no tag, no words: {ly}");
    }

    #[test]
    fn lrc_voice_prefix() {
        let ly = parse(&json!({"synced": true, "lines": [{"start": 0, "value": "v1: <00:00.00>Ben"}, {"start": 1000, "value": "v2:Sen"},
            {"start": 2000, "value": "v1000: Biz"}, {"start": 3000, "value": "v: no"}]}));
        assert_eq!(values(&ly), ["Ben", "Sen", "Biz", "v: no"]);
        assert_eq!(field(&ly, "side"), [&json!(-1), &json!(1), &json!(0), &json!(-1)]);
    }

    #[test]
    fn cues_split_the_line() {
        let ly = pick(&reply(json!([{"synced": true, "line": [{"start": 1000, "value": "Bir iki"}, {"start": 3000, "value": "üç"}],
            "cueLine": [{"index": 0, "start": 1000, "value": "Bir iki", "cue": [{"start": 1000, "value": "Bir"}, {"start": 1400, "value": "iki"}]}]}])));
        assert_eq!(words(&ly["lines"][0]), [(1000, "Bir "), (1400, "iki")]);
        assert!(ly["lines"][1].get("words").is_none());
    }

    #[test]
    fn syllable_cues_with_spaces() {
        let ly = parse(&json!({"synced": true, "line": [{"start": 2747, "value": "눈을 뜬 순간"}],
            "cueLine": [{"index": 0, "start": 2747, "value": "눈을 뜬 순간", "cue": [{"start": 2747, "value": "눈"}, {"start": 3018, "value": "을"},
                {"start": 3179, "value": " "}, {"start": 3582, "value": "뜬"}, {"start": 4100, "value": " "}, {"start": 4500, "value": "순"},
                {"start": 5200, "value": "간"}]}]}));
        let w: Vec<&str> = words(&ly["lines"][0]).into_iter().map(|w| w.1).collect();
        assert_eq!(w.join("|"), "눈|을| |뜬| |순|간");
    }

    #[test]
    fn cues_follow_the_cue_lines_text() {
        let ly = parse(&json!({"synced": true, "line": [{"start": 0, "value": "beautiful day"}],
            "cueLine": [{"index": 0, "start": 0, "value": "beau-ti-ful day", "cue": [{"start": 0, "value": "beau-"}, {"start": 200, "value": "ti-"},
                {"start": 400, "value": "ful"}, {"start": 800, "value": "day"}]}]}));
        assert_eq!(ly["lines"][0]["value"], "beau-ti-ful day");
        let ly = parse(&json!({"synced": true, "line": [{"start": 0, "value": "Hey there"}],
            "cueLine": [{"index": 0, "cue": [{"start": 0, "value": "Hey"}, {"start": 500, "value": "there"}]}]}));
        assert_eq!(words(&ly["lines"][0]), [(0, "Hey "), (500, "there")], "a lone part without its text: the line's");
    }

    #[test]
    fn cues_that_do_not_match_keep_the_plain_line() {
        let ly = parse(&json!({"synced": true, "line": [{"start": 0, "value": "abc"}],
            "cueLine": [{"index": 0, "value": "abc", "cue": [{"start": 0, "value": "xyz"}]}]}));
        assert_eq!(ly["lines"][0], json!({"start": 0, "value": "abc", "side": -1}));
    }

    #[test]
    fn agents_place_the_voices() {
        let ly = parse(&json!({"synced": true, "agents": [{"id": "a", "role": "main"}, {"id": "b", "role": "voice"}, {"id": "c", "role": "group"}],
            "line": [{"start": 0, "value": "Ben"}, {"start": 1000, "value": "Sen"}, {"start": 2000, "value": "Biz ve onlar"}],
            "cueLine": [{"index": 0, "value": "Ben", "agentId": "a", "cue": [{"start": 0, "value": "Ben"}]},
                {"index": 1, "value": "Sen", "agentId": "b", "cue": [{"start": 1000, "value": "Sen"}]},
                {"index": 2, "start": 2000, "value": "Biz", "agentId": "a", "cue": [{"start": 2000, "value": "Biz"}]},
                {"index": 2, "start": 2500, "value": "ve onlar", "agentId": "c", "cue": [{"start": 2500, "value": "ve"}, {"start": 2700, "value": "onlar"}]}]}));
        assert_eq!(values(&ly), ["Ben", "Sen", "Biz", "ve onlar"]);
        assert_eq!(field(&ly, "side"), [&json!(-1), &json!(1), &json!(-1), &json!(0)]);
        assert_eq!(field(&ly, "start"), [&json!(0), &json!(1000), &json!(2000), &json!(2500)], "a shared line: each part has its own start");
        assert_eq!(words(&ly["lines"][3]), [(2500, "ve "), (2700, "onlar")]);
    }

    #[test]
    fn shared_lines_in_start_order() {
        let ly = parse(&json!({"synced": true, "agents": [{"id": "a", "role": "main"}, {"id": "b", "role": "voice"}],
            "line": [{"start": 0, "value": "Bir iki"}, {"start": 1000, "value": "Üç"}],
            "cueLine": [{"index": 0, "start": 0, "value": "Bir", "agentId": "a", "cue": [{"start": 0, "value": "Bir"}]},
                {"index": 0, "start": 2000, "value": "iki", "agentId": "b", "cue": [{"start": 2000, "value": "iki"}]},
                {"index": 1, "start": 1000, "value": "Üç", "agentId": "a", "cue": [{"start": 1000, "value": "Üç"}]}]}));
        assert_eq!(values(&ly), ["Bir", "Üç", "iki"], "the line at 1000 ms is not held back by the part at 2000 ms");
    }

    #[test]
    fn singer_names_and_backing_vocals() {
        let ly = parse(&json!({"synced": true, "agents": [{"id": "a", "role": "main", "name": "Chester"}, {"id": "b", "role": "voice", "name": "Mike"},
            {"id": "c", "role": "bg"}, {"id": "constructor", "role": "bg"}],
            "line": [{"start": 0, "value": "Bir"}, {"start": 1000, "value": "İki"}, {"start": 2000, "value": "Üç"}],
            "cueLine": [{"index": 0, "value": "Bir", "agentId": "a", "cue": [{"start": 0, "value": "Bir"}]},
                {"index": 1, "value": "İki", "agentId": "a", "cue": [{"start": 1000, "value": "İki"}]},
                {"index": 2, "start": 2000, "value": "Üç", "agentId": "b", "cue": [{"start": 2000, "value": "Üç"}]},
                {"index": 2, "start": 2200, "value": "(üç)", "agentId": "c", "cue": [{"start": 2200, "value": "(üç)"}]},
                {"index": 2, "start": 2300, "value": "(dört)", "agentId": "constructor"}]}));
        assert_eq!(values(&ly), ["Bir", "İki", "Üç"], "backing vocals are no line of their own");
        assert_eq!(field(&ly, "who"), [&json!("Chester"), &json!("Chester"), &json!("Mike")]);
        assert_eq!(ly["lines"][2]["bg"], "(üç) (dört)");
        let long = "a".repeat(250);
        let ly = parse(&json!({"synced": true, "agents": [{"id": "a", "role": "main"}, {"id": "b", "role": "bg"}],
            "line": [{"start": 0, "value": "x"}],
            "cueLine": [{"index": 0, "value": "x", "agentId": "a"}, {"index": 0, "value": long, "agentId": "b"},
                {"index": 0, "value": long, "agentId": "b"}, {"index": 0, "value": long, "agentId": "b"}]}));
        assert_eq!(ly["lines"][0]["bg"].as_str().unwrap().chars().count(), MAX_TEXT);
    }

    #[test]
    fn instrumental_breaks() {
        let ly = parse(&json!({"synced": true, "lines": [{"start": 6000, "value": "a", "end": 7000}, {"start": 20000, "value": ""},
            {"start": 30000, "value": "b"}, {"start": 31000, "value": ""}, {"start": 32000, "value": "c"}]}));
        let gaps: Vec<bool> = field(&ly, "gap").iter().map(|g| **g == true).collect();
        assert_eq!(gaps, [true, false, true, true, false, false, false], "a 1 s empty line is no break");
        assert_eq!((ly["lines"][0]["start"].clone(), ly["lines"][0]["until"].clone()), (json!(0), json!(6000)));
        assert_eq!((ly["lines"][2]["start"].clone(), ly["lines"][2]["until"].clone()), (json!(7000), json!(20000)));
        assert_eq!(ly["lines"][2]["side"], 0);
    }

    #[test]
    fn break_edges() {
        let run = parse(&json!({"synced": true, "lines": [{"start": 0, "value": "a"}, {"start": 1000, "value": ""},
            {"start": 3000, "value": ""}, {"start": 7000, "value": "b"}]}));
        assert_eq!(field(&run, "until"), [&Value::Null, &json!(7000), &Value::Null], "empty lines in a row are one break");
        let overlap = parse(&json!({"synced": true, "lines": [{"start": 0, "value": "A", "end": 20000}, {"start": 1000, "value": "B", "end": 2000},
            {"start": 10000, "value": "C", "end": 11000}, {"start": 30000, "value": "D"}]}));
        assert_eq!(values(&overlap), ["A", "B", "C", "", "D"], "no break while A still sings");
        assert_eq!(overlap["lines"][3]["start"], 20000);
        let under = parse(&json!({"synced": true, "lines": [{"start": 0, "value": "A", "end": 20000}, {"start": 1000, "value": ""},
            {"start": 10000, "value": "C"}, {"start": 12000, "value": ""}, {"start": 30000, "value": "D"}]}));
        assert_eq!(field(&under, "until"), [&Value::Null, &Value::Null, &Value::Null, &json!(30000), &Value::Null], "the empty line under A is no break");
        assert_eq!(under["lines"][3]["start"], 20000);
        let end = |e: Value| parse(&json!({"synced": true, "lines": [{"start": 5000, "value": "a", "end": e}]}))["lines"][1]["end"].clone();
        assert_eq!((end(json!(4000)), end(json!("x")), end(json!(9000)), end(json!("9000"))), (Value::Null, Value::Null, json!(9000), json!(9000)));
        let bg_only = parse(&json!({"synced": true, "agents": [{"id": "a", "role": "main"}, {"id": "b", "role": "bg"}],
            "line": [{"start": 0, "value": ""}, {"start": 9000, "value": "b"}],
            "cueLine": [{"index": 0, "value": "", "agentId": "a", "cue": []}, {"index": 0, "value": "ooh", "agentId": "b", "cue": []}]}));
        assert_eq!(field(&bg_only, "bg"), [&json!("ooh"), &Value::Null], "backing vocals alone are no break");
    }

    #[test]
    fn navidrome_timing() {
        let ly = parse(&json!({"synced": true, "agents": [{"id": "v1", "role": "main", "name": "Limp Bizkit"}],
            "line": [{"start": 1000, "value": "Abcd efgh"}, {"start": 20000, "value": "Son"}],
            "cueLine": [{"index": 0, "start": 1000, "end": 3000, "value": "Abcd efgh", "agentId": "v1",
                    "cue": [{"start": 1000, "end": 2000, "value": "Abcd "}, {"start": 2000, "end": 3000, "value": "efgh"}]},
                {"index": 1, "start": 20000, "end": 21000, "value": "Son", "agentId": "v1", "cue": [{"start": 20000, "end": 21000, "value": "Son"}]}]}));
        assert_eq!(ly["lines"][0]["end"], 3000, "cueLine.end ends the line");
        assert_eq!((ly["lines"][1]["start"].clone(), ly["lines"][1]["until"].clone()), (json!(3000), json!(20000)), "so a break follows it");
        assert_eq!(words(&ly["lines"][0]), [(1000, "Abcd "), (2000, "efgh")]);
    }

    #[test]
    fn backing_vocals_hold_the_break() {
        let ly = parse(&json!({"synced": true, "agents": [{"id": "a", "role": "main"}, {"id": "b", "role": "bg"}],
            "line": [{"start": 0, "value": "Bir (iki)", "end": 12000}, {"start": 20000, "value": "Üç"}],
            "cueLine": [{"index": 0, "start": 0, "end": 1000, "value": "Bir", "agentId": "a", "cue": [{"start": 0, "end": 1000, "value": "Bir"}]},
                {"index": 0, "start": 0, "end": 10000, "value": "(iki)", "agentId": "b", "cue": [{"start": 0, "end": 10000, "value": "(iki)"}]},
                {"index": 1, "start": 20000, "end": 21000, "value": "Üç", "agentId": "a", "cue": [{"start": 20000, "end": 21000, "value": "Üç"}]}]}));
        assert_eq!((ly["lines"][0]["end"].clone(), ly["lines"][0]["bgEnd"].clone()), (json!(12000), json!(10000)), "line.end outlasts its cue");
        assert_eq!(ly["lines"][1]["start"], 12000, "the break waits for both");
    }

    #[test]
    fn malformed_fields_lose_nothing_else() {
        let ly = parse(&json!({"synced": true, "agents": [1, null, {"id": 7, "role": "voice"}], "cueLine": [null, {"index": "x"}],
            "line": [null, {"start": "1000", "value": 5}, {"start": 2000, "value": "b"}]}));
        assert_eq!(values(&ly), ["5", "b"]);
        assert_eq!(ly["lines"][0]["start"], 1000);
    }
}
