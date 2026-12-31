// The first cell of a song's row: its number, bars when it is the current song, and under the pointer a button that plays
// it (or pauses it, when it is what sounds).
import QtQuick
import QtQuick.Controls

Item {
    id: n
    required property var row // a SongItem
    readonly property bool button: row.hovered && row.playable
    Plain { anchors.centerIn: parent; visible: !n.button && !n.row.current; text: n.row.number; color: palette.placeholderText }
    Bars { anchors.centerIn: parent; visible: !n.button && n.row.current; active: n.row.sounding }
    component Act: ToolButton { anchors.centerIn: parent; implicitWidth: 28; implicitHeight: 28; display: AbstractButton.IconOnly; focusPolicy: Qt.NoFocus }
    Act { objectName: "rowPlay"; visible: n.button && !n.row.sounding; icon.name: "media-playback-start"; text: qsTr("Çal"); onClicked: n.row.toggle() }
    Act { objectName: "rowPause"; visible: n.button && n.row.sounding; icon.name: "media-playback-pause"; text: qsTr("Duraklat"); onClicked: n.row.toggle() }
}
