// A menu row with a rounded fill under the pointer.
import QtQuick
import QtQuick.Controls.Basic as B

B.MenuItem {
    id: c
    background: Rectangle {
        implicitWidth: 200; implicitHeight: 36
        radius: 6
        // a soft fill: the row keeps the menu's text color (Basic draws it with windowText, highlighted or not)
        readonly property color fg: c.palette.windowText
        color: c.highlighted ? Qt.rgba(fg.r, fg.g, fg.b, 0.12) : "transparent"
    }
}
