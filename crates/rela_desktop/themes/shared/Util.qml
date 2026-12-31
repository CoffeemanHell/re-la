// Small helpers every theme needs, done by the Rust core.
pragma Singleton
import QtQuick
import Rela

QtObject {
    id: util
    // The name to give icon.name. Plain theme names everywhere: the Windows build ships the Breeze icon theme.
    function icon(name) { return name }
    // Tool tips as plain text (they carry song names: never markup). The text item is the tip's content item, or its
    // first child under the KDE style (org.kde.desktop wraps the Label in an Item).
    function plainTips(tip) {
        const c = tip && tip.contentItem
        const t = c && (c.textFormat !== undefined ? c : c.children[0])
        if (t && t.textFormat !== undefined) t.textFormat = Text.PlainText
    }
    readonly property var cacheSizes: [0, 1, 2, 5, 10, 20, 50] // song cache limits in GB; 0: off
    function length(d) { return d >= 3600 ? qsTr("%1 sa %2 dk").arg(Math.floor(d / 3600)).arg(Math.floor(d % 3600 / 60)) : qsTr("%1 dk").arg(Math.round(d / 60)) }
    function dataSize(bytes) { return Qt.locale().formattedDataSize(bytes, 1, Locale.DataSizeTraditionalFormat) }
    // The output devices to pick from, as {name, description}.
    function outputs() { return [{ name: "auto", description: qsTr("Sistem varsayılanı") }].concat(Player.audioDevices) }
    // A copy of the songs in random order.
    function shuffled(songs) { return JSON.parse(Player.shuffledJson(JSON.stringify(songs))) }
    // The queue as a new playlist, by a name asked for. owner: the page or panel asking, w: the window.
    function saveQueue(owner, w) {
        w.askName(qsTr("Kuyruğu playlist olarak kaydet"), "", name => Player.ask(owner, "playlistNew", { name: name, kind: "queue" },
            r => w.notify(r ? qsTr("Playlist oluşturuldu: %1").arg(name) : qsTr("İşlem başarısız"))))
    }
    // Adds an open page's songs to the end of the queue.
    function queue(songs, w) { Player.add(songs, 2); added(qsTr("Sıraya eklendi"), w) }
    // Says that songs were added, but not over the reason why they were not (a full queue), which the window has just shown.
    function added(text, w) { if (Date.now() - _refusedAt > 500) w.notify(text) }
    property real _refusedAt: 0
    readonly property Connections _refusals: Connections { target: Player; function onRefused() { util._refusedAt = Date.now() } }
    // Empties what comes after the playing song; the message can bring it back.
    function clearUpcoming(w) {
        const gone = Array.from(Player.queue).slice(Player.index + 1)
        Player.clearUpcoming()
        w.notify(qsTr("Sıradakiler temizlendi"), qsTr("Geri al"), () => Player.add(gone, 2))
    }
    // The playing song's place, s seconds on; a station has none.
    function seekBy(s) {
        if (Sync.canControl && !Player.station.id && Player.duration > 0) Player.seek(Math.max(0, Math.min(Player.duration - 1, Player.position + s)))
    }
    function volumeBy(n) { Player.volume = Math.max(0, Math.min(100, Player.volume + n)) }
    property real loud: 100 // the volume before it was muted
    function mute() { if (Player.volume > 0) { loud = Player.volume; Player.volume = 0 } else Player.volume = loud }
    // File name a download is saved under. kind: song (original file), album / playlist (zip).
    function fileName(item, kind) { return Player.downloadNameJson(JSON.stringify(item), kind) }
}
