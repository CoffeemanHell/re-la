// Shell.qml (around the theme) against the fake App: which theme window it makes, and what happens when one fails.
import QtQuick
import QtTest
import "../../qml"
import Rela

Item {
    Component { id: shellComp; Shell {} }

    TestCase {
        name: "shell"
        function init() { Player.reset(); Player.theme = "default"; App.broken = []; App.loaded = []; App.during = null; App.kept = { w: 0, h: 0, max: false } }

        function test_broken_theme_falls_back_to_default() {
            Player.theme = "broken"; App.broken = ["broken"]
            ignoreWarning(/^Theme failed to load: .*no-such-theme.*: \S/) // a fixed marker for the zip's smoke test, then why
            const s = createTemporaryObject(shellComp, null)
            verify(s.win !== null) // the app keeps running
            compare(App.loaded, ["broken", "default"])
            verify(String(s.win.title).length > 0)
            compare(Player.called("setStatus").length, 1) // the failure is told
            verify(Player.called("setStatus")[0][1].indexOf("no-such-theme") >= 0)
            verify(/\(.+\)$/.test(Player.called("setStatus")[0][1])) // and why
            compare(Player.theme, "broken") // the saved choice is not changed
            s.win.destroy()
        }
        function test_failed_switch_keeps_the_window_and_its_theme() {
            const s = createTemporaryObject(shellComp, null)
            const first = s.win
            Player.theme = "broken"; App.broken = ["broken"]
            ignoreWarning(/^Theme failed to load: .*no-such-theme.*: \S/)
            s.load()
            compare(s.win, first) // the window stays
            compare(App.loaded, ["default", "broken", "default"]) // and App's tokens are its theme's again
            compare(Player.theme, "default") // as is the choice, so the picker shows what is open
            compare(Player.called("setStatus").length, 1) // the failure is told
            s.win.destroy()
        }
        function test_switch_made_during_setup_wins() {
            const s = createTemporaryObject(shellComp, null)
            App.during = () => { Player.theme = "default" } // the incoming theme asks for the outgoing one
            Player.theme = "nothing" // Shell loads it later, by itself
            tryVerify(() => App.loaded.length === 3, 2000, "loaded: " + App.loaded) // default, nothing, default again
            compare(s.shown, "default") // the later choice is the window that stays
            compare(Player.theme, "default")
            s.win.destroy()
        }
        function test_basic_theme_loads() {
            Player.theme = "basic"
            const s = createTemporaryObject(shellComp, null)
            verify(s.win !== null)
            compare(App.loaded, ["basic"])
            compare(Player.called("setStatus").length, 0)
            s.win.destroy()
        }
        function test_window_size_is_kept_data() { return ["default", "nothing", "basic"].map(t => ({ tag: t })) }
        function test_window_size_is_kept(row) {
            App.kept = { w: 1300, h: 800, max: false }; App.saves = 0
            Player.theme = row.tag
            const s = createTemporaryObject(shellComp, null)
            compare([s.win.width, s.win.height], [1300, 800])
            wait(600)
            compare(App.saves, 0) // opening it is no change
            s.win.width = 1310; s.win.width = 1320; s.win.height = 810
            tryCompare(App, "saves", 1)
            compare(App.kept, { w: 1320, h: 810, max: false })
            s.win.width = 1330 // and the theme changes at once
            s.win.destroy()
            tryCompare(App, "saves", 2)
            compare(App.kept.w, 1330)
        }
        function test_switch_theme_and_back() {
            const s = createTemporaryObject(shellComp, null)
            const first = s.win
            verify(first !== null)
            s.load(); compare(App.loaded, ["default", "default"])
            Player.theme = "nothing"; s.load()
            verify(s.win !== null && s.win !== first)
            Player.theme = "default"; s.load()
            verify(s.win !== null)
            compare(App.loaded, ["default", "default", "nothing", "default"])
            s.win.destroy()
        }
    }
}
