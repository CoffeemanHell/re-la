// A rounded combo box, and a rounded list under it.
import QtQuick
import QtQuick.Controls.Basic as B

B.ComboBox {
    id: c
    background: Rectangle {
        implicitWidth: 140; implicitHeight: 36
        radius: 8
        readonly property color fg: c.palette.buttonText
        color: Qt.tint(c.palette.button, Qt.rgba(fg.r, fg.g, fg.b, c.pressed ? 0.16 : c.hovered ? 0.08 : 0))
        border.width: c.visualFocus ? 2 : 0; border.color: c.palette.highlight
    }
    popup.background: Rectangle { radius: 8; color: c.palette.base; border.width: 1; border.color: c.palette.mid }
}
