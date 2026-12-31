// Home: four strips of albums. "TÜMÜ" opens the Albums page with that order.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import shared
import Rela

HomeData {
    id: root
    scroller: flick

    strips: [["recent", qsTr("SON DİNLENENLER")], ["newest", qsTr("YENİ EKLENENLER")],
             ["frequent", qsTr("ÇOK DİNLENENLER")], ["random", qsTr("RASTGELE")]]

    Flickable {
        id: flick
        anchors.fill: parent
        visible: !root.empty
        contentHeight: col.implicitHeight + 72
        clip: true
        ScrollBar.vertical: Scroll {}
        ColumnLayout {
            id: col
            x: 36; y: 36; width: parent.width - 72
            spacing: 36
            Repeater {
                model: root.strips
                ColumnLayout {
                    id: strip
                    required property var modelData
                    required property int index
                    readonly property var albums: root.lists[modelData[0]] || []
                    Layout.fillWidth: true
                    visible: albums.length > 0
                    spacing: 14
                    RowLayout {
                        spacing: 8
                        Mono { text: String(strip.index + 1).padStart(2, "0") + " · " + strip.modelData[1]; color: App.theme.muted; Layout.fillWidth: true }
                        // the wheel scrolls the page; two fingers sideways move the strip, and these a page at a time
                        Pill { text: "←"; enabled: list.contentX > 0; onClicked: list.page(-1) }
                        Pill { text: "→"; enabled: list.contentX < list.contentWidth - list.width - 1; onClicked: list.page(1) }
                        Pill { text: qsTr("TÜMÜ"); onClicked: root.w.go("albums", { type: strip.modelData[0] }) }
                    }
                    ListView {
                        id: list
                        Layout.fillWidth: true; Layout.preferredHeight: Math.max(226, (Player.options.gridSize || 172) + 54) // AlbumCard's height
                        orientation: ListView.Horizontal
                        interactive: false
                        spacing: 20
                        clip: true
                        model: strip.albums
                        delegate: AlbumCard { required property var modelData; album: modelData }
                        function to(x) { contentX = Math.max(0, Math.min(contentWidth - width, x)) }
                        function page(dir) { to(contentX + dir * (width - 100)) }
                        WheelHandler {
                            orientation: Qt.Horizontal
                            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                            onWheel: e => { list.ready = false; list.to(list.contentX - (e.pixelDelta.x || e.angleDelta.x / 2)); list.ready = true } // with the fingers, not after them
                        }
                        property bool ready: false // no animation while restoring
                        Behavior on contentX { enabled: list.ready; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
                        onContentXChanged: root.stripX[strip.modelData[0]] = contentX
                        Component.onCompleted: Qt.callLater(() => {
                            const x = root.saved ? root.saved.x[strip.modelData[0]] : undefined
                            if (x !== undefined) contentX = x
                            ready = true
                        })
                    }
                }
            }
        }
    }
    Loading { loading: root.pending > 0 && root.empty; failed: root.failed && root.empty; onRetry: root.load() }
    Empty { visible: root.pending === 0 && !root.failed && root.empty; text: qsTr("KÜTÜPHANE BOŞ") }
}
