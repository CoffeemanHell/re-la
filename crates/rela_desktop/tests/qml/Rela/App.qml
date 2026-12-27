// Stands in for App in QML tests: `theme` is the nothing theme's tokens over the defaults, read from the theme folders
// (run with QML_XHR_ALLOW_FILE_READ=1, see docs/development.md).
pragma Singleton
import QtQuick

QtObject {
    function read(file) {
        const x = new XMLHttpRequest()
        x.open("GET", Qt.resolvedUrl("../../../themes/" + file), false)
        x.send()
        return JSON.parse(x.responseText)
    }
    property var theme: Object.assign(read("default/theme.json"), read("nothing/theme.json"))
    property var themeNames: ["default", "nothing"]
    property var themeTitles: ({ default: "Default", nothing: "Nothing" })
    property bool trayAvailable: false
    property string buildDate: "01.02.2026"
    property string version: ""
    property bool updatesItself: false
    // Shell.qml: a theme's Main.qml by folder; "broken" (and anything in `broken`) gives a file that does not exist
    property var broken: []
    property var loaded: []
    property var during: null // run inside load, before Shell has its new window: as a theme setting Player.theme in its setup
    function load(name) {
        loaded = loaded.concat([name])
        if (during) { const f = during; during = null; f(name) }
        return Qt.resolvedUrl("../../../themes/" + (broken.indexOf(name) >= 0 ? "no-such-theme" : name) + "/Main.qml")
    }
    function addCoverProvider() {}
    property var opened: [] // the app's own windows a theme asked for
    function openLogin() { opened = opened.concat(["login"]) }
    function openUpdates() { opened = opened.concat(["updates"]) }

    // Main.qml's Settings (window size) need an app identity; the test command keeps them in a scratch config dir
    Component.onCompleted: {
        Qt.application.organization = "re-la-test"
        Qt.application.name = "qml_test"
    }
}
