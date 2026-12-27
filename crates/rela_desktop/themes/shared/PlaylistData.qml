// One playlist: play, shuffle; its owner can rename, delete and remove songs.
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var scroller // the theme's list or flickable: its place is kept in the history
    property var args
    readonly property var w: Window.window
    property var saved: null  // from history: the playlist and the top row
    property var pl: null
    property var songs: []
    property bool failed: false
    property bool busy: false // one removal at a time: indexes shift after each
    property bool editable: false // the listener's own

    function load() {
        pl = null
        failed = false
        Player.ask(root, "playlist", { id: args.id }, r => {
            if (!r) return failed = true
            pl = r.playlist
            songs = r.songs
            editable = r.mine
        })
    }
    function fail() { w.notify(qsTr("İşlem başarısız")) }
    function removeAt(i) {
        if (busy) return
        const before = songs
        busy = true
        songs = songs.filter((s, k) => k !== i)
        Player.ask(root, "playlistRemove", { id: pl.id, index: i }, r => {
            busy = false
            if (!r) { songs = before; fail() }
        })
    }
    function rename() {
        w.askName(qsTr("Yeniden adlandır"), pl.name, name => {
            const before = pl.name
            pl = Object.assign({}, pl, { name: name })
            Player.ask(root, "playlistRename", { id: pl.id, name: name }, r => { if (!r) { pl = Object.assign({}, pl, { name: before }); fail() } })
        })
    }
    function remove() {
        w.confirm(qsTr("Playlist silinsin mi?"), () => Player.ask(root, "playlistDelete", { id: pl.id }, r => r ? w.go("playlists") : fail()))
    }
    function shuffled(a) { return Util.shuffled(a) }
    function saveState() { return { pl: pl, songs: songs, editable: editable, row: scroller.indexAt(30, scroller.contentY + 30) } }
    Component.onCompleted: {
        if (!saved) return load()
        pl = saved.pl
        songs = saved.songs
        editable = saved.editable
        Qt.callLater(() => { if (saved.row > 0) scroller.positionViewAtIndex(saved.row, ListView.Beginning) })
    }
}
