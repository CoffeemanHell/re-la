//! What the apps' pages show and do, asked for by name: `ask(id, "album", {"id": …})`. The Subsonic calls behind a name,
//! what is taken from their answers and in which order live here, once for every front end; it gets data ready to draw.
//! Songs, albums, artists and playlists keep the server's own keys. The names, their arguments and answers are listed in
//! docs/themes.md: keep the two in step.
use super::state::PlayerCore;
use crate::queue::{apply_rating, apply_star, id_of, public_url, shown_stations, shuffled, text};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

type Query = Vec<(String, String)>;

const TRACKS: usize = 100; // songs per page
const MIX: i64 = 50; // songs in a radio, a genre's mix and an artist's popular songs

/// Whether a front end may ask for it. Themes are user-supplied code: nothing but these names reaches the server for them.
pub fn askable(what: &str) -> bool {
    NAMES.contains(&what)
}

const NAMES: [&str; 25] = [
    "albums", "tracks", "album", "artist", "topSongs", "artistInfo", "artists", "genres", "favorites", "playlists", "playlist", "stations",
    "search", "lyrics", "songInfo", "star", "rate", "share", "playlistNew", "playlistAdd", "playlistRemove", "playlistRename",
    "playlistDelete", "play", "clearUpcoming",
];

fn query(pairs: &[(&str, &str)]) -> Query {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// A list in a Subsonic answer: some servers give one object in place of a one-item array.
fn list(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.iter().filter(|x| x.is_object()).cloned().collect(),
        Value::Object(_) => vec![v.clone()],
        _ => vec![],
    }
}

/// Part of a long list; `more`: a full page, so another may follow.
fn page(items: Vec<Value>, size: usize) -> Value {
    json!({"more": items.len() == size, "items": items})
}

/// Sorting names: the Turkish letters after their plain ones, i and ı as one (as the genres are compared), other accents
/// as their letter.
fn sort_key(name: &str) -> Vec<(char, bool)> {
    let folded = name.trim().chars().filter(|c| *c != '\u{307}').flat_map(|c| if c == 'İ' { 'i' } else { c }.to_lowercase());
    folded
        .map(|c| match c {
            'ç' => ('c', true),
            'ğ' => ('g', true),
            'ö' => ('o', true),
            'ş' => ('s', true),
            'ü' => ('u', true),
            'ı' | 'ì'..='ï' => ('i', false),
            'à'..='å' => ('a', false),
            'è'..='ë' => ('e', false),
            'ò'..='õ' => ('o', false),
            'ù'..='û' => ('u', false),
            'ñ' => ('n', false),
            c => (c, false),
        })
        .collect()
}

