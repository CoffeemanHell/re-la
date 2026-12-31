// Search: artists, albums and songs. The top bar field updates args while this page is open.
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var scroller // the theme's list or flickable: its place is kept in the history
    property var args
    property var saved: null  // from history: results and scroll
    property var res: null    // {songs, albums, artists}; null until the first answer
    property bool failed: false
    property bool ready: false
    readonly property var artists: res ? res.artists : []
    readonly property var albums: res ? res.albums : []
    readonly property var songs: res ? res.songs : []

    function load() {
        const q = args.query
        failed = false
        Player.ask(root, "search", { text: q }, r => {
            if (q !== args.query) return // typed on: a newer request is coming
            if (r) res = r // until here the last results stay: a page that empties at every letter flickers
            else { res = null; failed = true }
        })
    }
    function saveState() { return { res: res, y: scroller.contentY } }
    onArgsChanged: if (ready) load()
    Component.onCompleted: {
        ready = true
        if (!saved) return load()
        res = saved.res
        Qt.callLater(() => scroller.contentY = saved.y)
    }
}
