// Favorite state of a song, album or artist. Flips at once; a failed write flips back and says so.
// item: the object (its `starred` is the starting state); kind: song, album or artist. A theme's heart button shows `on` and calls toggle().
import QtQuick
import Rela

QtObject {
    property var item
    property string kind: "song"
    property var w     // the window: notify()
    property var owner // the button: a reply after it is gone is dropped
    property bool on: false
    property string setId: "" // flipped here: keep ours over the (stale) item object until the item changes
    property bool kept: false // what the server last took
    property int taps: 0
    function sync() { if (!item || item.id !== setId) { setId = ""; on = kept = !!(item && item.starred) } }
    onItemChanged: sync()
    Component.onCompleted: sync()
    function toggle() {
        const id = item.id, to = !on, tap = ++taps
        on = to
        setId = id
        Player.ask(owner, "star", { kind: kind, id: id, on: to }, r => {
            const same = setId === id // the button may show another item by now
            if (r) { if (same) kept = to; return }
            if (same && tap === taps) on = kept // a later tap has its own answer coming
            w.notify(qsTr("İşlem başarısız"))
        })
    }
}
