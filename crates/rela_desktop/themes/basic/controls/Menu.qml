// A rounded menu with a little room around its items.
import QtQuick
import QtQuick.Controls.Basic as B

B.Menu {
    id: c
    padding: 4
    delegate: MenuItem {}
    background: Rectangle {
        implicitWidth: 200; implicitHeight: 40
        radius: 10
        color: c.palette.base
        border.width: 1; border.color: c.palette.mid
    }
}
