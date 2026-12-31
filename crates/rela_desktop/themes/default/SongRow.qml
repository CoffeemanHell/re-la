// One song in a compact list (queue, similar, popular, search). Hover: heart and ⋮; in the queue remove and ⋮ (a queue
// row is dragged to another place). What clicks and keys do is SongItem's.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import shared
import Rela

SongItem {
    id: row
    readonly property bool played: inQueue && index < Player.index
    width: ListView.view ? ListView.view.width - ListView.view.rightMargin : parent ? parent.width : 0
    height: 52

    RowFill { row: row }
    RowLayout {
        anchors.fill: parent; anchors.leftMargin: 10; anchors.rightMargin: 10
        spacing: 12
        RowNumber { Layout.preferredWidth: 24; Layout.fillHeight: true; row: row }
        Cover { Layout.preferredWidth: 38; Layout.preferredHeight: 38; art: row.song.coverArt || ""; radius: 4 }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 1
            Plain {
                Layout.fillWidth: true; elide: Text.ElideRight
                text: row.song.title || ""
                color: row.played ? palette.placeholderText : palette.windowText
                font.weight: row.current ? Font.Bold : Font.Medium // not the highlight color: the row is already tinted with it
            }
            Plain {
                Layout.fillWidth: true; elide: Text.ElideRight
                text: (row.song.artist || "") + (row.width > 640 && row.song.album ? "  ·  " + row.song.album : "") // the album when there is room
                color: palette.placeholderText
                font.pointSize: Qt.application.font.pointSize * 0.9
            }
        }
        Plain { text: row.w && row.w.tag ? row.w.tag(row.song) : ""; color: palette.placeholderText; font.pointSize: Qt.application.font.pointSize * 0.8; visible: !row.inQueue && !row.hovered } // the queue is narrow: the title gets the room
        Plain { text: row.w && row.w.fmt ? row.w.fmt(row.song.duration) : ""; color: palette.placeholderText; font.features: { "tnum": 1 }; visible: !row.hovered; Layout.preferredWidth: 40; horizontalAlignment: Text.AlignRight }
        Row {
            visible: row.hovered
            component Act: ToolButton {
                property string tip
                text: tip
                display: AbstractButton.IconOnly
                implicitWidth: 32; implicitHeight: 32
                ToolTip.visible: hovered; ToolTip.text: tip; ToolTip.delay: 500
            }
            Heart { visible: !row.inQueue; item: row.song }
            Act { objectName: "rowRemove"; visible: row.inQueue; enabled: Sync.canControl; icon.name: "list-remove"; tip: qsTr("Kuyruktan çıkar"); onClicked: row.takeOut() }
            Act { text: "⋮"; tip: qsTr("Diğer"); display: AbstractButton.TextOnly; onClicked: row.openMenu() }
        }
    }
}
