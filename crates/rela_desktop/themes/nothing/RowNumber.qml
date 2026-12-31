// The first cell of a song's row: its number, a red dot when it is the current song, and under the pointer a button that
// plays it (or pauses it, when it is what sounds).
import QtQuick
import QtQuick.Controls.Basic
import Rela

AbstractButton {
    id: n
    required property var row // a SongItem
    readonly property bool button: row.hovered && row.playable
    objectName: "rowPlay"
    enabled: button
    focusPolicy: Qt.NoFocus
    implicitHeight: 24
    text: n.button ? (n.row.sounding ? "⏸" : "▶") : n.row.current ? "●" : String(n.row.number).padStart(2, "0")
    Accessible.name: row.sounding ? qsTr("Duraklat") : qsTr("Çal")
    contentItem: Mono { text: n.text; verticalAlignment: Text.AlignVCenter; color: n.button ? App.theme.fg : n.row.current ? App.theme.accent : App.theme.muted }
    onClicked: row.toggle()
}
