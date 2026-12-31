// Playlists (getPlaylists): name, song count, length, owner. "Yeni playlist" makes an empty one.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import shared
import Rela

PlaylistsData {
    id: root

    ColumnLayout {
        anchors.fill: parent; anchors.margins: 36
        spacing: 18
        RowLayout {
            PageTitle { text: qsTr("PLAYLIST'LER"); Layout.fillWidth: true }
            Pill { text: qsTr("YENİ PLAYLIST"); onClicked: root.create() }
        }
        ListView {
            Layout.fillWidth: true; Layout.fillHeight: true
            clip: true
            model: root.lists || []
            delegate: ListRow {
                required property var modelData
                showArt: true; art: modelData.coverArt || ""
                title: modelData.name
                detail: !modelData.mine // someone else's: their name too
                        ? qsTr("%n ŞARKI · %1 · %2", "", modelData.songCount).arg(DjKnobs.upper(Util.length(modelData.duration || 0))).arg(modelData.owner.toUpperCase())
                        : qsTr("%n ŞARKI · %1", "", modelData.songCount).arg(DjKnobs.upper(Util.length(modelData.duration || 0)))
                onClicked: root.w.go("playlist", { id: modelData.id })
                onMenuRequested: root.w.menu("playlist", modelData)

            }
            ScrollBar.vertical: Scroll {}
        }
    }
    Empty { visible: root.lists !== null && root.lists.length === 0; text: qsTr("PLAYLIST YOK") }
    Loading { loading: root.lists === null && !root.failed; failed: root.failed; onRetry: root.load() }
}
