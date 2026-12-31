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
    property var taps // on this item: how many were made and wait for an answer, the last one the server took and what it set
    function sync() { if (!item || item.id !== setId) { setId = ""; on = !!(item && item.starred); taps = { made: 0, waiting: 0, last: 0, kept: on } } }
    onItemChanged: sync()
    Component.onCompleted: sync()
    function toggle() {
        const t = taps, n = ++t.made, to = !on
        on = to
        setId = item.id
        t.waiting++
        Player.ask(owner, "star", { kind: kind, id: item.id, on: to }, r => {
            t.waiting--
            if (r && n > t.last) { t.last = n; t.kept = to } // the answers may come in another order
            if (!t.waiting && t === taps) on = t.kept // the button may show another item by now
            if (!r) w.notify(qsTr("İşlem başarısız"))
        })
    }
}
