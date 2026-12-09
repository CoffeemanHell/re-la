// A menu row with a rounded fill under the pointer.
import QtQuick
import QtQuick.Controls.Basic as B

B.MenuItem {
    id: c
    background: Rectangle {
        implicitWidth: 200; implicitHeight: 36
        radius: 6
        color: c.highlighted ? c.palette.highlight : "transparent"
    }
}
