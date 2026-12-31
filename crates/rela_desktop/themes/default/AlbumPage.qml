// One album: header with play / shuffle / add, then the songs (disc headers on multi-disc albums).
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import shared
import Rela

AlbumData {
    id: root
    scroller: songList

    SongList {
        id: songList
        anchors.fill: parent
        visible: root.album !== null
        clip: true
        leftMargin: 24; rightMargin: 24; bottomMargin: 24
        songs: root.songs
        ScrollBar.vertical: Scroll { gutter: false }
        header: ColumnLayout {
            width: ListView.view.width - 48
            spacing: 0
            RowLayout {
                Layout.fillWidth: true
                spacing: 24
                Cover {
                    Layout.preferredWidth: 220; Layout.preferredHeight: 220; Layout.topMargin: 24; Layout.bottomMargin: 16
                    art: root.album ? root.album.coverArt || "" : ""; radius: 8
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4
                    Plain { text: qsTr("ALBÜM"); color: palette.placeholderText; font.letterSpacing: 1.1; font.pointSize: Qt.application.font.pointSize * 0.85 }
                    Plain {
                        Layout.fillWidth: true; elide: Text.ElideRight
                        text: root.album ? root.album.name : ""
                        font.pointSize: Qt.application.font.pointSize * 2; font.weight: Font.Bold
                    }
                    Link {
                        Layout.maximumWidth: parent.width
                        text: root.album ? root.album.artist || "" : ""
                        font.pointSize: Qt.application.font.pointSize * 1.15
                        active: !!(root.album && root.album.artistId)
                        onActivated: root.w.go("artist", { id: root.album.artistId })
                    }
                    Flow { // year · genres (each opens its genre) · songs · length
                        Layout.fillWidth: true
                        Plain { color: palette.placeholderText; text: root.album && root.album.year ? qsTr("%1  ·  ").arg(root.album.year) : "" }
                        Repeater {
                            model: root.genres
                            Link {
                                required property string modelData
                                text: modelData; color: palette.placeholderText; rightPadding: 10 // genres apart without a separator, so each is one clean link
                                onActivated: root.w.go("genre", { name: modelData })
                            }
                        }
                        Plain {
                            color: palette.placeholderText
                            text: !root.album ? "" : (root.genres.length ? qsTr(" ·  %n şarkı  ·  %1", "", root.songs.length) // after the genre links
                                                                          : qsTr("%n şarkı  ·  %1", "", root.songs.length)).arg(root.length(root.album.duration || 0))
                        }
                    }
                    RowLayout {
                        Layout.topMargin: 12
                        spacing: 8
                        Button { text: qsTr("Çal"); icon.name: "media-playback-start"; highlighted: true; enabled: Sync.canControl && root.songs.length > 0; onClicked: Player.play(root.songs, 0) }
                        Button { text: qsTr("Karıştır"); icon.name: "media-playlist-shuffle"; enabled: Sync.canControl && root.songs.length > 0; onClicked: Player.play(root.shuffled(root.songs), 0) }
                        Button { text: qsTr("Sıraya ekle"); icon.name: "list-add"; enabled: Sync.canControl && root.songs.length > 0; onClicked: Util.queue(root.songs, root.w) }
                        Button {
                            id: addAll
                            text: qsTr("Tümünü playlist'e ekle"); icon.name: Util.icon("view-media-playlist"); enabled: root.songs.length > 0
                            onClicked: albumMenu.popup(addAll, 0, addAll.height)
                            PlaylistMenu { id: albumMenu; kind: "album"; item: root.album || {}; w: root.w }
                        }
                        Heart { item: root.album; kind: "album" }
                        Button {
                            text: "⋯"; implicitWidth: implicitHeight; ToolTip.visible: hovered; ToolTip.text: qsTr("Diğer"); ToolTip.delay: 500
                            onClicked: root.w.menu("album", root.album)
                        }
                    }
                }
            }
            TrackHeader { Layout.fillWidth: true; hideAlbum: true }
        }
        section.property: root.multiDisc ? "discNumber" : ""
        section.delegate: Plain {
            required property string section
            topPadding: 16; bottomPadding: 4
            text: qsTr("Disk %1").arg(section || 1)
            color: palette.placeholderText; font.weight: Font.DemiBold
        }
        delegate: TrackRow { required property var modelData; song: modelData; list: root.songs; number: modelData.track || index + 1; hideAlbum: true }
    }
    Loading { loading: root.loading; failed: root.failed; onRetry: root.load() }
}
