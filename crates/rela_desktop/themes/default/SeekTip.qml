// The time under the pointer over the seek slider, and under its handle while it is dragged.
import QtQuick
import QtQuick.Controls

ToolTip {
    id: tip
    required property Slider seek
    property var fmt: t => t
    readonly property real half: seek.handle ? seek.handle.width / 2 : 0
    readonly property real run: Math.max(1, seek.width - seek.leftPadding - seek.rightPadding - 2 * half)
    readonly property real part: seek.pressed ? seek.visualPosition : Math.max(0, Math.min(1, (hov.point.position.x - seek.leftPadding - half) / run))
    parent: seek
    objectName: "seekTip"
    visible: seek.enabled && (hov.hovered || seek.pressed)
    delay: 0; timeout: -1
    closePolicy: Popup.NoAutoClose
    enter: null; exit: null // it follows the pointer: no fading in and out on the way
    x: seek.leftPadding + half + part * run - width / 2
    y: -height - 2
    text: fmt(part * seek.to)
    HoverHandler { id: hov; parent: tip.seek }
}
