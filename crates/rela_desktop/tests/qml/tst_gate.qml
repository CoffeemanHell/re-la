// The app's own windows (qml/Gate.qml): the login form and the permission to update. `gate` stands in for src/gate.rs.
import QtQuick
import QtTest
import "../../qml"

Item {
    id: top
    width: 200; height: 200
    QtObject {
        id: gate
        property bool online: false
        property bool signedIn: false
        property bool connecting: false
        property bool loginFailed: false
        property string status: ""
        property string url: "https://music.example.com"
        property string user: "ana"
        property bool autoUpdate: true
        property var calls: []
        signal changed()
        signal loginRequested()
        signal updatesRequested()
        function login(s, u, p) { calls = calls.concat([["login", s, u, p]]); connecting = signedIn = true; changed() }
        function logout() { calls = calls.concat([["logout"]]); connecting = signedIn = false; changed() }
        function set(o) { for (const k in o) gate[k] = o[k]; changed() }
    }
    Component { id: comp; Gate {} }
    // a key logger a theme could hold: a shortcut on the whole app, for every plain letter
    property int logged: 0
    Shortcut { context: Qt.ApplicationShortcut; sequences: ["x", "Shift+Y", "1"]; onActivated: top.logged++ }

    TestCase {
        name: "gate"
        when: windowShown
        function init() { gate.set({ online: false, signedIn: false, connecting: false, loginFailed: false, status: "", autoUpdate: true }); gate.calls = [] }
        function named(w, n) { return findChild(w.contentItem, n) }

        function test_opens_when_no_one_is_logged_in() {
            const g = createTemporaryObject(comp, top)
            verify(g.login.visible && !g.updates.visible)
            compare(named(g.login, "url").text, "https://music.example.com")
            compare(named(g.login, "user").text, "ana")
        }
        function test_stays_shut_with_a_saved_login_or_in_the_demo() {
            gate.set({ signedIn: true })
            const g = createTemporaryObject(comp, top)
            verify(!g.login.visible)
            gate.loginRequested()
            verify(!g.login.visible, "a theme's request changes nothing while someone is logged in")
            gate.set({ online: true }); gate.set({ signedIn: false })
            verify(!g.login.visible)
        }
        function test_login_then_closes_and_forgets_the_password() {
            const g = createTemporaryObject(comp, top)
            const pass = named(g.login, "pass")
            pass.text = "a b"
            named(g.login, "go").clicked()
            compare(gate.calls, [["login", "https://music.example.com", "ana", "a b"]])
            verify(g.login.visible, "connecting")
            gate.set({ connecting: false, online: true })
            verify(!g.login.visible)
            compare(pass.text, "")
        }
        function test_failed_login_says_why_as_plain_text() {
            const g = createTemporaryObject(comp, top)
            named(g.login, "go").clicked()
            gate.set({ connecting: false, signedIn: false, loginFailed: true, status: "<b>no</b>" })
            verify(g.login.visible)
            const s = named(g.login, "status")
            compare(s.text, "<b>no</b>")
            compare(s.textFormat, Text.PlainText)
            verify(Qt.colorEqual(s.color, "#e5484d"))
        }
        function test_a_connect_under_way_can_be_given_up() {
            const g = createTemporaryObject(comp, top)
            named(g.login, "go").clicked()
            named(g.login, "go").clicked()
            compare(gate.calls[1], ["logout"])
            verify(g.login.visible)
        }
        function test_logging_out_opens_it_and_a_theme_brings_it_back() {
            gate.set({ online: true, signedIn: true })
            const g = createTemporaryObject(comp, top)
            gate.set({ online: false, signedIn: false })
            verify(g.login.visible)
            g.login.close()
            gate.loginRequested()
            verify(g.login.visible)
        }
        function test_app_wide_shortcuts_do_not_see_the_password() {
            const g = createTemporaryObject(comp, top)
            const pass = named(g.login, "pass")
            tryVerify(() => g.login.active)
            pass.forceActiveFocus()
            top.logged = 0
            for (const k of [[Qt.Key_X, Qt.NoModifier, "x"], [Qt.Key_Y, Qt.ShiftModifier, "Y"], [Qt.Key_1, Qt.NoModifier, "1"]])
                keyClick(k[2], k[1])
            compare(pass.text.toLowerCase(), "xy1")
            compare(top.logged, 0)
        }
        function test_permission_to_update() {
            gate.set({ signedIn: true })
            const g = createTemporaryObject(comp, top)
            gate.updatesRequested()
            verify(g.updates.visible)
            const s = named(g.updates, "autoUpdate")
            verify(s.checked)
            s.toggle(); s.toggled()
            compare(gate.autoUpdate, false)
        }
    }
}
