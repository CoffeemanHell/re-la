// A short message over the page, just above the player bar; `action` is the one thing that can be done about it.
import QtQuick
import QtQuick.Layouts
import shared
import Rela

Rectangle {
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
    width: row.implicitWidth + (t.action ? 28 : 40); height: 42; radius: height / 2
    color: App.theme.surface; border.width: 1; border.color: App.theme.fg
    opacity: shown ? 1 : 0
    visible: opacity > 0
    Behavior on opacity { NumberAnimation { duration: 140 } }
    RowLayout {
        id: row
        anchors.verticalCenter: parent.verticalCenter
        x: 20
        spacing: 16
        Mono { Layout.maximumWidth: 480; text: DjKnobs.upper(t.text); Accessible.role: Accessible.AlertMessage; Accessible.name: t.text }
        Pill { objectName: "toastAction"; visible: t.action !== ""; text: DjKnobs.upper(t.action); on: true; onClicked: t.act() }
    }
}
