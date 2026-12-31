// One album: header with play / shuffle / add, then the songs (disc headers on multi-disc albums).
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var scroller // the theme's list or flickable: its place is kept in the history
    property var args
    readonly property var w: Window.window
    property var res: null    // {album, songs, genres (names), multiDisc}; null while loading
    readonly property var album: res ? res.album : null
    readonly property var songs: res ? res.songs : []
    readonly property var genres: res ? res.genres : []
    readonly property bool multiDisc: res !== null && res.multiDisc
    property bool loading: false
    property bool failed: false
    property var saved: null  // from history: the album and the scroll position

    function load() {
        loading = true
        failed = false
        Player.ask(root, "album", { id: args.id }, r => {
            loading = false
            if (!r) return failed = true
            if (r.multiDisc) r.songs.forEach(s => s.discNumber = s.discNumber || 1) // as the core counts them: one title for the first disc
            res = r
        })
    }
    function length(d) { return Util.length(d) }
    function shuffled(a) { return Util.shuffled(a) }
    function saveState() { return { res: res, row: scroller.indexAt(30, scroller.contentY) } } // -1: header
    Component.onCompleted: {
        if (!saved) return load()
        res = saved.res
        Qt.callLater(() => { if (saved.row > 0) scroller.positionViewAtIndex(saved.row, ListView.Beginning) })
    }
}
