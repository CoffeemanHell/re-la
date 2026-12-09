// Share link for a song or album (createShare), copied to the clipboard.
import QtQuick
import QtQuick.Controls.Basic
import "controls"
import shared
import Rela

Button {
    id: b
    property string itemId
    property string label: qsTr("Paylaş")
    readonly property var w: ApplicationWindow.window
    text: label
    flat: true
    icon.source: "icons/emblem-shared.svg"
    enabled: itemId !== ""
    onClicked: Player.set(b, "createShare", { id: itemId }, r => {
        const s = r && r.shares && r.shares.share
        const url = s && s.length ? s[0].url : ""
        if (!url) return w.notify(qsTr("İşlem başarısız"))
        Player.copy(url)
        w.notify(qsTr("Link kopyalandı"))
    })
}
