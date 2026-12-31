// One song as a table row (album, playlist, favorites, all tracks). Optional columns: Columns.qml and the header menu;
// some drop as the row narrows (bit rate below 1100 px, year 950, album 800 or hideAlbum, rating 700).
// What clicks and keys do is SongItem's: a double click plays `list` from this row, a right click opens the song menu.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import shared
import Rela

SongItem {
    id: row
    property bool hideAlbum: false
    function up(s) { return (s || "").toUpperCase() }
    width: ListView.view ? ListView.view.width - ListView.view.leftMargin - ListView.view.rightMargin : parent ? parent.width : 0
    height: 40

    RowFill { row: row }
    TrackColumns {
        anchors.fill: parent
        hideAlbum: row.hideAlbum
        Item { objectName: "col_num"; Layout.preferredWidth: 28; Layout.fillHeight: true; RowNumber { anchors.fill: parent; row: row } }
        Mono { objectName: "col_title"; Layout.fillWidth: true; Layout.preferredWidth: 300; text: row.up(row.song.title); font.bold: row.current }
        Repeater {
            model: parent.columns
            Loader {
                required property var modelData
                readonly property var c: modelData
                objectName: "col_" + c.key
                Layout.preferredWidth: c.w; Layout.fillWidth: !!c.fill; Layout.fillHeight: true
                sourceComponent: c.kind === "artists" ? artistsCell : c.kind === "heart" ? heartCell : c.kind === "stars" ? starsCell : textCell
                onLoaded: if (item.c !== undefined) item.c = c
            }
        }
    }

    // cells of the optional columns; text cells get their column (c) from the Loader
    Component {
        id: textCell
        Mono {
            property var c: ({}) // set by the Loader
            verticalAlignment: Text.AlignVCenter
            horizontalAlignment: c.align === "right" ? Text.AlignRight : c.align === "center" ? Text.AlignHCenter : Text.AlignLeft
            text: c.kind === "duration" ? (row.w ? row.w.fmt(row.song.duration) : "") : row.up(Columns.cell(c, row.song))
            color: App.theme.muted
        }
    }
    Component {
        id: artistsCell
        Item {
            id: names
            Row {
                anchors.verticalCenter: parent.verticalCenter
                Repeater {
                    // every artist of the song opens its page; without an artists list, the one artist
                    model: row.song.artists && row.song.artists.length ? row.song.artists : row.song.artist ? [{ id: row.song.artistId, name: row.song.artist }] : []
                    Link {
                        required property var modelData
                        required property int index
                        text: row.up(modelData.name) + (index < row.song.artists?.length - 1 ? "," : "")
                        rightPadding: 6
                        width: Math.max(0, Math.min(implicitWidth, names.width - x)) // the last one that fits ends in …
                        color: App.theme.muted
                        active: !!modelData.id
                        onActivated: row.w.go("artist", { id: modelData.id })
                    }
                }
            }
        }
    }
    Component { id: heartCell; Item { Heart { anchors.centerIn: parent; implicitHeight: 22; item: row.song } } }
    Component { id: starsCell; Item { Stars { anchors.centerIn: parent; item: row.song } } }
}
