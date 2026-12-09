// A thin rounded track, filled with the accent up to a small round handle that grows under the pointer.
import QtQuick
import QtQuick.Controls.Basic as B

B.Slider {
    id: c
    background: Rectangle {
        x: c.leftPadding + (c.horizontal ? 0 : (c.availableWidth - width) / 2)
        y: c.topPadding + (c.horizontal ? (c.availableHeight - height) / 2 : 0)
        implicitWidth: c.horizontal ? 200 : 4; implicitHeight: c.horizontal ? 4 : 200
        width: c.horizontal ? c.availableWidth : implicitWidth; height: c.horizontal ? implicitHeight : c.availableHeight
        radius: 2
        color: c.palette.mid
        Rectangle {
            y: c.horizontal ? 0 : c.visualPosition * parent.height
            width: c.horizontal ? c.position * parent.width : parent.width
            height: c.horizontal ? parent.height : (1 - c.visualPosition) * parent.height
            radius: 2
            color: c.enabled ? c.palette.highlight : c.palette.mid
        }
    }
    handle: Rectangle {
        readonly property real size: c.pressed || c.hovered || c.visualFocus ? 16 : 12
        x: c.leftPadding + (c.horizontal ? c.visualPosition * (c.availableWidth - width) : (c.availableWidth - width) / 2)
        y: c.topPadding + (c.horizontal ? (c.availableHeight - height) / 2 : c.visualPosition * (c.availableHeight - height))
        implicitWidth: size; implicitHeight: size
        radius: size / 2
        color: c.enabled ? c.palette.windowText : c.palette.mid
        border.width: c.visualFocus ? 3 : 0 // keyboard focus: the accent around the knob
        border.color: c.palette.highlight
        Behavior on implicitWidth { NumberAnimation { duration: 100 } }
    }
}
