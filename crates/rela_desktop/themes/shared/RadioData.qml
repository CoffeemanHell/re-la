// Internet radio stations. Click plays the stream; the queue waits.
// The data and actions only: each theme draws it (its page inherits this).
import QtQuick
import Rela

Item {
    id: root
    property var args
    property var stations: null
    property bool failed: false

    function load() {
        stations = null
        failed = false
        Player.ask(root, "stations", {}, r => { if (r) stations = r; else failed = true })
    }
    Component.onCompleted: load()
}
