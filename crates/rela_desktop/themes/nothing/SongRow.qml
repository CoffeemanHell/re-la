// One song in a compact list (queue, similar, popular, search). Hover: heart and ⋮; in the queue × and ⋮ (a queue row is
// dragged to another place). What clicks and keys do is SongItem's.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import shared
import Rela

SongItem {
    id: row
    width: ListView.view ? ListView.view.width : parent ? parent.width : 0
    height: 44

    RowFill { row: row }
    RowLayout {
        anchors.fill: parent; anchors.leftMargin: 6; anchors.rightMargin: 6
        spacing: 12
        RowNumber { Layout.preferredWidth: 22; Layout.fillHeight: true; row: row }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 1
            Mono { text: row.w && row.w.up ? row.w.up(row.song.title) : ""; Layout.fillWidth: true; font.bold: row.current; color: row.inQueue && row.index < Player.index ? App.theme.muted : App.theme.fg }
            Mono {
                text: row.w && row.w.up ? row.w.up(row.song.artist) : ""
                color: App.theme.muted; font.pixelSize: 9; Layout.fillWidth: true; elide: Text.ElideRight
            }
        }
        Mono { text: (row.song.suffix || "").toUpperCase(); color: App.theme.muted; font.pixelSize: 9; visible: !row.inQueue && !row.hovered } // the queue is narrow: the title gets the room
        Mono { text: row.w && row.w.fmt ? row.w.fmt(row.song.duration) : ""; color: App.theme.muted; font.pixelSize: 10; visible: !row.hovered }
        Row {
            visible: row.hovered
            spacing: 4
            Heart { visible: !row.inQueue; implicitHeight: 22; item: row.song }
            Pill { objectName: "rowRemove"; implicitHeight: 22; visible: row.inQueue; enabled: Sync.canControl; text: "×"; onClicked: row.takeOut(); ToolTip.visible: hovered; ToolTip.text: qsTr("Kuyruktan çıkar"); ToolTip.delay: 500 }
            Pill { implicitHeight: 22; text: "⋮"; onClicked: row.openMenu() }
        }
    }
}
