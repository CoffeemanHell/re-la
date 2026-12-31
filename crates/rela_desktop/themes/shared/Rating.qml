// Star rating 0..5 of a song: rate(n) sets it, the same n again clears it. A failed write goes back and says so.
import QtQuick
import Rela

QtObject {
    property var item
    property var w     // the window: notify()
    property var owner // the stars: a reply after they are gone is dropped
    property int rating: 0
    property string ratedId: "" // rated here: keep ours over the (stale) song object until the song changes
    property var taps // on this song: how many were made and wait for an answer, the last one the server took and what it set
    function sync() { if (!item || item.id !== ratedId) { ratedId = ""; rating = item && item.userRating ? item.userRating : 0; taps = { made: 0, waiting: 0, last: 0, kept: rating } } }
    onItemChanged: sync()
    Component.onCompleted: sync()
    function rate(n) {
        const t = taps, k = ++t.made, to = n === rating ? 0 : n
        rating = to
        ratedId = item.id
        t.waiting++
        Player.ask(owner, "rate", { id: item.id, rating: to }, r => {
            t.waiting--
            if (r && k > t.last) { t.last = k; t.kept = to } // the answers may come in another order
            if (!t.waiting && t === taps) rating = t.kept // the stars may show another song by now
            if (!r) w.notify(qsTr("İşlem başarısız"))
        })
    }
}
