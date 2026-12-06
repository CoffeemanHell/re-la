// Lyrics of a song (getLyricsBySongId). Synced lyrics follow the playback: the current line, and with
// word timing the current word. The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: ly
    property var song
    property bool active: true
    property bool live: false
    readonly property string songId: live ? Subwave.now.id || "" : song && song.id ? song.id : ""
    property var raw: []        // lines as they come; `lines` is them with word timing split out
    readonly property var lines: withGaps(split(raw), synced, offset)
    property bool synced: false
    property int offset: 0      // ms; positive shows lines sooner (OpenSubsonic)
    property bool loading: false
    property bool failed: false
    property string forId: ""
    readonly property real ms: live ? Subwave.elapsedMs : Player.position * 1000
    readonly property int line: synced ? lineAt(ms) : -1
    // index of the sung word in the current line (enhanced LRC); -1 when the line has no word timing
    readonly property int word: {
        const w = line >= 0 && lines[line].words
        if (!w) return -1
        let k = -1
        for (let i = 0; i < w.length && w[i].start - offset <= ms; i++) k = i
        return k
    }
    // how far the sung word has run, 0..1: it ends at its cue's end, else where the next word starts, else at the
    // line's end; without any of those it is sung whole (1)
    readonly property real wordDone: {
        const w = word >= 0 && lines[line] && lines[line].words, cur = w && w[word] // `word` may lag a line change
        if (!cur) return 0
        const end = cur.end !== undefined ? cur.end : word + 1 < w.length ? w[word + 1].start : lines[line].end
        return end === undefined ? 1 : Math.max(0, Math.min(1, (ms - (cur.start - offset)) / Math.max(1, end - cur.start)))
    }
    // how far the current instrumental break has run, 0..1 (0 when the current line is not a break)
    readonly property real gapDone: {
        const l = line >= 0 && lines[line]
        return l && l.gap ? Math.max(0, Math.min(1, (ms - (l.start - offset)) / Math.max(1, l.until - l.start))) : 0
    }
    readonly property string lyState: live ? Subwave.lyricsState : ""
    function lineAt(ms) {
        let k = -1
        for (let i = 0; i < lines.length && lines[i].start - offset <= ms; i++) k = i
        return k
    }
    // Enhanced LRC: "<mm:ss.xx>" before each word. value loses the tags; words = [{start, value}].
    function split(list) {
        const tag = /<(\d+):(\d+(?:\.\d+)?)>/g
        return list.map(l => {
            let v = l.value || ""
            // "v1:" / "v2:" / "v1000:" before a line (enhanced LRC duets): who sings it, v1000 being everyone
            const who = v.match(/^\s*v(\d+):\s*/)
            if (who) {
                v = v.slice(who[0].length)
                l = Object.assign({}, l, { value: v, side: who[1] === "1" ? -1 : who[1] === "1000" ? 0 : 1 })
            }
            if (!v.match(tag)) return l
            const words = []
            let start = l.start, at = 0, m
            tag.lastIndex = 0
            while ((m = tag.exec(v)) !== null) {
                const t = v.slice(at, m.index)
                if (t.trim() !== "") words.push({ start: start, value: t })
                else if (words.length) words[words.length - 1].value += t
                start = Math.round((Number(m[1]) * 60 + Number(m[2])) * 1000)
                at = tag.lastIndex
            }
            const t = v.slice(at)
            if (t.trim() !== "") words.push({ start: start, value: t })
            else if (words.length) words[words.length - 1].value += t
            const out = Object.assign({}, l, { value: words.map(w => w.value).join("").trim() })
            if (words.length) out.words = words
            return out
        })
    }
    // cueLine[i].cue = timed words or syllables of line[index]; each keeps the text up to the next one (its spaces).
    // Cues belong to cueLine.value (it may differ from the line's), so that becomes the line's text.
    // With agents (songLyrics v2) each cueLine is one singer's part: a line sung by several becomes one line per part,
    // and `side` places it: -1 the main voice (left), 1 another voice (right), 0 a group (middle); `who` is the singer's name.
    // Backing vocals (role bg) go under the part before them as `bg`, unless the line has no other part.
    function withCues(list, cueLines, agents) {
        const role = Object.create(null), name = Object.create(null) // no inherited keys: an agent may be called "constructor"
        for (const a of arr(agents)) if (a && typeof a === "object") { role[a.id] = a.role; if (a.name) name[a.id] = String(a.name) } // a malformed field must not lose the lyrics
        const parts = {}
        for (const c of arr(cueLines)) if (c) (parts[c.index] = parts[c.index] || []).push(c)
        // backing vocals by the index in `out` of the part they go under, joined once at the end
        // shortcut: 300 characters of them per line keep one row's layout small; a real song has far fewer
        const out = [], bgs = {}, bgMax = 300
        let split = false
        list.forEach((l, i) => {
            const cs = parts[i] || []
            if (!cs.length) return out.push(l)
            split = split || cs.length > 1
            const first = out.length
            for (const c of cs) {
                const r = role[c.agentId]
                if (r === "bg" && out.length > first) { // shortcut: backing vocals are shown plain, without word timing
                    const b = bgs[out.length - 1] = bgs[out.length - 1] || { parts: [], size: 0, end: -Infinity }
                    if (typeof c.value === "string" && b.size < bgMax) { b.parts.push(c.value); b.size += c.value.length + 1 }
                    if (Number.isFinite(c.end)) b.end = Math.max(b.end, c.end) // no break while they still sing
                    continue
                }
                const own = cs.length > 1 // one of several parts: its own text and start, even without word timing
                const base = Object.assign({}, l, own ? { value: c.value || "", start: c.start !== undefined ? c.start : l.start } : {},
                                           r ? { side: r === "main" ? -1 : r === "voice" ? 1 : 0 } : {}, name[c.agentId] ? { who: name[c.agentId] } : {})
                // the part's end (Navidrome sends it on cueLine only): breaks after the line are found from it
                // (the later of it and line.end: the line may run on past this part)
                if (Number.isFinite(c.end) && c.end > base.start) base.end = Math.max(c.end, base.end !== undefined ? base.end : -Infinity)
                const cues = c.cue || []
                const v = c.value || l.value || ""
                let at = 0
                const pos = cues.map(q => { const i = v.indexOf(q.value, at); if (i >= 0) at = i + q.value.length; return i })
                if (!cues.length || pos.some(i => i < 0)) { out.push(base); continue } // cues do not match the line text: keep it a plain line
                const words = cues.map((q, k) => Object.assign({ start: q.start, value: v.slice(k ? pos[k] : 0, k + 1 < cues.length ? pos[k + 1] : v.length) },
                                                               Number.isFinite(q.end) && q.end > q.start ? { end: q.end } : {}))
                out.push(Object.assign(base, { value: v, words: words }))
            }
        })
        // bgEnd: when the backing vocals end, apart from `end`, which the words' progress reads
        for (const k in bgs) if (bgs[k].parts.length) out[k] = Object.assign({}, out[k], { bg: bgs[k].parts.join(" ").slice(0, bgMax) },
                                                                            bgs[k].end > out[k].start ? { bgEnd: bgs[k].end } : {})
        // a later part must not come before the next line: lineAt reads the lines in start order (ties keep their order)
        return split ? out.map((l, k) => [l, k]).sort((a, b) => (a[0].start - b[0].start) || (a[1] - b[1])).map(p => p[0]) : out
    }
    // the lines as the server sent them, with only the fields read from them: gap, side, who and bg are the client's own
    // (an end before the start is none: a break must not come before its line)
    function own(list) {
        return arr(list).map(l => Object.assign({ start: l && l.start, value: l && l.value },
                                                l && Number.isFinite(l.end) && l.end > l.start ? { end: l.end } : {}))
    }
    // a list from the server as a JS array: a JS array, or a Qt sequence (a QVariantList from Rust: instanceof Array,
    // not Array.isArray); anything else is empty, an object with a `length` of its own included
    function arr(x) { return Array.isArray(x) || x instanceof Array ? Array.from(x) : [] }
    // Instrumental breaks of 5 s or more become lines of their own ({gap, until}): before the first line (on the
    // playback clock, so after `off`), a run of empty LRC lines, and the time after the latest end so far
    // (songLyrics v2 line.end; lines may overlap) up to the next line.
    function withGaps(list, timed, off) {
        const min = 5000
        if (!timed || !list.length) return list
        const out = list[0].start - off >= min ? [{ start: off, value: "", gap: true, side: 0, until: list[0].start }] : []
        const blank = l => !l.words && !l.bg && !(l.value || "").trim() // backing vocals alone are still singing
        let latest = -Infinity
        for (let i = 0; i < list.length;) {
            const l = list[i]
            if (blank(l)) {
                let j = i + 1
                while (j < list.length && blank(list[j])) j++
                const start = Math.max(l.start, latest) // no break while an earlier line still sings
                if (j < list.length && list[j].start - start >= min)
                    out.push(Object.assign({}, l, { start: start, gap: true, side: 0, until: list[j].start })) // the empty lines after it are part of it
                else
                    for (let k = i; k < j; k++) out.push(list[k]) // too short: the run stays as it is, walked once
                i = j
                continue
            }
            out.push(l)
            i++
            if (l.end === undefined && l.bgEnd === undefined) continue
            latest = Math.max(latest, l.end !== undefined ? l.end : -Infinity, l.bgEnd !== undefined ? l.bgEnd : -Infinity)
            const next = list[i]
            if (next && next.start - latest >= min) out.push({ start: latest, value: "", gap: true, side: 0, until: next.start })
        }
        return out
    }
    // the main voice and another one both sing: themes put the main voice on the left, the other on the right
    readonly property bool duet: lines.some(l => l.side === 1) && lines.some(l => l.side === undefined || l.side === -1)
    // the alignment of line i: the middle unless a duet (Text.AlignLeft/Right/HCenter)
    function align(i) {
        const s = duet && lines[i] ? (lines[i].side === undefined ? -1 : lines[i].side) : 0
        return s < 0 ? Text.AlignLeft : s > 0 ? Text.AlignRight : Text.AlignHCenter
    }
    // line i lights up word by word: it is the current line and has word timing
    function karaoke(i) { return synced && i === line && !!lines[i] && !!lines[i].words }
    // two or more singers have names: one name alone (often the band's) tells nothing
    readonly property bool named: new Set(lines.filter(l => l.who && !l.gap).map(l => l.who)).size > 1
    // the singer's name goes above line i when the voice changes there (breaks do not count)
    function nameAt(i) {
        const l = lines[i]
        if (!named || !l || !l.who || l.gap) return ""
        let k = i - 1
        while (k >= 0 && lines[k].gap) k--
        return k >= 0 && lines[k].who === l.who ? "" : l.who
    }
    // line i needs StyledText: word timing, a break's dots, a singer's name or backing vocals
    function styled(i) { const l = lines[i]; return !!l && (karaoke(i) || !!l.gap || nameAt(i) !== "" || !!l.bg) }
    function esc(s) { return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") }
    // what a theme shows for line i (StyledText when styled(i)); `on`/`off`: colors of sung/unsung words
    function lineText(i, on, off) {
        const l = lines[i]
        if (!l) return " " // a delegate may outlive a shorter list
        if (!styled(i)) return l.value || " "
        // a break: three dots that light up one by one as it runs
        if (l.gap) return [0, 1, 2].map(k => "<font color='" + (i === line && gapDone > k / 3 ? on : off) + "'>●</font>").join(" ")
        const who = nameAt(i), body = karaoke(i) ? sung(l, word, on, off, wordDone) : esc(l.value || " ")
        return (who ? "<font size='1' color='" + off + "'>" + esc(who) + "</font><br>" : "") + body
             + (l.bg ? "<br><font size='2' color='" + off + "'><i>" + esc(l.bg) + "</i></font>" : "")
    }
    // the line as StyledText: sung words in `on`, the rest in `off`; the word being sung (upto) lights up letter by
    // letter as far as `done` (0..1, whole when left out)
    function sung(l, upto, on, off, done) {
        const vals = l.words.map(w => w.value), cur = upto >= 0 && upto < vals.length ? Array.from(vals[upto]) : [] // `word` may lag a line change
        const lit = Math.round((done === undefined ? 1 : done) * cur.length)
        const a = (vals.slice(0, Math.max(0, upto)).join("") + cur.slice(0, lit).join("")).replace(/^\s+/, "")
        let b = cur.slice(lit).join("") + vals.slice(upto + 1).join("")
        if (!a) b = b.replace(/^\s+/, "")
        return "<font color='" + on + "'>" + esc(a) + "</font><font color='" + off + "'>" + esc(b) + "</font>"
    }
    function load() {
        const id = songId
        if (!active || live || id === forId) return
        forId = id
        raw = []; synced = false; offset = 0; failed = false
        if (!id) return
        loading = true
        // enhanced: word timing as cueLine[].cue[] (OpenSubsonic songLyrics v2); older servers ignore it
        Player.get(ly, "getLyricsBySongId", { id: id, enhanced: true }, r => {
            if (id !== forId) return
            loading = false
            if (!r) return failed = true
            // v2 also lists translations and pronunciations; show the main track (else whatever there is)
            const list = (r.lyricsList && r.lyricsList.structuredLyrics) || []
            const main = list.filter(l => !l.kind || l.kind === "main")
            const all = main.length ? main : list
            const pick = all.find(l => l.synced) || all[0]
            if (!pick) return
            synced = !!pick.synced
            offset = pick.offset || 0
            raw = withCues(own(pick.line), pick.cueLine || [], pick.agents)
        })
    }
    // later, not inside the binding update that triggered it (an immediate reply would loop the bindings)
    onSongIdChanged: Qt.callLater(load)
    onActiveChanged: Qt.callLater(load)
    Binding { target: ly; property: "raw"; value: ly.own(Subwave.lyrics.lines); when: ly.live }
    Binding { target: ly; property: "synced"; value: !!Subwave.lyrics.synced; when: ly.live }
    Binding { target: ly; property: "offset"; value: Subwave.lyrics.offset || 0; when: ly.live }
    Binding { target: ly; property: "loading"; value: ly.lyState === "loading" || ly.lyState === "retry"; when: ly.live }
    Binding { target: ly; property: "failed"; value: false; when: ly.live }
    Component.onCompleted: Qt.callLater(load)
}
