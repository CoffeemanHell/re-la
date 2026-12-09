// A pill switch: the accent when on, a round knob that slides across.
import QtQuick
import QtQuick.Controls.Basic as B

B.Switch {
    id: c
    indicator: Rectangle {
        implicitWidth: 40; implicitHeight: 22
        x: c.text ? (c.mirrored ? c.width - width - c.rightPadding : c.leftPadding) : c.leftPadding + (c.availableWidth - width) / 2
        y: c.topPadding + (c.availableHeight - height) / 2
        radius: height / 2
        color: c.checked ? c.palette.highlight : c.palette.mid
        opacity: c.enabled ? 1 : 0.5
        border.width: c.visualFocus ? 2 : 0 // keyboard focus
        border.color: c.checked ? c.palette.highlightedText : c.palette.highlight
        Rectangle {
            x: c.checked ? parent.width - width - 3 : 3; y: 3
            width: parent.height - 6; height: width; radius: width / 2
            color: c.checked ? c.palette.highlightedText : c.palette.windowText
            Behavior on x { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
        }
    }
}
