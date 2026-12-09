// A menu row with a rounded fill under the pointer.
import QtQuick
import QtQuick.Controls.Basic as B

B.MenuItem {
    id: c
    background: Rectangle {
        implicitWidth: 200; implicitHeight: 36
        radius: 6
        // a soft fill: the row keeps the menu's text color (Basic draws it with windowText, highlighted or not). The fill
        // leans toward the text, or away from it where that would take the text below 4.5:1 (mid grays).
        readonly property color fg: c.palette.windowText
        readonly property color under: c.palette.window // the menu's own background
        function lum(x) { const ch = v => v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); return 0.2126 * ch(x.r) + 0.7152 * ch(x.g) + 0.0722 * ch(x.b) }
        function mix(a, b, t) { return Qt.rgba(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, 1) }
        readonly property color fill: {
            const toward = mix(under, fg, 0.12), a = lum(fg), b = lum(toward)
            return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05) >= 4.5 ? toward : mix(under, Qt.color(a > lum(under) ? "#000000" : "#ffffff"), 0.12)
        }
        color: c.highlighted ? fill : "transparent"
    }
}
