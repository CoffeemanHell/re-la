// Artist tile: round picture, name, album count. Click opens the artist page.
// artist: an artist as the pages get it.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Rela

Item {
    id: card
    property var artist
    readonly property var w: ApplicationWindow.window // null inside TapHandler (not an Item)
    width: Math.round((Player.options.gridSize || 172) * 150 / 172); height: width + 50 // scales with the album cards
    HoverHandler { id: hov; cursorShape: Qt.PointingHandCursor }
    TapHandler { id: tap; onTapped: card.w.go("artist", { id: card.artist.id }) }
    TapHandler { acceptedButtons: Qt.RightButton; onTapped: card.w.menu("artist", card.artist) }

    Rectangle {
        anchors.fill: parent; anchors.margins: -6
        radius: 8
        color: hov.hovered || tap.pressed ? palette.alternateBase : "transparent"
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 2
        scale: tap.pressed ? 0.98 : 1
        Behavior on scale { NumberAnimation { duration: 90 } }
        Cover {
            Layout.preferredWidth: card.width; Layout.preferredHeight: card.width
            art: card.artist.coverArt || ""; radius: card.width / 2
        }
        Item { Layout.preferredHeight: 4 }
        Plain { Layout.fillWidth: true; elide: Text.ElideRight; horizontalAlignment: Text.AlignHCenter; text: card.artist.name || ""; font.weight: Font.DemiBold }
        Plain {
            Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter
            visible: (card.artist.albumCount || 0) > 0 // search3 sends 0 for unknown
            text: qsTr("%n albüm", "", card.artist.albumCount)
            color: palette.placeholderText
            font.pointSize: Qt.application.font.pointSize * 0.9
        }
        Item { Layout.fillHeight: true }
    }
}
