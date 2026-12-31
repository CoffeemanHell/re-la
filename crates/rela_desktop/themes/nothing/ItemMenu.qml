// Right-click menu for a song, album, artist or playlist (nothing style: mono, uppercase). Main.qml keeps one (win.menu); a page may own one too.
// Control actions follow Sync.canControl; writes (favorite, rating, playlists, share) are left to the server.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import shared
import Rela

Menu {
    id: m
    property string kind: "song"
    property var item: ({})
    property int queueIndex: -1  // a queue row: offers "KUYRUKTAN ÇIKAR"
    property var removeFn: null  // a playlist row: offers "PLAYLIST'TEN ÇIKAR"
    property var w               // the window (a Menu is a popup: no ApplicationWindow attached here)
    readonly property bool ctl: Sync.canControl && !Player.station.id
    readonly property bool isSong: kind === "song"
    palette.window: App.theme.surface; palette.base: App.theme.surface; palette.text: App.theme.fg; palette.windowText: App.theme.fg
    palette.light: App.theme.surface2; palette.mid: App.theme.line; palette.dark: App.theme.line; palette.highlight: App.theme.fg; palette.highlightedText: App.theme.bg
    font.family: App.theme.font; font.pixelSize: 11

    component Act: MenuItem { height: visible ? implicitHeight : 0 } // hidden items take no room
    component Sep: MenuSeparator { height: visible ? implicitHeight : 0 }

    readonly property ItemActions act: ItemActions { kind: m.kind; item: m.item; queueIndex: m.queueIndex; w: m.w; owner: m } // a property, not a child: children become menu items

    onAboutToShow: {
        for (let i = 0; i < count; i++) { // the rating submenu's own item: songs only
            const it = itemAt(i) as MenuItem
            if (it && it.subMenu === rate) { it.visible = isSong; it.height = isSong ? it.implicitHeight : 0 }
        }
    }

    Act { text: qsTr("ÇAL"); enabled: m.ctl; onTriggered: m.act.play(m.isSong ? "now" : "") }
    Act { text: qsTr("KARIŞTIR"); visible: m.kind === "album" || m.kind === "playlist"; enabled: m.ctl; onTriggered: m.act.play("shuffle") }
    Act { text: qsTr("SIRADAKİ YAP"); visible: m.isSong || m.kind === "album"; enabled: m.ctl; onTriggered: m.act.play("next") }
    Act { text: qsTr("SIRAYA EKLE"); visible: m.kind !== "artist"; enabled: m.ctl; onTriggered: m.act.play("end") }
    Act {
        text: qsTr("ŞARKI RADYOSU"); visible: m.isSong; enabled: m.ctl
        onTriggered: m.act.radio()
    }
    Act {
        text: qsTr("SANATÇI RADYOSU"); visible: m.kind === "artist"; enabled: m.ctl
        onTriggered: m.act.radio()
    }
    Sep { visible: m.kind !== "artist" }
    Act { text: qsTr("PLAYLIST'E EKLE…"); visible: m.isSong || m.kind === "album"; onTriggered: { m.plMenu.kind = m.kind; m.plMenu.item = m.act.ref; m.plMenu.popup() } }
    Act { text: qsTr("İNDİR…"); visible: m.kind !== "artist"; onTriggered: m.w.download(m.item, m.kind) }
    Act { text: qsTr("BİLGİLERİ GÖSTER…"); visible: m.isSong; onTriggered: m.w.info(m.item.id) }
    Act { text: qsTr("PAYLAŞ…"); visible: m.isSong || m.kind === "album"; onTriggered: m.act.share() }
    Sep { visible: m.kind !== "playlist" }
    Act {
        text: m.item && m.item.starred ? qsTr("FAVORİLERDEN ÇIKAR") : qsTr("FAVORİLERE EKLE")
        visible: m.kind !== "playlist"; onTriggered: m.act.star()
    }
    Act { text: qsTr("KUYRUKTAN ÇIKAR"); visible: m.isSong && m.queueIndex >= 0; enabled: m.ctl; onTriggered: m.act.dequeue() }
    Act { text: qsTr("PLAYLIST'TEN ÇIKAR"); visible: !!m.removeFn; onTriggered: m.removeFn() }
    Menu {
        id: rate
        title: qsTr("DERECELENDİRME")
        component Rate: MenuItem {
            property int n
            text: n ? "★".repeat(n) : qsTr("YOK")
            onTriggered: m.act.rate(n)
        }
        Rate { n: 0 }
        Rate { n: 1 }
        Rate { n: 2 }
        Rate { n: 3 }
        Rate { n: 4 }
        Rate { n: 5 }
    }

    property PlaylistMenu plMenu: PlaylistMenu { w: m.w } // a property, not a child: children become submenus

}
