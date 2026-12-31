// One playlist (getPlaylist): play, shuffle; its owner can rename, delete and remove songs.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import shared
import Rela

PlaylistData {
    id: root
    scroller: list

    SongList {
        id: list
        anchors.fill: parent
        visible: root.pl !== null
        clip: true; spacing: 2
        leftMargin: 24; rightMargin: 24; bottomMargin: 24
        songs: root.songs
        ScrollBar.vertical: Scroll {}
        header: ColumnLayout {
            id: head
            width: ListView.view.width - 48
            readonly property bool narrow: width < 640 // a smaller cover, as on the album's page
            spacing: 0
            RowLayout {
                Layout.fillWidth: true
                spacing: 24
                Cover {
                    Layout.preferredWidth: head.narrow ? 120 : 220; Layout.preferredHeight: Layout.preferredWidth; Layout.topMargin: 24; Layout.bottomMargin: 16
                    art: root.pl ? root.pl.coverArt || "" : ""; radius: 8
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4
                    Plain { text: qsTr("PLAYLIST"); color: palette.placeholderText; font.letterSpacing: 1.1; font.pointSize: Qt.application.font.pointSize * 0.85 }
                    Plain {
                        Layout.fillWidth: true; elide: Text.ElideRight
                        text: root.pl ? root.pl.name : ""
                        font.pointSize: Qt.application.font.pointSize * 2; font.weight: Font.Bold
                    }
                    Plain {
                        color: palette.placeholderText
                        text: root.pl ? qsTr("%n şarkı · %1 · %2", "", root.songs.length).arg(Util.length(root.pl.duration || 0)).arg(root.pl.owner) : ""
                    }
                    Flow {
                        Layout.fillWidth: true; Layout.topMargin: 12
                        spacing: 8
                        Button { text: qsTr("Çal"); icon.name: "media-playback-start"; highlighted: true; enabled: Sync.canControl && root.songs.length > 0; onClicked: Player.play(root.songs, 0) }
                        Button { text: qsTr("Karıştır"); icon.name: "media-playlist-shuffle"; enabled: Sync.canControl && root.songs.length > 0; onClicked: Player.play(root.shuffled(root.songs), 0) }
                        Button { text: qsTr("Sıraya ekle"); icon.name: "list-add"; enabled: Sync.canControl && root.songs.length > 0; onClicked: Util.queue(root.songs, root.w) }
                        Button { text: qsTr("Yeniden adlandır"); icon.name: Util.icon("edit-rename"); visible: root.editable; onClicked: root.rename() }
                        Button { text: qsTr("Sil"); icon.name: "edit-delete"; visible: root.editable; onClicked: root.remove() }
                    }
                }
            }
            TrackHeader { Layout.fillWidth: true }
        }
        delegate: TrackRow {
            required property var modelData
            song: modelData; list: root.songs
            removable: root.editable && !root.busy
            onRemoveRequested: root.removeAt(index)
        }
    }
    Empty { visible: root.pl !== null && root.songs.length === 0; text: qsTr("Bu playlist boş") }
    Loading { loading: root.pl === null && !root.failed; failed: root.failed; onRetry: root.load() }
}
