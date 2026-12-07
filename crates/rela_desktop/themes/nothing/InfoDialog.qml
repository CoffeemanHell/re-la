// "Bilgileri göster…": one song's tags and file details (getSong) as label / value rows; empty fields are left out.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import shared
import Rela

Dialog {
    id: d
    title: qsTr("PARÇA BİLGİSİ")
    padding: 24
    background: Rectangle { color: App.theme.surface; border.width: 1; border.color: App.theme.line }
    header: Mono { text: d.title; padding: 24; bottomPadding: 0; color: App.theme.muted }
    footer: Item { implicitHeight: 54; Pill { anchors.right: parent.right; anchors.rightMargin: 24; anchors.verticalCenter: parent.verticalCenter; text: qsTr("KAPAT"); onClicked: d.close() } }
    anchors.centerIn: Overlay.overlay
    modal: true
    width: Math.min(720, Overlay.overlay ? Overlay.overlay.width - 40 : 720)
    height: Math.min(600, Overlay.overlay ? Overlay.overlay.height - 40 : 600)
    function show(id) { open(); info.load(id) }
    SongInfo { id: info; owner: d }

    contentItem: Flickable {
        clip: true
        contentHeight: list.implicitHeight
        ScrollBar.vertical: Scroll {}
        ColumnLayout {
            id: list
            objectName: "infoRows"
            width: d.availableWidth - 16

            spacing: 10
            Mono { visible: info.failed; text: qsTr("YÜKLENEMEDİ"); color: App.theme.muted }
            Repeater {
                model: info.rows
                RowLayout {
                    required property var modelData
                    id: r
                    Layout.fillWidth: true
                    spacing: 16
                    Mono { Layout.preferredWidth: 150; horizontalAlignment: Text.AlignRight; text: r.modelData.label.toLocaleUpperCase(Qt.locale(Qt.uiLanguage)); color: App.theme.muted }
                    Mono { Layout.fillWidth: true; text: r.modelData.value; wrapMode: Text.WrapAnywhere; elide: Text.ElideNone }
                    Pill { visible: r.modelData.key === "path"; text: qsTr("KOPYALA"); onClicked: Player.copy(r.modelData.value) }
                }
            }
        }
    }
}
