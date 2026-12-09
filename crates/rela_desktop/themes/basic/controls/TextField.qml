// A rounded text field on the surface color; the accent outlines it while it has the focus.
import QtQuick
import QtQuick.Controls.Basic as B

B.TextField {
    id: c
    leftPadding: 12; rightPadding: 12
    background: Rectangle {
        implicitWidth: 200; implicitHeight: 36
        radius: 8
        color: c.palette.base
        border.width: c.activeFocus ? 2 : 1
        border.color: c.activeFocus ? c.palette.highlight : c.palette.mid
    }
}