/// An artist's biography without its links (with their text) and other tags.
fn plain_bio(html: &str) -> String {
    let (mut out, mut rest) = (String::new(), html);
    while let Some(at) = rest.find('<') {
        let Some(end) = rest[at..].find('>') else { break };
        out.push_str(&rest[..at]);
        let link = ["<a ", "<a>"].iter().any(|t| rest[at..].starts_with(t));
        rest = &rest[at + end + 1..];
        if let Some(close) = rest.find("</a>").filter(|_| link) {
            rest = &rest[close + 4..];
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

fn album(mut a: Value) -> Value {
    let songs = list(&a["song"]);
    let disc = |s: &Value| s["discNumber"].as_i64().unwrap_or(1);
    // OpenSubsonic's list, else the one genre tag
    let mut genres: Vec<String> = list(&a["genres"]).iter().map(|g| text(&g["name"])).collect();
    if genres.is_empty() {
        genres.push(text(&a["genre"]));
    }
    genres.retain(|g| !g.is_empty());
    if let Some(o) = a.as_object_mut() {
        o.remove("song");
    }
    let multi = songs.first().is_some_and(|f| songs.iter().any(|s| disc(s) != disc(f)));
    json!({"songs": songs, "genres": genres, "multiDisc": multi, "album": a})
}

/// A song's tags and file details as {key, value} rows, those it has. The words, units and dates are the front end's.
fn song_info(s: &Value) -> Value {
    let names = |v: &Value| list(v).iter().map(|a| text(&a["name"])).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", ");
    let composers = list(&s["contributors"]).iter().filter(|c| c["role"] == "composer").map(|c| text(&c["artist"]["name"])).collect::<Vec<_>>();
    let composers = composers.join(", ");
    let first = |all: [Value; 3]| all.into_iter().find(|v| !text(v).is_empty()).unwrap_or_default();
    let gain = &s["replayGain"];
    let rows = [
        ("title", s["title"].clone()),
        ("album", s["album"].clone()),
        ("artists", first([names(&s["artists"]).into(), s["artist"].clone(), Value::Null])),
        ("albumArtists", first([names(&s["albumArtists"]).into(), s["displayAlbumArtist"].clone(), Value::Null])),
        ("composers", first([s["displayComposer"].clone(), composers.into(), s["composer"].clone()])),
        ("genres", first([names(&s["genres"]).into(), s["genre"].clone(), Value::Null])),
        ("duration", s["duration"].clone()),
        ("comment", s["comment"].clone()),
        ("year", s["year"].clone()),
        ("track", s["track"].clone()),
        ("disc", s["discNumber"].clone()),
        ("path", s["path"].clone()),
        ("contentType", s["contentType"].clone()),
        ("suffix", s["suffix"].clone()),
        ("bitRate", s["bitRate"].clone()),
        ("samplingRate", s["samplingRate"].clone()),
        ("bitDepth", s["bitDepth"].clone()),
        ("channels", s["channelCount"].clone()),
        ("size", s["size"].clone()),
        ("playCount", s["playCount"].clone()),
        ("created", s["created"].clone()),
        ("replayGain", if gain["trackGain"].is_null() { Value::Null } else { json!({"track": gain["trackGain"], "album": gain["albumGain"]}) }),
    ];
    let has = |v: &Value| v.is_object() || !matches!(text(v).as_str(), "" | "0");
    rows.into_iter().filter(|(_, v)| has(v)).map(|(k, v)| json!({"key": k, "value": v})).collect()
}

/// getAlbumList2's parameters. A genre and the favorites win over the order; only byYear has a direction in Subsonic.
fn albums_query(a: &Value) -> Query {
    let genre = text(&a["genre"]);
    let order = text(&a["order"]);
    if !genre.is_empty() {
        return query(&[("type", "byGenre"), ("genre", &genre)]);
    }
    if a["starred"] == true {
        return query(&[("type", "starred")]);
    }
    match order.as_str() {
        "byYear" if a["descending"] == false => query(&[("type", "byYear"), ("fromYear", "0"), ("toYear", "9999")]),
        "byYear" => query(&[("type", "byYear"), ("fromYear", "9999"), ("toYear", "0")]),
        "" => query(&[("type", "newest")]),
        o => query(&[("type", o)]),
    }
}

/// The call that gives the songs behind an item, and where they are in its answer. Neither an artist (all its albums) nor
/// what needs no call.
fn songs_call(kind: &str, item: &Value) -> Option<(&'static str, Query, [&'static str; 2])> {
    let (id, name, count) = (text(&item["id"]), text(&item["name"]), MIX.to_string());
    Some(match kind {
        "album" => ("getAlbum", query(&[("id", &id)]), ["album", "song"]),
        "playlist" => ("getPlaylist", query(&[("id", &id)]), ["playlist", "entry"]),
        "genre" => ("getRandomSongs", query(&[("genre", &name), ("size", &count)]), ["randomSongs", "song"]),
        "artistTop" => ("getTopSongs", query(&[("artist", &name), ("count", &count)]), ["topSongs", "song"]),
        "songRadio" => ("getSimilarSongs", query(&[("id", &id), ("count", &count)]), ["similarSongs", "song"]),
        "artistRadio" => ("getSimilarSongs2", query(&[("id", &id), ("count", &count)]), ["similarSongs2", "song"]),
        _ => return None,
    })
}

impl PlayerCore {
    /// What a page asks for. The answer comes through take_replies: (id, answer or None when it failed, false when the
    /// login changed meanwhile). False: no such question, no answer comes.
    pub fn ask(&mut self, id: u64, what: &str, a: Value) -> bool {
        if !askable(what) {
            return false;
        }
        let s = |k: &str| text(&a[k]);
        let by_id = query(&[("id", &s("id"))]);
        match what {
            "albums" => {
                let size = a["size"].as_u64().unwrap_or(60).clamp(1, 500) as usize;
                let mut q = albums_query(&a);
                q.extend(query(&[("size", &size.to_string()), ("offset", &a["offset"].as_u64().unwrap_or(0).to_string())]));
                self.read(id, "getAlbumList2", q, move |r| page(list(&r["albumList2"]["album"]), size));
            }
            // every song: search3 with an empty query
            "tracks" => {
                let (size, offset) = (TRACKS.to_string(), a["offset"].as_u64().unwrap_or(0).to_string());
                let q = query(&[("query", ""), ("songCount", &size), ("songOffset", &offset), ("artistCount", "0"), ("albumCount", "0")]);
                self.read(id, "search3", q, |r| page(list(&r["searchResult3"]["song"]), TRACKS));
            }
            "album" => self.read(id, "getAlbum", by_id, |mut r| album(r["album"].take())),
            "artist" => self.read(id, "getArtist", by_id, |mut r| {
                let mut artist = r["artist"].take();
                let albums = list(&artist["album"]);
                if let Some(o) = artist.as_object_mut() {
                    o.remove("album");
                }
                json!({"artist": artist, "albums": albums})
            }),
            "topSongs" => {
                let q = query(&[("artist", &s("artist")), ("count", &MIX.to_string())]);
                self.read(id, "getTopSongs", q, |r| list(&r["topSongs"]["song"]).into());
            }
            "artistInfo" => self.read(id, "getArtistInfo2", by_id, |r| {
                let info = &r["artistInfo2"];
                // only artists in this library: the others have no id
                let similar: Vec<Value> = list(&info["similarArtist"]).into_iter().filter(|a| !id_of(a).is_empty()).collect();
                json!({"bio": plain_bio(&text(&info["biography"])), "similar": similar})
            }),
            "artists" => self.read(id, "getArtists", vec![], |r| {
                let mut all = vec![];
                for ix in list(&r["artists"]["index"]) {
                    for mut a in list(&ix["artist"]) {
                        a["letter"] = ix["name"].clone();
                        all.push(a);
                    }
                }
                all.into()
            }),
            "genres" => self.read(id, "getGenres", vec![], |r| {
                let mut all = list(&r["genres"]["genre"]);
                all.sort_by_cached_key(|g| sort_key(&text(&g["value"])));
                all.into()
            }),
            "favorites" => self.read(id, "getStarred2", vec![], |r| found(&r["starred2"])),
            "search" => {
                let q = query(&[("query", &s("text")), ("artistCount", "6"), ("albumCount", "12"), ("songCount", "30")]);
                self.read(id, "search3", q, |r| found(&r["searchResult3"]));
            }
            "playlists" => {
                let user = self.login.user.clone();
                self.read(id, "getPlaylists", vec![], move |r| {
                    let mut all = list(&r["playlists"]["playlist"]);
                    all.iter_mut().for_each(|p| p["mine"] = (text(&p["owner"]) == user).into());
                    all.into()
                });
            }
            "playlist" => {
                let user = self.login.user.clone();
                self.read(id, "getPlaylist", by_id, move |mut r| {
                    let mut p = r["playlist"].take();
                    let (songs, mine) = (list(&p["entry"]), text(&p["owner"]) == user);
                    if let Some(o) = p.as_object_mut() {
                        o.remove("entry");
                    }
                    json!({"playlist": p, "songs": songs, "mine": mine})
                });
            }
            "stations" => self.read(id, "getInternetRadioStations", vec![], |r| {
                shown_stations(list(&r["internetRadioStations"]["internetRadioStation"])).into()
            }),
            // enhanced: word timing (OpenSubsonic songLyrics v2); older servers ignore it
            "lyrics" => self.read(id, "getLyricsBySongId", query(&[("id", &s("id")), ("enhanced", "true")]), |r| crate::lyrics::pick(&r)),
            "songInfo" => self.read(id, "getSong", by_id, |r| song_info(&r["song"])),
            "star" => {
                let (kind, item, on) = (s("kind"), s("id"), a["on"] == true);
                let key = match kind.as_str() {
                    "album" => "albumId",
                    "artist" => "artistId",
                    _ => "id",
                };
                self.fetch(id, if on { "star" } else { "unstar" }, query(&[(key, &item)]), move |c, _| {
                    let n = if key == "id" { apply_star(Arc::make_mut(&mut c.queue).as_mut_slice(), &item, on) } else { 0 };
                    c.marked(n);
                    c.answer(id, true.into());
                });
            }
            "rate" => {
                let (item, rating) = (s("id"), a["rating"].as_i64().unwrap_or(0).clamp(0, 5));
                self.fetch(id, "setRating", query(&[("id", &item), ("rating", &rating.to_string())]), move |c, _| {
                    let n = apply_rating(Arc::make_mut(&mut c.queue).as_mut_slice(), &item, rating);
                    c.marked(n);
                    c.answer(id, true.into());
                });
            }
            "share" => self.fetch(id, "createShare", by_id, move |c, r| {
                let url = list(&r["shares"]["share"]).first().map(|s| text(&s["url"])).filter(|u| !u.is_empty());
                c.replies.push((id, url.map(|u| json!({"url": u})), true));
            }),
            "playlistNew" => {
                let named = query(&[("name", &s("name"))]);
                self.songs_of(id, &a, move |c, songs| c.write(id, "createPlaylist", with_songs(named, "songId", &songs)));
            }
            "playlistAdd" => {
                let to = query(&[("playlistId", &s("id"))]);
                self.songs_of(id, &a, move |c, songs| {
                    if songs.is_empty() {
                        return c.replies.push((id, None, true)); // nothing was added: not a success
                    }
                    c.write(id, "updatePlaylist", with_songs(to, "songIdToAdd", &songs));
                });
            }
            "playlistRemove" => self.write(id, "updatePlaylist", query(&[("playlistId", &s("id")), ("songIndexToRemove", &s("index"))])),
            "playlistRename" => self.write(id, "updatePlaylist", query(&[("playlistId", &s("id")), ("name", &s("name"))])),
            "playlistDelete" => self.write(id, "deletePlaylist", by_id),
            "play" => {
                let how = s("how");
                self.songs_of(id, &a, move |c, songs| {
                    match how.as_str() {
                        "now" => c.add(songs, 0),
                        "next" => c.add(songs, 1),
                        "end" => c.add(songs, 2),
                        "shuffle" => c.play(shuffled(songs), 0),
                        _ => c.play(songs, 0),
                    }
                    c.answer(id, true.into());
                });
            }
            "clearUpcoming" => self.ask_clear(id),
            _ => unreachable!("askable: {what}"),
        }
        true
    }

    /// Clears what comes after the playing song and answers with the songs that went, so they can be put back.
    fn ask_clear(&mut self, id: u64) {
        let gone = self.queue.get((self.idx + 1).max(0) as usize..).unwrap_or_default().to_vec();
        self.clear_upcoming();
        if !self.following() || gone.is_empty() {
            return self.answer(id, gone.into());
        }
        // the root may be at another song by now: its queue tells
        self.cleared(None); // an earlier one still waiting
        self.clearing = Some(id);
        self.timer(10_000, move |c| {
            if c.clearing == Some(id) {
                c.cleared(None);
            }
        });
    }

    /// While following, before the root's new queue is taken: our clear was carried out when it is the start of the one
    /// before it and ends with the playing song.
    pub(super) fn root_queue(&mut self, q: &[Value], index: i64) {
        let ends = q.len() < self.queue.len() && q.len() as i64 == index + 1;
        if ends && q.iter().zip(self.queue.iter()).all(|(a, b)| id_of(a) == id_of(b)) {
            self.cleared(Some(self.queue[q.len()..].to_vec()));
        }
    }

    /// Answers the clear that waits for the root, if one does; None: it was not carried out.
    pub(super) fn cleared(&mut self, gone: Option<Vec<Value>>) {
        if let Some(id) = self.clearing.take() {
            self.replies.push((id, gone.map(Value::from), true));
        }
    }

    fn answer(&mut self, id: u64, v: Value) {
        self.replies.push((id, Some(v), true));
    }

    /// One call for question id. A failure and a login that changed meanwhile are answered here; else `then` answers.
    fn fetch(&mut self, id: u64, method: &str, q: Query, then: impl FnOnce(&mut PlayerCore, Value) + Send + 'static) {
        if !self.online {
            return self.replies.push((id, None, true));
        }
        let g = self.generation;
        self.api(method, q, false, move |c, r| match r {
            _ if g != c.generation => c.replies.push((id, None, false)),
            Some(r) => then(c, r),
            None => c.replies.push((id, None, true)),
        });
    }

    fn read(&mut self, id: u64, method: &str, q: Query, shape: impl FnOnce(Value) -> Value + Send + 'static) {
        self.fetch(id, method, q, move |c, r| c.answer(id, shape(r)));
    }

    fn write(&mut self, id: u64, method: &str, q: Query) {
        self.fetch(id, method, q, move |c, _| c.answer(id, true.into()));
    }

    /// The queue keeps song copies: n of them have a new rating or favorite, let the front end and followers know.
    fn marked(&mut self, n: usize) {
        if n > 0 {
            self.publish();
            self.state_changed();
        }
    }

    /// The songs behind `kind` and `item`: the song itself, an album, a playlist, all of an artist, a radio, … "queue": what
    /// is queued now; no kind: none.
    fn songs_of(&mut self, id: u64, a: &Value, then: impl FnOnce(&mut PlayerCore, Vec<Value>) + Send + 'static) {
        let (kind, item) = (text(&a["kind"]), a["item"].clone());
        if kind == "artist" {
            return self.discography(id, &item, then);
        }
        // the DJ goes on from a radio's first song; Navidrome's list as it comes jumps in energy and repeats artists
        let dj = self.dj && self.keeps_going();
        if kind == "songRadio" && dj {
            return then(self, vec![item]);
        }
        if let Some((method, q, [outer, inner])) = songs_call(&kind, &item) {
            return self.fetch(id, method, q, move |c, r| {
                let mut songs = list(&r[outer][inner]);
                if kind == "artistRadio" && dj && !songs.is_empty() {
                    let own = songs.iter().position(|s| text(&s["artistId"]) == text(&item["id"]));
                    songs = vec![songs.swap_remove(own.unwrap_or(0))];
                }
                if kind == "songRadio" {
                    songs.insert(0, item); // the song it starts from
                }
                then(c, songs)
            });
        }
        let songs = match kind.as_str() {
            "song" => vec![item],
            "queue" => self.queue.to_vec(),
            _ => vec![],
        };
        then(self, songs)
    }

    /// The cover of an album (or of a song's album) as a link others may open, as large as the server gives it
    /// (Navidrome: 1200 px, signed for that picture alone): cover_url's carries the login. done(None) without one.
    pub fn public_cover(&mut self, id: String, done: impl FnOnce(Option<String>) + Send + 'static) {
        if !self.is_online() {
            return done(None);
        }
        let token = self.login.token.clone();
        self.api("getAlbumInfo2", query(&[("id", &id)]), true, move |_, r| {
            let link = r.map(|r| text(&r["albumInfo"]["largeImageUrl"]));
            let holds = |l: &str| !token.is_empty() && percent_encoding::percent_decode_str(l).decode_utf8_lossy().contains(&token);
            done(link.filter(|l| public_url(l) && !holds(l)));
        });
    }

    /// All of an artist: albums by year, then name; songs by disc and track. An album that fails is left out.
    fn discography(&mut self, id: u64, artist: &Value, then: impl FnOnce(&mut PlayerCore, Vec<Value>) + Send + 'static) {
        self.fetch(id, "getArtist", query(&[("id", id_of(artist))]), move |c, r| {
            let num = |v: &Value, or: i64| v.as_i64().unwrap_or(or);
            let mut albums = list(&r["artist"]["album"]);
            albums.sort_by_cached_key(|a| (num(&a["year"], 0), sort_key(&text(&a["name"]))));
            if albums.is_empty() {
                return then(c, vec![]);
            }
            let g = c.generation;
            // each call holds the list; the last to answer goes on with it
            let all = Arc::new(Mutex::new((vec![vec![]; albums.len()], then)));
            for (i, a) in albums.iter().enumerate() {
                let all = all.clone();
                c.api("getAlbum", query(&[("id", id_of(a))]), false, move |c, r| {
                    let mut songs = r.map(|r| list(&r["album"]["song"])).unwrap_or_default();
                    songs.sort_by_key(|s| (num(&s["discNumber"], 1), num(&s["track"], 0)));
                    all.lock().unwrap().0[i] = songs;
                    let Some(all) = Arc::into_inner(all) else { return };
                    let (parts, then) = all.into_inner().unwrap();
                    if g != c.generation {
                        return c.replies.push((id, None, false));
                    }
                    then(c, parts.concat())
                });
            }
        });
    }
}

/// Search results and favorites: songs, albums and artists.
fn found(r: &Value) -> Value {
    json!({"songs": list(&r["song"]), "albums": list(&r["album"]), "artists": list(&r["artist"])})
}

fn with_songs(mut q: Query, key: &str, songs: &[Value]) -> Query {
    q.extend(songs.iter().map(id_of).filter(|i| !i.is_empty()).map(|i| (key.to_string(), i.to_string())));
    q
}
