// Page state overlay: blinking "YÜKLENİYOR" while loading, "YÜKLENEMEDİ" with a retry pill after a failure.
import QtQuick
import QtQuick.Layouts
import Rela

Item {
    id: l
    property bool loading: false
    property bool failed: false
    signal retry()
    anchors.fill: parent
    visible: loading || failed
    // not at once: most answers are quicker than a sign that only flashes
    property bool late: false
    onLoadingChanged: late = false
    Timer { interval: 250; running: l.loading; onTriggered: l.late = true }
    Mono {
        anchors.centerIn: parent
        visible: l.loading && l.late
        text: qsTr("YÜKLENİYOR")
        color: App.theme.muted
        SequentialAnimation on opacity {
            running: l.loading && l.late; loops: Animation.Infinite
            NumberAnimation { to: 0.2; duration: 500 }
            NumberAnimation { to: 1; duration: 500 }
        }
    }
    ColumnLayout {
        anchors.centerIn: parent
        visible: l.failed && !l.loading
        spacing: 14
        Mono { Layout.alignment: Qt.AlignHCenter; text: qsTr("YÜKLENEMEDİ"); color: App.theme.accent }
        Pill { Layout.alignment: Qt.AlignHCenter; text: qsTr("TEKRAR DENE"); onClicked: l.retry() }
    }
}
