// "Bilgileri göster…": one song's tags and file details (getSong) as label / value rows; empty fields are left out.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import "controls"
import QtQuick.Layouts
import shared
import Rela

Dialog {
    id: d
    title: qsTr("Parça Bilgisi")
    anchors.centerIn: Overlay.overlay
    modal: true
    width: Math.min(720, Overlay.overlay ? Overlay.overlay.width - 40 : 720)
    height: Math.min(600, Overlay.overlay ? Overlay.overlay.height - 40 : 600)
    standardButtons: Dialog.Close
    function show(id) { open(); info.load(id) }
    SongInfo { id: info; owner: d }

    contentItem: Flickable {
        clip: true
        contentHeight: list.implicitHeight
        ScrollBar.vertical: ScrollBar {}
        ColumnLayout {
            id: list
            objectName: "infoRows"
            width: d.availableWidth - 16

            spacing: 10
            Plain { visible: info.failed; text: qsTr("Yüklenemedi"); color: palette.placeholderText }
            Repeater {
                model: info.rows
                RowLayout {
                    required property var modelData
                    id: r
                    Layout.fillWidth: true
                    spacing: 16
                    ToolButton {
                        Layout.preferredWidth: 28; Layout.preferredHeight: 28
                        opacity: r.modelData.key === "path" ? 1 : 0
                        enabled: opacity > 0
                        icon.source: "icons/edit-copy.svg"
                        ToolTip.visible: hovered; ToolTip.text: qsTr("Kopyala"); ToolTip.delay: 500
                        onClicked: Player.copy(r.modelData.value)
                    }
                    Plain {
                        Layout.preferredWidth: 150
                        horizontalAlignment: Text.AlignRight
                        text: r.modelData.label; font.weight: Font.DemiBold
                    }
                    Plain { Layout.fillWidth: true; text: r.modelData.value; wrapMode: Text.WrapAnywhere }
                }
            }
        }
    }
}
