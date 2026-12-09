// A rounded spin box.
import QtQuick
import QtQuick.Controls.Basic as B

B.SpinBox {
    id: c
    background: Rectangle {
        implicitWidth: 140; implicitHeight: 36
        radius: 8
        color: c.palette.base
        border.width: c.activeFocus ? 2 : 1
        border.color: c.activeFocus ? c.palette.highlight : c.palette.mid
    }
}
