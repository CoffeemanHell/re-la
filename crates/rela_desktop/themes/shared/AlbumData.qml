// One album (getAlbum): header with play / shuffle / add, then the songs (disc headers on multi-disc albums).
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var scroller // the theme's list or flickable: its place is kept in the history
    property var args
    readonly property var w: Window.window
    property var album: null
    property var songs: []
    property bool loading: false
    property bool failed: false
    property var saved: null  // from history: the album and the scroll position
    readonly property bool multiDisc: new Set(songs.map(s => s.discNumber || 1)).size > 1
    // genre names: OpenSubsonic's list, else the one genre tag
    readonly property var genres: !album ? [] : album.genres && album.genres.length ? album.genres.map(g => g.name) : album.genre ? [album.genre] : []

    function load() {
        loading = true
        failed = false
        Player.get(root, "getAlbum", { id: args.id }, r => {
            loading = false
            if (!r) return failed = true
            album = r.album
            songs = r.album.song || []
        })
    }
    function length(d) { return d >= 3600 ? qsTr("%1 sa %2 dk").arg(Math.floor(d / 3600)).arg(Math.floor(d % 3600 / 60)) : qsTr("%1 dk").arg(Math.round(d / 60)) }
    function shuffled(a) { return Util.shuffled(a) }
    function saveState() { return { album: album, songs: songs, row: scroller.indexAt(30, scroller.contentY) } } // -1: header
    Component.onCompleted: {
        if (!saved) return load()
        album = saved.album
        songs = saved.songs
        Qt.callLater(() => { if (saved.row > 0) scroller.positionViewAtIndex(saved.row, ListView.Beginning) })
    }
}
