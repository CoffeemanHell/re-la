// What lies under a song's row: the current song in a tint of the highlight, the selected row a little stronger than one
// under the pointer.
import QtQuick

Rectangle {
    required property var row // a SongItem
    function tint(c, a) { return Qt.rgba(c.r, c.g, c.b, a) }
    anchors.fill: parent
    radius: 6
    color: row.current && !row.lifted ? tint(palette.highlight, row.selected || row.hovered ? 0.32 : 0.22)
         : row.selected ? tint(palette.windowText, 0.13)
         : row.hovered || row.lifted ? palette.alternateBase : "transparent"
    border.width: row.lifted ? 1 : 0
    border.color: palette.highlight
}
