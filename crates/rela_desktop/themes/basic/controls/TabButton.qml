// A rounded tab: a soft fill when it is the open one.
import QtQuick
import QtQuick.Controls.Basic as B

B.TabButton {
    id: c
    horizontalPadding: 14
    background: Rectangle {
        implicitHeight: 36
        radius: 8
        readonly property color fg: c.palette.windowText
        color: Qt.rgba(fg.r, fg.g, fg.b, c.checked ? 0.12 : c.hovered ? 0.06 : 0)
    }
}
