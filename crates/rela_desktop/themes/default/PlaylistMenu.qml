// "Playlist'e ekle": the user's own playlists (loaded when opened) and "Yeni playlist…" on top.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import Rela

Menu {
    id: m
    property string kind: "song" // what is added: a song or an album, by itself
    property var item: ({})
    property var w             // the window (Menu is a popup: no ApplicationWindow attached here)
    property var lists: null
    function done(r, what) { w.notify(r ? what : qsTr("İşlem başarısız")) }
    onAboutToShow: {
        lists = null
        Player.ask(m, "playlists", {}, r => lists = (r || []).filter(p => p.mine))
    }
    MenuItem {
        text: qsTr("Yeni playlist…")
        icon.name: "list-add"
        onTriggered: m.w.askName(qsTr("Yeni playlist"), "", name => Player.ask(m, "playlistNew", { name: name, kind: m.kind, item: m.item }, r => m.done(r, qsTr("Playlist oluşturuldu: %1").arg(name))))
    }
    MenuSeparator {}
    MenuItem { text: qsTr("Yükleniyor…"); enabled: false; visible: m.lists === null; height: visible ? implicitHeight : 0 }
    Instantiator {
        model: m.lists || []
        delegate: MenuItem {
            required property var modelData
            text: modelData.name
            onTriggered: Player.ask(m, "playlistAdd", { id: modelData.id, kind: m.kind, item: m.item }, r => m.done(r, qsTr("%1 listesine eklendi").arg(modelData.name)))
        }
        onObjectAdded: (i, o) => m.insertItem(i + 3, o)
        onObjectRemoved: (i, o) => m.removeItem(o)
    }
}
