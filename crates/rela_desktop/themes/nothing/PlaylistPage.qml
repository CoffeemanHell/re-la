// One playlist (getPlaylist): play, shuffle; its owner can rename, delete and remove songs.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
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
        clip: true
        leftMargin: 36; rightMargin: 36; bottomMargin: 36
        songs: root.songs
        ScrollBar.vertical: Scroll {}
        header: ColumnLayout {
            width: ListView.view.width - 72
            spacing: 0
            RowLayout {
                Layout.fillWidth: true
                spacing: 28
                Cover {
                    Layout.preferredWidth: 220; Layout.preferredHeight: 220; Layout.topMargin: 36; Layout.bottomMargin: 24
                    art: root.pl ? root.pl.coverArt || "" : ""; mono: false
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Mono { text: qsTr("PLAYLIST"); color: App.theme.muted }
                    Dots {
                        Layout.fillWidth: true
                        text: root.pl ? root.pl.name.toUpperCase() : ""
                        font.pixelSize: 40; lineHeight: 0.9
                        wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight
                    }
                    Mono {
                        color: App.theme.muted
                        text: root.pl ? qsTr("%n ŞARKI · %1 · %2", "", root.songs.length).arg(DjKnobs.upper(Util.length(root.pl.duration || 0))).arg(root.pl.owner.toUpperCase()) : ""
                    }
                    Flow {
                        Layout.fillWidth: true; Layout.topMargin: 10
                        spacing: 8
                        Pill { text: qsTr("ÇAL"); on: true; enabled: Sync.canControl && root.songs.length > 0; onClicked: Player.play(root.songs, 0) }
                        Pill { text: qsTr("KARIŞTIR"); enabled: Sync.canControl && root.songs.length > 0; onClicked: Player.play(root.shuffled(root.songs), 0) }
                        Pill { text: qsTr("SIRAYA EKLE"); enabled: Sync.canControl && root.songs.length > 0; onClicked: Util.queue(root.songs, root.w) }
                        Pill { text: qsTr("YENİDEN ADLANDIR"); visible: root.editable; onClicked: root.rename() }
                        Pill { text: qsTr("SİL"); danger: true; visible: root.editable; onClicked: root.remove() }
                    }
                }
            }
            TrackHeader { Layout.fillWidth: true; Layout.topMargin: 12 }
        }
        delegate: TrackRow {
            required property var modelData
            song: modelData; list: root.songs
            removable: root.editable && !root.busy
            onRemoveRequested: root.removeAt(index)
        }
    }
    Empty { visible: root.pl !== null && root.songs.length === 0; text: qsTr("BU PLAYLIST BOŞ") }
    Loading { loading: root.pl === null && !root.failed; failed: root.failed; onRetry: root.load() }
}
