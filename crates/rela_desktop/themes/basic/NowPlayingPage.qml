// Now playing: big cover over its own blurred copy, the heart and stars on it; the lyrics on the right. The queue is
// the window's own panel at the right edge (Main), and narrows the lyrics while it is open.
import QtQuick
import QtQuick.Controls.Basic
import "controls"
import QtQuick.Layouts
import QtQuick.Effects
import shared
import Rela

NowPlayingData {
    id: root

    Image {
        id: ambient
        anchors.fill: parent
        source: root.live ? Subwave.coverUrl : root.cur.coverArt ? "image://cover/" + root.cur.coverArt : ""
        sourceSize: Qt.size(300, 300)
        fillMode: Image.PreserveAspectCrop
        visible: false
    }
    MultiEffect {
        anchors.fill: parent; source: ambient
        visible: ambient.status === Image.Ready
        blurEnabled: true; blur: 1.0; blurMax: 64
        saturation: 0.2
    }
    Rectangle { anchors.fill: parent; color: palette.window; opacity: 0.6 }

    Plain {
        objectName: "strip"
        anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom
        anchors.leftMargin: 32; anchors.rightMargin: 32; anchors.bottomMargin: 10
        elide: Text.ElideRight
        text: root.strip
        color: palette.placeholderText
        font.features: { "tnum": 1 }
        ToolTip.visible: stripHover.hovered && Player.signalPath !== ""; ToolTip.text: Player.signalPath
        HoverHandler { id: stripHover }
    }

    RowLayout {
        anchors.fill: parent; anchors.margins: 32; anchors.bottomMargin: 40
        spacing: 32

        ColumnLayout {
            id: left
            // the cover is centred in the column; every text starts at the cover's left edge and is as wide as the cover
            // sized as if the queue were shut: an open queue pushes the lyrics aside and leaves the cover where it is
            readonly property real col: (root.width + (root.w && root.w.queueSpace || 0)) * 0.42
            readonly property real side: Math.max(120, Math.min(col - 16, root.height - 220))
            readonly property real edge: Math.max(0, (col - side) / 2) // from the set width, not the laid out one: no layout loop
            Layout.preferredWidth: col; Layout.maximumWidth: col
            Layout.fillWidth: false; Layout.fillHeight: true
            spacing: 6
            Item { Layout.fillHeight: true }
            Cover {
                objectName: "cover"
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: left.side; Layout.preferredHeight: left.side
                art: Player.station.id ? "" : root.cur.coverArt || ""
                url: root.live ? Subwave.coverUrl : ""
                radius: 8
                layer.enabled: true
                layer.effect: MultiEffect { shadowEnabled: true; shadowBlur: 1.0; shadowOpacity: 0.5; shadowVerticalOffset: 8 }
                CoverRate {
                    anchors.right: parent.right; anchors.bottom: parent.bottom; anchors.margins: 8
                    visible: !Player.station.id && !!root.cur.id
                    item: root.cur
                }
            }
            Item { Layout.preferredHeight: 8 }
            Plain {
                Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; Layout.preferredWidth: left.side; Layout.maximumWidth: left.side
                elide: Text.ElideRight; horizontalAlignment: Text.AlignLeft
                text: root.live && root.sw.title ? root.sw.title : Player.station.id ? Player.station.name : root.cur.title || qsTr("Çalan bir şey yok")
                font.pointSize: Qt.application.font.pointSize * 1.6; font.weight: Font.Bold
            }
            Plain { Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; visible: !!Player.station.id; text: qsTr("● Canlı"); color: "#e5484d" }
            Plain { Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; Layout.maximumWidth: left.side; elide: Text.ElideRight; visible: root.live; text: root.sw.artist || "" }
            Plain {
                Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; Layout.maximumWidth: left.side; elide: Text.ElideRight
                visible: root.live; color: palette.placeholderText; text: root.sw.album || ""
            }
            Plain {
                Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; Layout.maximumWidth: left.side; elide: Text.ElideRight
                visible: root.live && !!root.sw.dj; color: palette.placeholderText
                text: root.sw.show ? qsTr("DJ %1 · %2 · %n dinleyici", "", root.sw.listeners || 0).arg(root.sw.dj).arg(root.sw.show)
                                    : qsTr("DJ %1 · %n dinleyici", "", root.sw.listeners || 0).arg(root.sw.dj)
            }
            Plain { Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; visible: root.live && !Subwave.online; text: qsTr("Bağlantı yok"); color: "#e5484d" }
            Link {
                Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; Layout.maximumWidth: left.side
                visible: !Player.station.id
                text: root.cur.artist || ""
                active: !!root.cur.artistId
                onActivated: root.w.go("artist", {id: root.cur.artistId})
            }
            Link {
                Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; Layout.maximumWidth: left.side
                text: root.cur.album || ""
                color: palette.placeholderText
                visible: !Player.station.id
                active: !!root.cur.albumId
                onActivated: root.w.go("album", {id: root.cur.albumId})
            }
            Plain { // why the DJ picked it
                Layout.alignment: Qt.AlignLeft; Layout.leftMargin: left.edge; Layout.maximumWidth: left.side; elide: Text.ElideRight
                visible: !Player.station.id && !!root.cur.djWhy
                text: root.cur.djWhy || ""; color: palette.placeholderText; font.italic: true
            }
            Item { Layout.fillHeight: true }
        }

        Frame {
            Layout.fillWidth: true; Layout.fillHeight: true
            // one surface under all the tabs
            background: Rectangle { color: Qt.rgba(palette.base.r, palette.base.g, palette.base.b, 0.55); radius: 12 }
            ColumnLayout {
                anchors.fill: parent
                spacing: 6
                TabBar {
                    id: liveTabs // SUB/WAVE: no queue, the DJ picks
                    visible: root.live
                    TabButton { text: qsTr("Sözler"); width: implicitWidth }
                    TabButton { text: qsTr("İstek"); width: implicitWidth }
                }
                StackLayout {
                    Layout.fillWidth: true; Layout.fillHeight: true
                    visible: root.live
                    currentIndex: liveTabs.currentIndex
                    Lyrics { live: true; active: root.live && liveTabs.currentIndex === 0 }
                    RequestForm {}
                }
                Lyrics {
                    objectName: "npLyrics"
                    Layout.fillWidth: true; Layout.fillHeight: true
                    visible: !Player.station.id // a station without SUB/WAVE has no song lyrics; with it, the tabs above
                    song: root.cur; active: !Player.station.id
                }
            }
        }
    }
}
