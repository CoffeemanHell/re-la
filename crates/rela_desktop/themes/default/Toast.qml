// A short message over the page, just above the player bar; `action` is the one thing that can be done about it.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Pane {
    id: t
    objectName: "toast"
    property string text
    property string action
    property var run: null
    function show(text, action, run) {
        t.text = text
        t.action = action || ""
        t.run = run || null
        shown = true
        gone.interval = t.action ? 7000 : 3000 // time to read it and to reach the button
        gone.restart()
    }
    function act() { const f = run; run = null; shown = false; if (f) f() } // once: the button is there while it fades
    property bool shown: false
    Timer { id: gone; running: false; onTriggered: hov.hovered ? restart() : t.shown = false }
    HoverHandler { id: hov }

    anchors.horizontalCenter: parent.horizontalCenter
    anchors.bottom: parent.bottom; anchors.bottomMargin: 16
    z: 10
    padding: 6; leftPadding: 16; rightPadding: t.action ? 6 : 16
    opacity: shown ? 1 : 0
    visible: opacity > 0
    Behavior on opacity { NumberAnimation { duration: 140 } }
    transform: Translate { y: t.shown ? 0 : 8; Behavior on y { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } } }
    background: Rectangle { radius: 10; color: t.palette.alternateBase; border.width: 1; border.color: t.palette.mid }
    contentItem: RowLayout {
        spacing: 8
        Plain { Layout.maximumWidth: 480; Layout.preferredHeight: 32; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; text: t.text; Accessible.role: Accessible.AlertMessage; Accessible.name: text }
        Button { objectName: "toastAction"; visible: t.action !== ""; flat: true; text: t.action; font.weight: Font.DemiBold; palette.buttonText: t.palette.highlight; palette.windowText: t.palette.highlight; onClicked: t.act() }
    }
}
