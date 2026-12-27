// The app's own windows, in a QML engine no theme runs in (src/gate.rs): the login form, so a password never passes
// through a theme's code, and the permission to update. They have the system's look, whatever the theme.
// `gate` is src/gate.rs's object. A theme can set the status line, so it is shown as plain text.
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

QtObject {
    id: root
    readonly property bool needed: !gate.signedIn && !gate.online // --demo is online without a login

    function open(w) {
        w.show()
        w.raise()
        w.requestActivate()
    }
    onNeededChanged: if (needed) open(login) // logged out, or a login that failed
    Component.onCompleted: if (needed) open(login)

    property Connections requests: Connections {
        target: gate
        function onLoginRequested() { if (root.needed || login.visible) root.open(login) }
        function onUpdatesRequested() { root.open(updates) }
        function onChanged() { if (gate.online) login.close() }
    }

    property ApplicationWindow login: ApplicationWindow {
        id: login
        objectName: "login"
        title: qsTr("re-la: giriş")
        width: 420; height: form.implicitHeight + 48
        minimumWidth: 320; minimumHeight: form.implicitHeight + 48
        onVisibleChanged: if (!visible) pass.clear()

        ColumnLayout {
            id: form
            anchors { fill: parent; margins: 24 }
            spacing: 12
            Label { text: "re-la"; font.pointSize: Qt.application.font.pointSize * 2; font.weight: Font.Bold }
            Label { text: qsTr("Navidrome hesabınla gir. Bu pencere re-la'nın kendisinindir, temalar buraya yazdığını göremez."); wrapMode: Text.WordWrap; Layout.fillWidth: true }
            TextField { id: url; objectName: "url"; enabled: !gate.connecting; Layout.fillWidth: true; placeholderText: qsTr("Sunucu (https://muzik.ornek.com)"); text: gate.url; focus: text === "" }
            TextField { id: user; objectName: "user"; enabled: !gate.connecting; Layout.fillWidth: true; placeholderText: qsTr("Kullanıcı adı"); text: gate.user }
            TextField { id: pass; objectName: "pass"; enabled: !gate.connecting; Layout.fillWidth: true; placeholderText: qsTr("Şifre"); echoMode: TextInput.Password; focus: url.text !== ""; onAccepted: go.clicked() }
            Button {
                id: go
                objectName: "go"
                Layout.fillWidth: true
                highlighted: !gate.connecting
                text: gate.connecting ? qsTr("Vazgeç") : qsTr("Bağlan") // a hanging connect can be abandoned
                onClicked: gate.connecting ? gate.logout() : gate.login(url.text, user.text, pass.text)
            }
            Label {
                objectName: "status"
                textFormat: Text.PlainText
                text: gate.status
                color: gate.loginFailed ? "#e5484d" : palette.windowText
                wrapMode: Text.WordWrap; Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter
            }
        }
    }

    property ApplicationWindow updates: ApplicationWindow {
        id: updates
        objectName: "updates"
        title: qsTr("re-la: otomatik güncelleme")
        width: 420; height: permission.implicitHeight + 48
        minimumWidth: 320; minimumHeight: permission.implicitHeight + 48

        ColumnLayout {
            id: permission
            anchors { fill: parent; margins: 24 }
            spacing: 12
            Switch {
                objectName: "autoUpdate"
                text: qsTr("Otomatik güncelleme")
                checked: gate.autoUpdate
                onToggled: gate.autoUpdate = checked
            }
            Label { text: qsTr("Yeni sürüm GitHub'dan iner, re-la yeniden açılınca başlar. Bu izni yalnız bu pencere değiştirir, temalar değiştiremez."); wrapMode: Text.WordWrap; Layout.fillWidth: true }
            Button { text: qsTr("Kapat"); Layout.alignment: Qt.AlignRight; onClicked: updates.close() }
        }
    }
}
