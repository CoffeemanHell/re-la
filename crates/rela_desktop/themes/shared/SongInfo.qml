// "Bilgileri göster…": one song's tags and file details as { key, label, value } rows, those it has.
// The data only: each theme's InfoDialog draws the rows (a copy button on the "path" row).
import QtQuick
import Rela

QtObject {
    id: info
    property var owner // the dialog: a reply after it is gone is dropped
    property var rows: []
    property bool failed: false

    property int asked: 0 // the latest load: an older reply that comes in after it is dropped
    function load(id) {
        rows = []
        failed = false
        const n = ++asked
        Player.ask(owner, "songInfo", { id: id }, r => {
            if (n !== asked) return
            if (r) rows = r.map(x => ({ key: x.key, label: labels[x.key], value: shown(x.key, x.value) }))
            else failed = true
        })
    }
    readonly property var labels: ({
        title: qsTr("Parça Adı"), album: qsTr("Albüm"), artists: qsTr("Sanatçılar"), albumArtists: qsTr("Albüm sanatçıları"),
        composers: qsTr("Besteciler"), genres: qsTr("Türler"), duration: qsTr("Süre"), comment: qsTr("Yorum"), year: qsTr("Yıl"),
        track: qsTr("Parça numarası"), disc: qsTr("Disk numarası"), path: qsTr("Dosya yolu"), contentType: qsTr("İçerik türü"),
        suffix: qsTr("Dosya tipi"), bitRate: qsTr("Bit hızı"), samplingRate: qsTr("Örnekleme"), bitDepth: qsTr("Bit derinliği"),
        channels: qsTr("Kanallar"), size: qsTr("Boyut"), playCount: qsTr("Çalma sayısı"), created: qsTr("Eklenme"),
        replayGain: qsTr("ReplayGain")
    })
    function clock(t) { t = Math.floor(t); return Math.floor(t / 60) + ":" + String(t % 60).padStart(2, "0") }
    function shown(key, v) {
        switch (key) {
        case "duration": return clock(v)
        case "bitRate": return qsTr("%1 kbps").arg(v)
        case "samplingRate": return qsTr("%1 kHz").arg(v / 1000)
        case "bitDepth": return qsTr("%1 bit").arg(v)
        case "size": return Util.dataSize(v)
        case "created": return new Date(v).toLocaleDateString(Qt.locale(), Locale.ShortFormat)
        case "replayGain": return v.album === null ? qsTr("parça %1 dB").arg(v.track) : qsTr("parça %1 dB, albüm %2 dB").arg(v.track).arg(v.album)
        }
        return String(v)
    }
}
