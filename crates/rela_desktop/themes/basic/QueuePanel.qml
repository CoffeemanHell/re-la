// The queue at the window's right edge: what plays next, with save, clear and a pin that keeps it open (and saved).
// Main places it and decides when it shows.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import "controls"
import QtQuick.Layouts
import Rela

Pane {
    id: root
    objectName: "queuePanel"
    property var w // the window
    readonly property bool pointerIn: hover.hovered
    // a card, 8 px in from the window's edges; a line around it when it lies over a page
    topInset: 8; bottomInset: 8; rightInset: 8
    padding: 8; topPadding: 16; bottomPadding: 16; rightPadding: 16
    background: Rectangle {
        radius: 12
        color: root.palette.base
        border.width: root.w && !root.w.queuePushes ? 1 : 0
        border.color: root.palette.mid
    }
    HoverHandler { id: hover }

    ColumnLayout {
        anchors.fill: parent
        spacing: 6
        RowLayout {
            Plain { text: qsTr("Sıra  %n", "", Player.queueLength); font.weight: Font.DemiBold; Layout.fillWidth: true; Layout.leftMargin: 4 }
            ToolButton {
                objectName: "queueSave"
                visible: Player.queueLength > 0
                icon.source: "icons/document-save.svg"
                text: qsTr("Kuyruğu playlist olarak kaydet")
                display: AbstractButton.IconOnly
                ToolTip.visible: hovered; ToolTip.text: text; ToolTip.delay: 500
                onClicked: root.w.askName(qsTr("Kuyruğu playlist olarak kaydet"), "", name =>
                    Player.set(root, "createPlaylist", { name: name, songId: Player.queue.map(s => s.id) },
                               r => root.w.notify(r ? qsTr("Playlist oluşturuldu: %1").arg(name) : qsTr("İşlem başarısız"))))
            }
            ToolButton {
                objectName: "queueClear"
                visible: Player.index < Player.queueLength - 1
                enabled: Sync.canControl
                icon.source: "icons/edit-clear-all.svg"
                text: qsTr("Sıradakileri temizle")
                display: AbstractButton.IconOnly
                ToolTip.visible: hovered; ToolTip.text: text; ToolTip.delay: 500
                onClicked: Player.clearUpcoming()
            }
            ToolButton {
                objectName: "queuePin"
                checkable: true
                checked: Player.options.queuePinned === true
                icon.source: "icons/window-pin.svg"
                text: checked ? qsTr("Sabitlemeyi kaldır") : qsTr("Açık tut")
                display: AbstractButton.IconOnly
                ToolTip.visible: hovered; ToolTip.text: text; ToolTip.delay: 500
                onToggled: {
                    if (!checked) root.w.queueHovered = true // unpinned under the pointer: it stays until the pointer leaves
                    Player.setOption("queuePinned", checked)
                }
            }
        }
        Item {
            Layout.fillWidth: true; Layout.fillHeight: true
            ListView {
                id: queueList
                anchors.fill: parent
                clip: true; spacing: 2
                // a new array would reset the list to the top: the model is set by hand and the scroll place kept
                property var songs: Player.queue
                onSongsChanged: { const y = contentY; model = songs; contentY = y }
                delegate: SongRow { required property var modelData; song: modelData; inQueue: true }
                ScrollBar.vertical: Scroll {}
                Component.onCompleted: { model = songs; positionViewAtIndex(Player.index, ListView.Center) }
                property int playing: Player.index // its signal also fires for other state: the handler only on a real change
                onPlayingChanged: Qt.callLater(() => positionViewAtIndex(playing, ListView.Contain)) // after a queue change in the same update (stateChanged comes first)
            }
            Plain {
                anchors.fill: parent; anchors.margins: 12
                visible: Player.queueLength === 0
                text: qsTr("Kuyruk boş.\nAlbümlerden ya da aramadan şarkı ekle; Radyo açıksa gerisi kendiliğinden gelir.")
                color: palette.placeholderText
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                wrapMode: Text.WordWrap
            }
        }
    }
}
