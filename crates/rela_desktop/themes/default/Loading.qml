// Page state overlay: a spinner while loading, "Yüklenemedi" with a retry button after a failure.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: l
    property bool loading: false
    property bool failed: false
    signal retry()
    anchors.fill: parent
    visible: loading || failed
    // not at once: most answers are quicker than a spinner that only flashes
    property bool late: false
    onLoadingChanged: late = false
    Timer { interval: 250; running: l.loading; onTriggered: l.late = true }
    BusyIndicator { anchors.centerIn: parent; running: visible; visible: l.loading && l.late }
    ColumnLayout {
        anchors.centerIn: parent
        visible: l.failed && !l.loading
        Plain { Layout.alignment: Qt.AlignHCenter; text: qsTr("Yüklenemedi"); color: palette.placeholderText }
        Button { Layout.alignment: Qt.AlignHCenter; text: qsTr("Tekrar dene"); icon.name: "view-refresh"; onClicked: l.retry() }
    }
}
