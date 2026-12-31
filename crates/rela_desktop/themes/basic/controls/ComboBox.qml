// A rounded combo box, and a rounded list under it.
import QtQuick
import QtQuick.Controls.Basic as B
import QtQuick.Controls.impl

B.ComboBox {
    id: c
    background: Rectangle {
        implicitWidth: 140; implicitHeight: 36
        radius: 8
        readonly property color fg: c.palette.buttonText
        color: Qt.tint(c.palette.button, Qt.rgba(fg.r, fg.g, fg.b, c.pressed ? 0.16 : c.hovered ? 0.08 : 0))
        border.width: c.visualFocus ? 2 : 0; border.color: c.palette.highlight
    }
    indicator: ColorImage { // the style's arrow is drawn in palette.dark: black on a dark background
        x: c.mirrored ? 10 : c.width - width - 10; y: (c.height - height) / 2
        width: 14; height: 14; sourceSize: Qt.size(14, 14)
        source: "../icons/go-down.svg"
        color: c.palette.buttonText
        opacity: c.enabled ? 0.8 : 0.35
    }
    popup.background: Rectangle { radius: 8; color: c.palette.base; border.width: 1; border.color: c.palette.mid }
}
