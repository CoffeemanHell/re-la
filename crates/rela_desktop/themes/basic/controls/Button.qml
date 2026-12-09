// A rounded button: a soft fill, the accent when highlighted; flat ones show a fill only under the pointer.
import QtQuick
import QtQuick.Controls.Basic as B
import QtQuick.Controls.impl

B.Button {
    id: c
    horizontalPadding: 14
    // on the accent: the accent's text color (the style would take brightText, the window's text)
    readonly property color ink: c.highlighted ? c.palette.highlightedText : c.flat && !c.down ? c.palette.windowText : c.palette.buttonText
    icon.color: ink
    contentItem: IconLabel {
        spacing: c.spacing; mirrored: c.mirrored; display: c.display
        icon: c.icon; text: c.text; font: c.font
        color: c.ink
    }
    background: Rectangle {
        implicitWidth: 64; implicitHeight: 36
        radius: 8
        readonly property color fg: c.palette.buttonText
        visible: !c.flat || c.down || c.checked || c.highlighted || c.hovered || c.visualFocus
        // keyboard focus: a ring, the accent's text color on an accent button
        border.width: c.visualFocus ? 2 : 0
        border.color: c.highlighted ? c.palette.highlightedText : c.palette.highlight
        color: c.highlighted ? (c.down ? Qt.darker(c.palette.highlight, 1.15) : c.hovered ? Qt.lighter(c.palette.highlight, 1.08) : c.palette.highlight)
             : Qt.tint(c.flat ? "transparent" : c.palette.button,
                       Qt.rgba(fg.r, fg.g, fg.b, c.down ? 0.16 : c.hovered || c.checked ? 0.08 : 0))
        opacity: c.enabled ? 1 : 0.5
    }
}
