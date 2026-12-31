// The settings window: categories on the left, the category's rows on the right. What is in it comes from
// shared/SettingsTable.qml; here is how each kind of row looks.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQml.Models
import shared
import Rela

Dialog {
    id: d
    property var w // the window
    property string cat: "Genel"
    function show(c) { cat = c || "Genel"; open() }
    // a theme's own pages, after the first: here their entries, and as children what they show (while `cat` is theirs)
    property var ownPages: []
    default property alias own: ownRows.data
    readonly property var pages: SettingsTable.pages.slice(0, 1).concat(ownPages, SettingsTable.pages.slice(1))

    // The row's name, its value (accent unless it is the default) and "back to default" once it is not.
    component ValueLine: RowLayout {
        id: vl
        required property var k
        readonly property bool changed: k.reset !== undefined && k.get() !== k.reset
        Layout.fillWidth: true
        Plain { text: vl.k.label; Layout.fillWidth: true }
        Plain {
            text: vl.k.text(vl.k.get())
            color: !vl.enabled ? palette.windowText // as faint as the label, not fainter
                 : vl.k.reset === undefined || vl.changed ? palette.highlight : palette.placeholderText
            font.weight: Font.DemiBold
            font.features: { "tnum": 1 }
        }
        ToolButton {
            objectName: "reset_" + vl.k.key
            visible: vl.changed
            text: "↺" // a glyph: some icon themes have no edit-undo
            ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: qsTr("Varsayılana dön")
            onClicked: vl.k.set(vl.k.reset)
        }
    }
    component SwitchLine: SwitchRow {
        required property var modelData
        visible: modelData.shown(); enabled: modelData.on()
        label: modelData.label; hint: modelData.hint()
        checked: modelData.get()
        onToggled: on => modelData.set(on)
    }
    component SliderLine: ColumnLayout {
        id: sl
        required property var modelData
        signal moved(real v)
        onMoved: v => modelData.set(Math.round(v))
        objectName: modelData.name
        visible: modelData.shown(); enabled: modelData.on()
        Layout.fillWidth: true
        spacing: 2
        ValueLine { k: sl.modelData }
        Slider {
            Layout.fillWidth: true
            from: sl.modelData.from; to: sl.modelData.to; stepSize: sl.modelData.step; snapMode: Slider.SnapAlways
            value: sl.modelData.get()
            onMoved: sl.moved(value)
        }
        Hint { text: sl.modelData.hint() }
    }
    component PresetLine: ColumnLayout {
        id: pl
        required property var modelData
        objectName: modelData.name
        visible: modelData.shown(); enabled: modelData.on()
        Layout.fillWidth: true
        spacing: 4
        ValueLine { k: pl.modelData }
        Flow {
            Layout.fillWidth: true
            spacing: 6
            ButtonGroup { id: group; exclusive: true }
            Repeater {
                model: pl.modelData.choices()
                Button {
                    required property var modelData
                    text: modelData.text
                    checkable: true
                    checked: pl.modelData.get() === modelData.value
                    ButtonGroup.group: group
                    onClicked: pl.modelData.set(modelData.value)
                }
            }
        }
        Hint { text: pl.modelData.hint() }
    }
    component ChoiceLine: RowLayout {
        id: cl
        required property var modelData
        readonly property var choices: modelData.choices()
        visible: modelData.shown(); enabled: modelData.on()
        Layout.fillWidth: true
        ColumnLayout {
            Layout.fillWidth: true; spacing: 2
            Plain { text: cl.modelData.label }
            Hint { text: cl.modelData.hint() }
        }
        ComboBox {
            objectName: cl.modelData.name + "Box"
            Layout.preferredWidth: cl.modelData.wide ? 300 : implicitWidth
            model: cl.choices.map(c => c.text)
            currentIndex: cl.choices.findIndex(c => c.value === cl.modelData.get())
            displayText: currentIndex < 0 ? cl.modelData.missing || "" : cl.choices[currentIndex].text
            onActivated: i => cl.modelData.set(cl.choices[i].value)
        }
    }
    component ActionLine: RowLayout {
        id: al
        required property var modelData
        readonly property string about: modelData.text()
        visible: modelData.shown()
        Layout.fillWidth: true
        Plain { visible: text !== ""; text: al.about; Layout.fillWidth: true }
        Hint { text: al.modelData.hint() }
        Button { text: al.modelData.button; icon.name: Util.icon(al.modelData.icon); enabled: al.modelData.on(); onClicked: al.modelData.run(d) }
    }
    component InfoLine: Hint {
        required property var modelData
        objectName: modelData.name
        text: modelData.text()
        color: modelData.strong ? palette.windowText : palette.placeholderText
        wrapMode: modelData.address ? Text.NoWrap : Text.Wrap
        elide: modelData.address ? Text.ElideMiddle : Text.ElideNone
    }
    component KeyLine: RowLayout {
        id: kl
        required property var modelData
        Layout.fillWidth: true
        ColumnLayout {
            Layout.fillWidth: true; spacing: 2
            Plain { text: kl.modelData.label; Layout.fillWidth: true }
            Hint { visible: text !== ""; text: cap.problem; color: "#e5484d" }
        }
        KeyCapture { id: cap; action: kl.modelData.key }
        Button {
            objectName: "key_" + kl.modelData.key
            Layout.preferredWidth: 160
            text: cap.on ? qsTr("Tuşlara bas…") : Shortcuts.label(kl.modelData.key)
            highlighted: cap.on
            onClicked: cap.start()
        }
        ToolButton {
            objectName: "reset_" + kl.modelData.key
            icon.name: Util.icon("edit-undo")
            enabled: !!Player.options[kl.modelData.key]
            onClicked: Player.setOption(kl.modelData.key, "")
            ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: qsTr("Standart")
        }
    }

    objectName: "settings"
    onAboutToShow: { Player.refreshAudioDevices() } // not opened: that waits for the style's opening animation
    anchors.centerIn: Overlay.overlay
    modal: true
    width: Math.min(960, d.w.width - 40); height: Math.min(680, d.w.height - 40)
    padding: 0
    contentItem: RowLayout {
        spacing: 0
        ListView {
            Layout.preferredWidth: 190; Layout.fillHeight: true; interactive: contentHeight > height; acceptedButtons: Qt.NoButton
            Layout.topMargin: 16
            model: d.pages
            delegate: ItemDelegate {
                required property var modelData
                objectName: "cat_" + modelData.key
                width: ListView.view.width
                text: modelData.title
                icon.name: Util.icon(modelData.icon)
                leftPadding: modelData.sub ? 40 : 12
                spacing: 6 // Breeze's own; Fluent has none here
                highlighted: d.cat === modelData.key
                onClicked: d.cat = modelData.key
            }
        }
        ToolSeparator { orientation: Qt.Vertical; Layout.fillHeight: true }
        Flickable {
            id: settingsFlick
            Layout.fillWidth: true; Layout.fillHeight: true
            contentHeight: sc.implicitHeight + 48
            clip: true
            ScrollBar.vertical: Scroll { gutter: false }
            ColumnLayout {
                id: sc
                x: 24; y: 16; width: settingsFlick.width - 48
                spacing: 10
                RowLayout {
                    PageTitle { text: (d.pages.find(p => p.key === d.cat) || { title: "" }).title; Layout.fillWidth: true }
                    ToolButton { icon.name: "window-close"; display: AbstractButton.IconOnly; text: qsTr("Kapat"); onClicked: d.close(); ToolTip.visible: hovered; ToolTip.text: text; ToolTip.delay: 500 }
                }
                ColumnLayout {
                    id: ownRows
                    visible: d.ownPages.some(p => p.key === d.cat)
                    Layout.fillWidth: true
                }
                Repeater {
                    model: SettingsTable.rows(d.cat)
                    delegate: DelegateChooser {
                        role: "kind"
                        DelegateChoice { roleValue: "switch"; delegate: SwitchLine {} }
                        DelegateChoice { roleValue: "slider"; delegate: SliderLine {} }
                        DelegateChoice { roleValue: "preset"; delegate: PresetLine {} }
                        DelegateChoice { roleValue: "choice"; delegate: ChoiceLine {} }
                        DelegateChoice { roleValue: "action"; delegate: ActionLine {} }
                        DelegateChoice { roleValue: "note"; delegate: Hint { required property var modelData; text: modelData.hint() } }
                        DelegateChoice { roleValue: "info"; delegate: InfoLine {} }
                        DelegateChoice { roleValue: "title"; delegate: Plain { required property var modelData; text: modelData.label; font.weight: Font.DemiBold } }
                        DelegateChoice { roleValue: "key"; delegate: KeyLine {} }
                    }
                }
            }
        }
    }
}
