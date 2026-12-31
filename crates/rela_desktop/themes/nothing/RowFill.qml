// What lies under a song's row, with the line below it.
import QtQuick
import Rela

Rectangle {
    required property var row // a SongItem
    anchors.fill: parent
    color: row.selected || row.lifted ? App.theme.surface2 : row.hovered ? App.theme.surface : "transparent"
    border.width: row.lifted ? 1 : 0
    border.color: App.theme.fg
    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: App.theme.line; visible: !parent.row.lifted }
}
