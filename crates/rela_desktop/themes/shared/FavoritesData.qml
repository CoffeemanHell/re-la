// Starred songs, albums and artists, one pill each.
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var args
    property var saved: null  // from history: the reply and the tab
    property var res: null    // {songs, albums, artists}; null while loading
    property bool failed: false
    property int tab: 0
    readonly property var songs: res ? res.songs : []
    readonly property var albums: res ? res.albums : []
    readonly property var artists: res ? res.artists : []

    function load() {
        res = null
        failed = false
        Player.ask(root, "favorites", {}, r => { if (r) res = r; else failed = true })
    }
    function saveState() { return { res: res, tab: tab } }
    Component.onCompleted: {
        if (!saved) return load()
        res = saved.res
        tab = saved.tab
    }
}
