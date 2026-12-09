// A list row with a rounded fill, a little in from the list's edges.
import QtQuick
import QtQuick.Controls.Basic as B

B.ItemDelegate {
    id: c
    leftInset: 4; rightInset: 4
    background: Rectangle {
        implicitWidth: 100; implicitHeight: 36
        radius: 6
        readonly property color fg: c.palette.text
        border.width: c.visualFocus ? 2 : 0 // keyboard focus: a ring, apart from the selection's fill
        border.color: c.highlighted ? c.palette.highlightedText : c.palette.highlight
        color: c.highlighted ? c.palette.highlight : Qt.rgba(fg.r, fg.g, fg.b, c.down ? 0.12 : c.hovered ? 0.06 : 0)
    }
}
