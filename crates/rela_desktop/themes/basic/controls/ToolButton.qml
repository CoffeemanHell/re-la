// A rounded tool button: nothing behind it until the pointer is over it, it is pressed or checked.
import QtQuick
import QtQuick.Controls.Basic as B

B.ToolButton {
    id: c
    background: Rectangle {
        implicitWidth: 36; implicitHeight: 36
        radius: 8
        readonly property color fg: c.palette.windowText
        color: Qt.rgba(fg.r, fg.g, fg.b, c.down ? 0.16 : c.checked ? 0.12 : c.hovered ? 0.07 : 0)
    }
}
