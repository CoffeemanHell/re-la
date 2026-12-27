// The settings window: categories on the left, the category's rows on the right. What is in it comes from
// shared/SettingsTable.qml; here is how each kind of row looks.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQml.Models
import shared
import Rela

Dialog {
    id: d
    property var w // the window
    property string cat: "Genel"
    function show(c) { cat = c || "Genel"; open() }
    function up(t) { return DjKnobs.upper(t) }

    // The row's name, its value (accent unless it is the default) and "back to default" once it is not.
    component ValueLine: RowLayout {
        id: vl
        required property var k
        readonly property bool changed: k.reset !== undefined && k.get() !== k.reset
        Layout.fillWidth: true
        spacing: 12
        Mono { text: d.up(vl.k.label); Layout.fillWidth: true }
        Mono { text: d.up(vl.k.text(vl.k.get())); color: vl.k.reset === undefined || vl.changed ? App.theme.accent : App.theme.muted }
        Pill { objectName: "reset_" + vl.k.key; visible: vl.changed; text: qsTr("VARSAYILAN"); onClicked: vl.k.set(vl.k.reset) }
    }
    component SwitchLine: SwitchRow {
        required property var modelData
        visible: modelData.shown(); enabled: modelData.on()
        label: d.up(modelData.label); hint: d.up(modelData.hint())
        checked: modelData.get(); danger: modelData.danger === true
        onToggled: on => modelData.set(on)
    }
    component SliderLine: ColumnLayout {
        id: sl
        required property var modelData
        readonly property int steps: (modelData.to - modelData.from) / modelData.step
        signal moved(real v)
        onMoved: v => modelData.set(v)
        objectName: modelData.name
        visible: modelData.shown(); enabled: modelData.on()
        Layout.fillWidth: true
        spacing: 6
        ValueLine { k: sl.modelData }
        DotBar {
            Layout.fillWidth: true
            dots: sl.steps + 1
            value: (sl.modelData.get() - sl.modelData.from) / (sl.modelData.to - sl.modelData.from)
            live: true; enabled: sl.enabled
            onPicked: v => sl.moved(sl.modelData.from + Math.round(v * sl.steps) * sl.modelData.step)
        }
        Hint { text: d.up(sl.modelData.hint()) }
    }
    component ChoicePills: Flow {
        id: cp
        required property var k
        Layout.fillWidth: true
        spacing: 8
        Repeater {
            model: cp.k.choices()
            Pill {
                required property var modelData
                readonly property var k: cp.k // its own: a pill can outlive the row for a moment when the page changes
                objectName: k.name + "_" + modelData.value
                width: Math.min(implicitWidth, parent ? parent.width : 0)
                text: modelData.name ? d.w.up(modelData.text) : d.up(modelData.text)
                on: k.get() === modelData.value
                onClicked: k.set(modelData.value)
            }
        }
    }
    component PresetLine: ColumnLayout {
        id: pl
        required property var modelData
        objectName: modelData.name
        visible: modelData.shown(); enabled: modelData.on()
        Layout.fillWidth: true
        spacing: 8
        ValueLine { k: pl.modelData }
        ChoicePills { k: pl.modelData }
        Hint { text: d.up(pl.modelData.hint()) }
    }
    component ChoiceLine: ColumnLayout {
        id: cl
        required property var modelData
        visible: modelData.shown(); enabled: modelData.on()
        Layout.fillWidth: true
        spacing: 16
        Mono { text: d.up(cl.modelData.label); color: App.theme.muted }
        ChoicePills { k: cl.modelData }
        Hint { text: d.up(cl.modelData.hint()) }
    }
    component ActionLine: RowLayout {
        id: al
        required property var modelData
        visible: modelData.shown()
        Layout.fillWidth: true
        spacing: 16
        Mono { visible: text !== ""; text: d.up(al.modelData.text()); Layout.fillWidth: true }
        Hint { text: d.up(al.modelData.hint()) }
        Pill { text: d.up(al.modelData.button); enabled: al.modelData.on(); onClicked: al.modelData.run(d) }
    }
    component InfoLine: Mono {
        required property var modelData
        objectName: modelData.name
        text: modelData.address ? modelData.text() : d.up(modelData.text())
        color: modelData.strong ? App.theme.fg : App.theme.muted
        Layout.fillWidth: true
        wrapMode: modelData.address ? Text.NoWrap : Text.Wrap
        elide: modelData.address ? Text.ElideMiddle : Text.ElideNone
    }
    component KeyLine: RowLayout {
        id: kl
        required property var modelData
        Layout.fillWidth: true
        spacing: 8
        ColumnLayout {
            Layout.fillWidth: true; spacing: 4
            Mono { text: d.up(kl.modelData.label); Layout.fillWidth: true }
            Hint { visible: text !== ""; text: d.up(cap.problem); color: App.theme.accent }
        }
        KeyCapture { id: cap; action: kl.modelData.key }
        Pill {
            objectName: "key_" + kl.modelData.key
            text: cap.on ? qsTr("TUŞLARA BAS…") : Shortcuts.label(kl.modelData.key)
            on: cap.on
            onClicked: cap.start()
        }
        Pill {
            objectName: "reset_" + kl.modelData.key
            text: qsTr("STANDART")
            enabled: !!Player.options[kl.modelData.key]
            onClicked: Player.setOption(kl.modelData.key, "")
        }
    }

    objectName: "settings"
    onAboutToShow: { Player.refreshAudioDevices() } // not opened: that waits for the style's opening animation
    anchors.centerIn: Overlay.overlay
    modal: true
    width: Math.min(960, d.w.width - 40); height: Math.min(680, d.w.height - 40)
    padding: 0
    background: Rectangle { color: App.theme.bg; border.width: 1; border.color: App.theme.line }
    Overlay.modal: Rectangle { color: "#cc000000" }
    contentItem: RowLayout {
        spacing: 0
        ColumnLayout {
            Layout.preferredWidth: 190; Layout.fillHeight: true
            Layout.margins: 24
            spacing: 8
            Dots { text: qsTr("AYARLAR"); font.pixelSize: 24; Layout.bottomMargin: 12 }
            Repeater {
                model: SettingsTable.pages
                Pill {
                    required property var modelData
                    objectName: "cat_" + modelData.key
                    Layout.leftMargin: modelData.sub ? 16 : 0
                    text: d.up(modelData.title)
                    on: d.cat === modelData.key
                    onClicked: d.cat = modelData.key
                }
            }
            Item { Layout.fillHeight: true }
        }
        Rectangle { Layout.fillHeight: true; implicitWidth: 1; color: App.theme.line }
        Flickable {
            id: settingsFlick
            Layout.fillWidth: true; Layout.fillHeight: true
            contentHeight: sc.implicitHeight + 64
            clip: true
            ScrollBar.vertical: Scroll {}
            ColumnLayout {
                id: sc
                x: 32; y: 24; width: settingsFlick.width - 64
                spacing: 16
                RowLayout {
                    Mono { text: d.up((SettingsTable.pages.find(p => p.key === d.cat) || {}).title); color: App.theme.muted; Layout.fillWidth: true }
                    Pill { text: "×"; onClicked: d.close() }
                }
                Repeater {
                    model: SettingsTable.rows(d.cat).filter(k => k.key !== "moodbar") // the dots have no colours of their own
                    delegate: DelegateChooser {
                        role: "kind"
                        DelegateChoice { roleValue: "switch"; delegate: SwitchLine {} }
                        DelegateChoice { roleValue: "slider"; delegate: SliderLine {} }
                        DelegateChoice { roleValue: "preset"; delegate: PresetLine {} }
                        DelegateChoice { roleValue: "choice"; delegate: ChoiceLine {} }
                        DelegateChoice { roleValue: "action"; delegate: ActionLine {} }
                        DelegateChoice { roleValue: "note"; delegate: Hint { required property var modelData; text: d.up(modelData.hint()) } }
                        DelegateChoice { roleValue: "info"; delegate: InfoLine {} }
                        DelegateChoice { roleValue: "title"; delegate: Dots { required property var modelData; text: d.up(modelData.label); font.pixelSize: 24 } }
                        DelegateChoice { roleValue: "key"; delegate: KeyLine {} }
                    }
                }
            }
        }
    }
}
