// One genre: its albums (a page at a time) and "Karışık çal" (random songs of it).
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var scroller // the theme's list or flickable: its place is kept in the history
    property var args
    property bool loading: false
    property bool failed: false
    property bool more: true
    property var saved: null  // from history: the albums already loaded and the scroll position
    property var loaded: []
    property bool restoring: false // while the grid settles on the saved albums, scrolling must not fetch more

    function load() {
        if (loading || !more || restoring) return
        loading = true
        failed = false
        Player.ask(root, "albums", { genre: args.name, offset: albums.count }, r => {
            loading = false
            if (!r) return failed = true
            more = r.more
            for (const a of r.items) { albums.append(a); loaded.push(a) }
        })
    }
    function shuffle() { Player.ask(root, "play", { kind: "genre", item: { name: args.name } }, r => {}) }
    function saveState() { return { albums: loaded, more: more, y: scroller.contentY } }
    Component.onCompleted: {
        if (!saved) return load()
        restoring = true
        loaded = saved.albums
        albums.append(loaded)
        more = saved.more
        Qt.callLater(() => { scroller.contentY = saved.y; restoring = false })
    }
    readonly property ListModel albums: ListModel {}
}
