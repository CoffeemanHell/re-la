// Basic's own settings page: its two colors, the system's in their place, or the accent from the cover.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import "controls"
import QtQuick.Layouts
import QtQuick.Dialogs
import Rela

ColumnLayout {
    id: look
    property var w // the window
    Layout.fillWidth: true
    spacing: 10
    objectName: "lookPage"

    // a color setting: the presets as dots, and a button for any color
    component ColorRow: RowLayout {
        id: cr
        required property string label
        required property string key
        required property color current
        required property var presets
        required property string prefix // object names: <prefix>Pick, <prefix>Swatch_<hex>
        Layout.fillWidth: true
        spacing: 8
        Plain { text: cr.label; Layout.fillWidth: true }
        Repeater {
            model: cr.presets
            delegate: AbstractButton {
                id: dot
                required property string modelData
                readonly property bool on: String(cr.current) === modelData
                objectName: cr.prefix + "Swatch_" + modelData
                implicitWidth: 26; implicitHeight: 26
                background: Rectangle {
                    radius: width / 2; color: dot.modelData
                    border.width: dot.on ? 2 : 1; border.color: dot.on ? dot.palette.highlight : dot.palette.mid
                }
                ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: modelData
                onClicked: Player.setOption(cr.key, modelData)
            }
        }
        Button { objectName: cr.prefix + "Pick"; text: qsTr("Seç…"); enabled: cr.enabled; onClicked: look.pickColor(cr.key, cr.current) }
    }
    property alias colorDialog: colorDlg
    function pickColor(key, c) { colorDlg.key = key; colorDlg.selectedColor = c; colorDlg.open() }
    ColorDialog {
        id: colorDlg
        property string key
        onAccepted: Player.setOption(key, String(selectedColor))
    }

    Hint {
        Layout.fillWidth: true
        text: qsTr("Zemin ve vurgu rengini seç. Yazı, yüzey ve çizgi renkleri bunlardan hesaplanır ve her seçimde okunur kalır.")
    }
    SwitchRow {
        objectName: "systemColors"
        label: qsTr("Sistem renklerini kullan")
        hint: qsTr("Zemin ve vurgu sistem temasından gelir; sistem teması değişince uygulama da değişir.")
        checked: Player.options.systemColors === true
        onToggled: on => Player.setOption("systemColors", on)
    }
    ColorRow {
        enabled: Player.options.systemColors !== true
        label: qsTr("Zemin"); key: "themeBg"; prefix: "bg"
        current: look.w.colors.window
        presets: ["#111317", "#15110e", "#1a1020", "#0f1a14", "#f4f1ea"]
    }
    ColorRow {
        enabled: Player.options.systemColors !== true
        label: qsTr("Vurgu"); key: "themeAccent"; prefix: "accent"
        current: Player.options.themeAccent || look.w.colors.defaultAccent
        presets: ["#4fd1c5", "#f0a04b", "#e0607e", "#7aa2ff", "#9bd35a"]
    }
    SwitchRow {
        objectName: "fromCover"
        label: qsTr("Vurguyu kapaktan al")
        hint: qsTr("Vurgu rengi çalan şarkının kapağından gelir. Kapak yoksa seçtiğin vurgu kullanılır.")
        enabled: Player.options.systemColors !== true
        checked: Player.options.accentFromCover === true
        onToggled: on => Player.setOption("accentFromCover", on)
    }
    RowLayout {
        Hint { text: qsTr("Renkleri ilk hâline getirir."); Layout.fillWidth: true }
        Button {
            objectName: "lookDefaults"
            text: qsTr("Varsayılana dön"); icon.source: "icons/edit-undo.svg"
            onClicked: {
                Player.setOption("themeBg", String(look.w.colors.defaultBg))
                Player.setOption("themeAccent", String(look.w.colors.defaultAccent))
                Player.setOption("accentFromCover", false)
                Player.setOption("systemColors", false)
            }
        }
    }
}
