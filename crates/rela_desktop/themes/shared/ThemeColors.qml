// Two colors the user picks (background, accent) into a set every part of a theme can draw with, readable whatever
// was picked: text keeps 4.5:1 against the background, muted text and the accent 3:1, text on the accent 4.5:1.
// With fromCover, the accent is the cover's color (coverColor), when there is one.
import QtQuick

QtObject {
    id: tc
    property var bg            // "#rrggbb"; anything else: the default
    property var accent        // likewise
    property var coverColor: "transparent"
    property bool fromCover: false

    readonly property color defaultBg: "#111317"
    readonly property color defaultAccent: "#4fd1c5"
    function valid(t) { return typeof t === "string" && /^#[0-9a-fA-F]{6}$/.test(t) }

    // WCAG relative luminance and contrast ratio
    function luminance(c) {
        const ch = v => v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4)
        return 0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
    }
    function contrast(a, b) {
        const x = luminance(Qt.color(a)), y = luminance(Qt.color(b))
        return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
    }
    function mix(a, b, t) { return Qt.rgba(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, 1) }

    readonly property color window: valid(bg) ? bg : defaultBg
    // light text on a dark background, or dark on light: whichever reads better; pure white or black where the soft
    // ones fall short (mid grays)
    readonly property bool dark: contrast("#eceef2", window) >= contrast("#15171b", window)
    readonly property color fg: {
        const soft = Qt.color(dark ? "#eceef2" : "#15171b")
        return contrast(soft, window) >= 4.5 ? soft : Qt.color(dark ? "#ffffff" : "#000000")
    }
    readonly property color muted: {
        let t = 0.45, c = mix(fg, window, t)
        while (contrast(c, window) < 3 && t > 0) { t = Math.max(0, t - 0.05); c = mix(fg, window, t) }
        return c
    }
    // a step from the window toward the text; where that would cost the text its 4.5:1 (mid grays), the step goes the
    // other way, which only adds contrast
    function step(t) {
        const up = mix(window, fg, t)
        return contrast(fg, up) >= 4.5 ? up : mix(window, Qt.color(dark ? "#000000" : "#ffffff"), t)
    }
    readonly property color surface: step(0.04)
    readonly property color surface2: step(0.08)
    readonly property color line: step(0.12)
    // the accent in use: the cover's or the user's, made lighter (dark background) or darker until it stands out
    readonly property color acc: {
        const cover = Qt.color(coverColor || "transparent")
        let c = fromCover && cover.a > 0 ? cover : Qt.color(valid(accent) ? accent : defaultAccent)
        const h = c.hslHue < 0 ? 0 : c.hslHue, s = c.hslSaturation
        let l = c.hslLightness
        while (contrast(c, window) < 3 && l >= 0 && l <= 1) {
            l += dark ? 0.02 : -0.02
            c = Qt.hsla(h, s, Math.min(1, Math.max(0, l)), 1)
        }
        return c
    }
    readonly property color accentFg: contrast("#ffffff", acc) >= contrast("#000000", acc) ? "#ffffff" : "#000000"
}
