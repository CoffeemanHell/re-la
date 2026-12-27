// Playlists: name, song count, length, owner. "Yeni playlist" makes an empty one.
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var args
    readonly property var w: Window.window
    property var lists: null
    property bool failed: false

    function load() {
        lists = null
        failed = false
        Player.ask(root, "playlists", {}, r => { if (r) lists = r; else failed = true })
    }
    function create() {
        w.askName(qsTr("Yeni playlist"), "", name => Player.ask(root, "playlistNew", { name: name }, r => r ? load() : w.notify(qsTr("İşlem başarısız"))))
    }
    Component.onCompleted: load()
}
