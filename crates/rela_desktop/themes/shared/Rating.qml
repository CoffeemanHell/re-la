// Star rating 0..5 of a song: rate(n) sets it, the same n again clears it. A failed write goes back and says so.
import QtQuick
import Rela

QtObject {
    property var item
    property var w     // the window: notify()
    property var owner // the stars: a reply after they are gone is dropped
    property int rating: 0
    property string ratedId: "" // rated here: keep ours over the (stale) song object until the song changes
    property int kept: 0 // what the server last took
    property int taps: 0
    function sync() { if (!item || item.id !== ratedId) { ratedId = ""; rating = kept = item && item.userRating ? item.userRating : 0 } }
    onItemChanged: sync()
    Component.onCompleted: sync()
    function rate(n) {
        const id = item.id, to = n === rating ? 0 : n, tap = ++taps
        rating = to
        ratedId = id
        Player.ask(owner, "rate", { id: id, rating: to }, r => {
            const same = ratedId === id // the stars may show another song by now
            if (r) { if (same) kept = to; return }
            if (same && tap === taps) rating = kept // a later tap has its own answer coming
            w.notify(qsTr("İşlem başarısız"))
        })
    }
}
