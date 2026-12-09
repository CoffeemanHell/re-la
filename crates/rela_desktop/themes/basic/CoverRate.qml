// The heart on a cover's lower right; the stars open to its left while the pointer is over the heart or the stars.
// item: the song. The parent places it (anchors.right / anchors.bottom on the cover).
import QtQuick
import QtQuick.Controls.Basic
import "controls"

Rectangle {
    id: cr
    property var item
    property bool showing: false
    implicitWidth: row.implicitWidth + 8; implicitHeight: row.implicitHeight + 4
    radius: height / 2
    color: Qt.rgba(palette.window.r, palette.window.g, palette.window.b, 0.8)

    function update() {
        if (heartHover.hovered || (showing && starsHover.hovered)) { closer.stop(); showing = true }
        else closer.restart()
    }
    Timer { id: closer; interval: 250; onTriggered: cr.showing = false } // moving from the heart to the stars keeps them

    Row {
        id: row
        anchors.centerIn: parent
        Item {
            objectName: "coverStars"
            width: cr.showing ? stars.implicitWidth : 0; height: stars.implicitHeight
            Behavior on width { NumberAnimation { duration: 120 } }
            clip: true
            opacity: cr.showing ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 120 } }
            enabled: cr.showing
            Stars { id: stars; item: cr.item; anchors.right: parent.right }
            HoverHandler { id: starsHover; onHoveredChanged: cr.update() }
        }
        Heart {
            objectName: "coverHeart"
            item: cr.item
            HoverHandler { id: heartHover; onHoveredChanged: cr.update() }
        }
    }
}
