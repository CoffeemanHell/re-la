// The playing song at the left of the browsing pages: cover (a click opens Now Playing), heart and stars, names, and
// the lyrics under them. A SUB/WAVE station shows its song and live lyrics; a plain station only its name.
import QtQuick
import QtQuick.Controls.Basic
import "controls"
import QtQuick.Layouts
import shared
import Rela

NowPlayingData {
    id: root
    objectName: "nowPanel"
    readonly property bool song: !Player.station.id && !!root.cur.id
    readonly property bool nothing: !Player.station.id && !root.cur.id

    Rectangle { // a card, 8 px in from the window's edges
        id: card
        anchors { fill: parent; leftMargin: 8; topMargin: 8; bottomMargin: 8 }
        radius: 12
        color: palette.base
    }

    ColumnLayout {
        anchors.fill: card; anchors.margins: 16
        spacing: 4
        Cover {
            objectName: "nowPanelCover"
            Layout.fillWidth: true; Layout.preferredHeight: width
            art: Player.station.id ? "" : root.cur.coverArt || ""
            url: root.live ? Subwave.coverUrl : ""
            radius: 8
            TapHandler { onTapped: root.w.go("nowplaying") }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
            CoverRate {
                anchors.right: parent.right; anchors.bottom: parent.bottom; anchors.margins: 8
                visible: root.song
                item: root.cur
            }
        }
        Item { Layout.preferredHeight: 6 }
        Plain {
            Layout.fillWidth: true
            elide: Text.ElideRight
            text: root.live && root.sw.title ? root.sw.title : Player.station.id ? Player.station.name : root.cur.title || qsTr("Çalan bir şey yok")
            color: root.nothing ? palette.placeholderText : palette.windowText
            font.pointSize: Qt.application.font.pointSize * 1.25; font.weight: Font.DemiBold
        }
        Plain { visible: !!Player.station.id; text: qsTr("● Canlı"); color: "#e5484d" }
        Plain { Layout.fillWidth: true; elide: Text.ElideRight; visible: root.live; text: root.sw.artist || "" }
        Plain { Layout.fillWidth: true; elide: Text.ElideRight; visible: root.live; color: palette.placeholderText; text: root.sw.album || "" }
        Link {
            Layout.fillWidth: true
            visible: root.song
            text: root.cur.artist || ""
            active: !!root.cur.artistId
            onActivated: root.w.go("artist", { id: root.cur.artistId })
        }
        Link {
            Layout.fillWidth: true
            visible: root.song
            text: root.cur.album || ""
            color: palette.placeholderText
            active: !!root.cur.albumId
            onActivated: root.w.go("album", { id: root.cur.albumId })
        }
        Plain { // why the DJ picked it
            Layout.fillWidth: true; elide: Text.ElideRight
            visible: root.song && !!root.cur.djWhy
            text: root.cur.djWhy || ""; color: palette.placeholderText; font.italic: true
        }
        Item { Layout.preferredHeight: 6 }
        Lyrics {
            Layout.fillWidth: true; Layout.fillHeight: true
            visible: root.song
            song: root.cur; active: root.visible && root.song
        }
        Lyrics {
            Layout.fillWidth: true; Layout.fillHeight: true
            visible: root.live
            live: true; active: root.visible && root.live
        }
        Item { Layout.fillHeight: true; visible: !root.song && !root.live }
    }
}
