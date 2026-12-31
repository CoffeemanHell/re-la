// Lyrics of a song. Synced lyrics follow the playback: the current line, and with
// word timing the current word. The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: ly
    property var song
    property bool active: true
    property bool live: false
    readonly property string songId: live ? Subwave.now.id || "" : song && song.id ? song.id : ""
    // as the core works them out (rela_core::lyrics): {start, value, side} and words, who, bg, end, bgEnd, gap and until
    property var lines: []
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
    // how far the current instrumental break has run, 0..1 (0 when the current line is not a break)
    readonly property real gapDone: {
        const l = line >= 0 && lines[line]
        return l && l.gap ? Math.max(0, Math.min(1, (ms - (l.start - offset)) / Math.max(1, l.until - l.start))) : 0
    }
    readonly property string lyState: live ? Subwave.lyricsState : ""
    // the listener moves the lines (set by the theme): they stay there for a while after it before they follow the song again
    property bool moving: false
    property bool browsing: false
    property int linger: 4000 // ms
    onMovingChanged: { if (moving) { _browsed.stop(); browsing = true } else _browsed.restart() }
    readonly property Timer _browsed: Timer { interval: ly.linger; onTriggered: ly.browsing = false }
    function lineAt(ms) {
        let k = -1
        for (let i = 0; i < lines.length && lines[i].start - offset <= ms; i++) k = i
        return k
    }
    // SUB/WAVE's lines as plain JS arrays and objects: from Rust they are Qt sequences (instanceof Array, not
    // Array.isArray), their words too; anything else is empty, an object with a `length` of its own included
    function arr(x) { return Array.isArray(x) || x instanceof Array ? JSON.parse(JSON.stringify(Array.from(x))) : [] }
    // the main voice and another one both sing: themes put the main voice on the left, the other on the right
    readonly property bool duet: lines.some(l => l.side === 1) && lines.some(l => l.side === -1)
    // the alignment of line i: the middle unless a duet (Text.AlignLeft/Right/HCenter)
    function align(i) {
        const s = duet && lines[i] ? lines[i].side : 0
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
        const who = nameAt(i), body = karaoke(i) ? sung(l, word, on, off) : esc(l.value || " ")
        return (who ? "<font size='1' color='" + off + "'>" + esc(who) + "</font><br>" : "") + body
             + (l.bg ? "<br><font size='2' color='" + off + "'><i>" + esc(l.bg) + "</i></font>" : "")
    }
    // the line as StyledText: sung words in `on`, the rest in `off`; each cue (a word or a syllable, as the server
    // times them) lights up whole when it starts: the server sends no timing within one
    function sung(l, upto, on, off) {
        const a = l.words.slice(0, upto + 1).map(w => w.value).join("").replace(/^\s+/, "")
        let b = l.words.slice(upto + 1).map(w => w.value).join("")
        if (!a) b = b.replace(/^\s+/, "")
        return "<font color='" + on + "'>" + esc(a) + "</font><font color='" + off + "'>" + esc(b) + "</font>"
    }
    function load() {
        const id = songId
        if (!active || live || id === forId) return
        forId = id
        lines = []; synced = false; offset = 0; failed = false; browsing = false
        if (!id) return
        loading = true
        Player.ask(ly, "lyrics", { id: id }, r => {
            if (id !== forId) return
            loading = false
            if (!r) return failed = true
            synced = r.synced
            offset = r.offset
            lines = r.lines
        })
    }
    // later, not inside the binding update that triggered it (an immediate reply would loop the bindings)
    onSongIdChanged: Qt.callLater(load)
    onActiveChanged: Qt.callLater(load)
    Binding { target: ly; property: "lines"; value: ly.arr(Subwave.lyrics.lines); when: ly.live }
    Binding { target: ly; property: "synced"; value: !!Subwave.lyrics.synced; when: ly.live }
    Binding { target: ly; property: "offset"; value: Subwave.lyrics.offset || 0; when: ly.live }
    Binding { target: ly; property: "loading"; value: ly.lyState === "loading" || ly.lyState === "retry"; when: ly.live }
    Binding { target: ly; property: "failed"; value: false; when: ly.live }
    Component.onCompleted: Qt.callLater(load)
}
