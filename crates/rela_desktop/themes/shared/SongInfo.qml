// "Bilgileri göster…": one song's tags and file details (getSong) as { key, label, value } rows; empty fields are left out.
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
        Player.get(owner, "getSong", { id: id }, r => { if (n === asked) r ? rows = build(r.song) : failed = true })
    }
    function names(list) { return (list || []).map(a => a.name).filter(n => n).join(", ") }
    function clock(t) { t = Math.floor(t || 0); return Math.floor(t / 60) + ":" + String(t % 60).padStart(2, "0") }
    function build(s) {
        const composers = (s.contributors || []).filter(c => c.role === "composer").map(c => c.artist && c.artist.name)
        const gain = s.replayGain || {}
        const all = [
            ["title", qsTr("Parça Adı"), s.title],
            ["album", qsTr("Albüm"), s.album],
            ["artists", qsTr("Sanatçılar"), names(s.artists) || s.artist],
            ["albumArtists", qsTr("Albüm sanatçıları"), names(s.albumArtists) || s.displayAlbumArtist],
            ["composers", qsTr("Besteciler"), s.displayComposer || composers.join(", ") || s.composer],
            ["genres", qsTr("Türler"), names(s.genres) || s.genre],
            ["duration", qsTr("Süre"), s.duration ? clock(s.duration) : ""],
            ["comment", qsTr("Yorum"), s.comment],
            ["year", qsTr("Yıl"), s.year],
            ["track", qsTr("Parça numarası"), s.track],
            ["disc", qsTr("Disk numarası"), s.discNumber],
            ["path", qsTr("Dosya yolu"), s.path],
            ["contentType", qsTr("İçerik türü"), s.contentType],
            ["suffix", qsTr("Dosya tipi"), s.suffix],
            ["bitRate", qsTr("Bit hızı"), s.bitRate ? qsTr("%1 kbps").arg(s.bitRate) : ""],
            ["samplingRate", qsTr("Örnekleme"), s.samplingRate ? qsTr("%1 kHz").arg(s.samplingRate / 1000) : ""],
            ["bitDepth", qsTr("Bit derinliği"), s.bitDepth ? qsTr("%1 bit").arg(s.bitDepth) : ""],
            ["channels", qsTr("Kanallar"), s.channelCount],
            ["size", qsTr("Boyut"), s.size ? Qt.locale().formattedDataSize(s.size, 1, Locale.DataSizeTraditionalFormat) : ""],
            ["playCount", qsTr("Çalma sayısı"), s.playCount],
            ["created", qsTr("Eklenme"), s.created ? new Date(s.created).toLocaleDateString(Qt.locale(), Locale.ShortFormat) : ""],
            ["replayGain", qsTr("ReplayGain"), gain.trackGain === undefined ? ""
                : gain.albumGain === undefined ? qsTr("parça %1 dB").arg(gain.trackGain) : qsTr("parça %1 dB, albüm %2 dB").arg(gain.trackGain).arg(gain.albumGain)],
        ]
        return all.filter(r => r[2] !== undefined && r[2] !== null && String(r[2]) !== "" && String(r[2]) !== "0")
                  .map(r => ({ key: r[0], label: r[1], value: String(r[2]) }))
    }
}
