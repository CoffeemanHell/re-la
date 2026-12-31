// What can be done with a song, album, artist or playlist: play it, share it, make it a favorite.
// A theme's menu (or a page's buttons) calls these; no drawing here.
import QtQuick
import Rela

QtObject {
    property string kind: "song"
    property var item: ({})
    property var w     // the window: notify()
    property var owner // the menu or page asking: a reply after it is gone is dropped
    property int queueIndex: -1 // the song's row in the queue, when that is where it was picked

    function fail(r) { if (!r) w.notify(qsTr("İşlem başarısız")); return !r }
    // what the core needs of it: a song goes along whole (it is what plays), of the others the id and the name
    readonly property var ref: kind === "song" ? item : { id: item.id, name: item.name }
    function ask(what, args) { Player.ask(owner, what, args, r => fail(r)) }
    // Plays what is behind the item (an artist: all albums, by year). how: "" in place of the queue, "shuffle" the same
    // in random order; "now", "next" and "end" into the queue.
    function play(how) {
        const i = row()
        // a song picked in the queue is there already: it plays, or moves if it is still to come
        if (i >= 0 && how === "now") return Player.jump(i)
        if (i > Player.index && (how === "next" || how === "end")) return Player.move(i, how === "next" ? Player.index + 1 : Player.queueLength - 1)
        Player.ask(owner, "play", { kind: kind, item: ref, how: how }, r => {
            if (fail(r)) return
            if (how === "next") Util.added(qsTr("Sıradaki olarak eklendi"), w)
            else if (how === "end") Util.added(qsTr("Sıraya eklendi"), w)
        })
    }
    // the song's row now: -1 when the queue has changed under the open menu and another song is there
    function row() { return queueIndex >= 0 && queueIndex < Player.queueLength && Player.queue[queueIndex].id === item.id ? queueIndex : -1 }
    function dequeue() { const i = row(); if (i >= 0) Player.remove(i) }
    function playAll(shuffle) { play(shuffle ? "shuffle" : "") }
    // Songs like this one (after it), or like this artist's.
    function radio() { ask("play", { kind: kind === "song" ? "songRadio" : "artistRadio", item: ref }) }
    function rate(n) { ask("rate", { id: item.id, rating: n }) }
    function share() {
        Player.ask(owner, "share", { id: item.id }, r => {
            if (fail(r)) return
            Player.copy(r.url)
            w.notify(qsTr("Link kopyalandı"))
        })
    }
    function star() {
        const on = !!item.starred
        Player.ask(owner, "star", { kind: kind, id: item.id, on: !on }, r => { if (!fail(r)) w.notify(on ? qsTr("Favorilerden çıkarıldı") : qsTr("Favorilere eklendi")) })
    }
}
