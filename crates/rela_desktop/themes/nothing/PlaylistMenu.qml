// "Playlist'e ekle": the user's own playlists (loaded when opened) and "Yeni playlist…" on top.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import Rela

Menu {
    id: m
    property string kind: "song" // what is added: a song or an album, by itself
    property var item: ({})
    property var w             // the window (Menu is a popup: no ApplicationWindow attached here)
    property var lists: null
    function done(r, what) { w.notify(r ? what : qsTr("İşlem başarısız")) }
    palette.window: App.theme.surface; palette.base: App.theme.surface; palette.text: App.theme.fg; palette.windowText: App.theme.fg
    palette.light: App.theme.surface2; palette.mid: App.theme.line; palette.dark: App.theme.line; palette.highlight: App.theme.fg; palette.highlightedText: App.theme.bg
    font.family: App.theme.font; font.pixelSize: 11
    onAboutToShow: {
        lists = null
        Player.ask(m, "playlists", {}, r => lists = (r || []).filter(p => p.mine))
    }
    MenuItem {
        text: qsTr("YENİ PLAYLIST…")
        onTriggered: m.w.askName(qsTr("Yeni playlist"), "", name => Player.ask(m, "playlistNew", { name: name, kind: m.kind, item: m.item }, r => m.done(r, qsTr("Playlist oluşturuldu: %1").arg(name))))
    }
    MenuSeparator {}
    MenuItem { text: qsTr("YÜKLENİYOR…"); enabled: false; visible: m.lists === null; height: visible ? implicitHeight : 0 }
    Instantiator {
        model: m.lists || []
        delegate: MenuItem {
            required property var modelData
            text: (modelData.name || "").toUpperCase()
            onTriggered: Player.ask(m, "playlistAdd", { id: modelData.id, kind: m.kind, item: m.item }, r => m.done(r, qsTr("%1 listesine eklendi").arg(modelData.name)))
        }
        onObjectAdded: (i, o) => m.insertItem(i + 3, o)
        onObjectRemoved: (i, o) => m.removeItem(o)
    }
}
