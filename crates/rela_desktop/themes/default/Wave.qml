// Waveform bars for the seek row: one bar per 2 px, the song's peaks as a light outer bar and its
// loudness (RMS) as a solid inner one. The played part is in the highlight color, the rest dimmed. With the song's
// mood (its colours along the song, as a moodbar's) each bar takes its own colour instead, the rest dimmed more.
// A line in the text color marks where the song is.
// Both parts are drawn once per song and size; playing only moves the cut between them (no repaint per tick).
import QtQuick

Item {
    id: wv
    property var levels: [] // peaks 0..1
    property var rms: []    // same length, each <= its peak
    property var mood: []   // "#rrggbb" along the song ("" silence), any length; empty: the theme's colours
    property real value: 0  // 0..1 played
    readonly property real cut: Math.round(width * (value > 0 ? Math.min(1, value) : 0)) // NaN -> 0

    function draw(canvas, played) {
        const c = canvas.getContext("2d")
        c.reset()
        const n = levels.length
        if (!n || width < 1) return
        const bars = Math.max(1, Math.floor(width / 2)), step = width / bars
        const top = (a, from, to) => { let v = 0; for (let k = from; k < to; k++) v = Math.max(v, a[k] || 0); return v }
        const plain = String(played ? palette.highlight : palette.placeholderText), m = mood.length
        c.fillStyle = plain
        const w = Math.max(1, step - 0.5)
        for (let i = 0; i < bars; i++) {
            const from = Math.floor(i * n / bars), to = Math.max(Math.floor((i + 1) * n / bars), from + 1)
            const peak = Math.max(1, top(levels, from, to) * height), body = Math.max(1, top(rms, from, to) * height)
            if (m) c.fillStyle = mood[Math.min(m - 1, Math.floor((i + 0.5) * m / bars))] || plain
            c.globalAlpha = played ? 0.45 : (m ? 0.2 : 0.3)
            c.fillRect(i * step, (height - peak) / 2, w, peak)
            c.globalAlpha = played ? 1 : (m ? 0.45 : 0.75)
            c.fillRect(i * step, (height - body) / 2, w, body)
        }
    }
    onLevelsChanged: { lit.requestPaint(); dim.requestPaint() }
    onRmsChanged: { lit.requestPaint(); dim.requestPaint() }
    onMoodChanged: { lit.requestPaint(); dim.requestPaint() }
    onPaletteChanged: { lit.requestPaint(); dim.requestPaint() }

    Item { // left of the cut: the played canvas
        width: Math.max(0, line.x - 2); height: wv.height; clip: true
        Canvas { id: lit; width: wv.width; height: wv.height; onPaint: wv.draw(this, true); onWidthChanged: requestPaint(); onHeightChanged: requestPaint() }
    }
    Item { // right of the cut: the rest, shifted so its bars line up
        x: line.x + line.width + 2; width: Math.max(0, wv.width - x); height: wv.height; clip: true
        Canvas { id: dim; x: -parent.x; width: wv.width; height: wv.height; onPaint: wv.draw(this, false); onWidthChanged: requestPaint(); onHeightChanged: requestPaint() }
    }
    Rectangle { // the playhead: taller than the bars, which stop 2 px short of it on each side
        id: line
        objectName: "playhead"
        x: Math.max(0, Math.min(wv.width - width, wv.cut - 1)); y: -4
        width: 3; height: wv.height + 8; radius: 1.5
        color: palette.windowText
    }
}
