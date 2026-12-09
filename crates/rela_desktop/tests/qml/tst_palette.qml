// shared/ThemeColors.qml: two colors in, a readable set out, whatever the user picks.
import QtQuick
import QtTest
import shared

Item {
    Component { id: paletteComp; ThemeColors {} }
    Component { id: coverComp; CoverColor {} }

    TestCase {
        name: "palette"
        function make(props) { return createTemporaryObject(paletteComp, null, props) }

        function test_contrast_holds_data() {
            const rows = []
            for (const bg of ["#000000", "#ffffff", "#777777", "#1040c0", "#f6efb0"])
                for (const accent of ["#4fd1c5", bg, "#ffff00"])
                    rows.push({ tag: bg + " " + accent, bg: bg, accent: accent })
            return rows
        }
        function test_contrast_holds(d) {
            const p = make({ bg: d.bg, accent: d.accent })
            verify(p.contrast(p.fg, p.window) >= 4.5, "fg " + p.contrast(p.fg, p.window))
            verify(p.contrast(p.muted, p.window) >= 3, "muted " + p.contrast(p.muted, p.window))
            verify(p.contrast(p.acc, p.window) >= 3, "accent " + p.contrast(p.acc, p.window))
            verify(p.contrast(p.accentFg, p.acc) >= 4.5, "accentFg " + p.contrast(p.accentFg, p.acc))
        }
        function test_dark_follows_bg() {
            verify(make({ bg: "#111317" }).dark)
            verify(!make({ bg: "#f6efb0" }).dark)
        }
        function test_cover_color_used_only_when_on() {
            const off = make({ bg: "#111317", accent: "#4fd1c5", coverColor: "#c03050", fromCover: false })
            verify(Math.abs(off.acc.hslHue - Qt.color("#4fd1c5").hslHue) < 0.03)
            const on = make({ bg: "#111317", accent: "#4fd1c5", coverColor: "#c03050", fromCover: true })
            const dh = Math.abs(on.acc.hslHue - Qt.color("#c03050").hslHue)
            verify(Math.min(dh, 1 - dh) < 10 / 360, "hue " + on.acc.hslHue)
        }
        function test_invalid_falls_back() {
            const p = make({ bg: "nope", accent: "" })
            compare(String(p.window), "#111317")
            compare(String(p.acc), "#4fd1c5")
            verify(p.valid("#12ab3f"))
            verify(!p.valid("12ab3f") && !p.valid("") && !p.valid(undefined) && !p.valid("#12ab3"))
        }
        // the cover's color (shared/CoverColor.qml), for an accent that follows the cover
        function test_average_of_image() {
            const c = createTemporaryObject(coverComp, parent, { source: Qt.resolvedUrl("red.png") })
            tryVerify(() => c.color.a > 0, 3000)
            const want = Qt.color("#c03050")
            verify(Math.abs(c.color.r - want.r) < 0.05 && Math.abs(c.color.g - want.g) < 0.05 && Math.abs(c.color.b - want.b) < 0.05, String(c.color))
        }
        function test_no_source_is_transparent() {
            const c = createTemporaryObject(coverComp, parent, { source: "" })
            wait(100)
            compare(c.color.a, 0)
        }
        // ordinary buttons sit on surface2: their text must read there too, not only on the window (mid grays)
        function test_surfaces_keep_text_readable_data() { return ["#757575", "#808080", "#6a6a6a", "#111317", "#f6efb0"].map(b => ({ tag: b, bg: b })) }
        function test_surfaces_keep_text_readable(d) {
            const p = make({ bg: d.bg })
            for (const k of ["surface", "surface2"])
                verify(p.contrast(p.fg, p[k]) >= 4.5, k + " " + p.contrast(p.fg, p[k]))
        }
        // the same cover again after it was dropped: Qt may answer from its own cache without imageLoaded
        function test_same_cover_again() {
            const c = createTemporaryObject(coverComp, parent, { source: Qt.resolvedUrl("red.png") })
            tryVerify(() => c.color.a > 0, 3000)
            c.source = ""
            compare(c.color.a, 0)
            c.source = Qt.resolvedUrl("red.png")
            tryVerify(() => c.color.a > 0, 3000)
        }
        function test_palette_falls_back_without_cover() {
            const p = make({ bg: "#111317", accent: "#4fd1c5", coverColor: "transparent", fromCover: true })
            compare(String(p.acc), "#4fd1c5")
        }
    }
}
