// The window's size and whether it is maximized, kept between runs. Bind the window's width, height and visibility to
// w, h and max, and set ready once it is drawn, so the size it starts with is not saved over the kept one. Wayland
// gives windows no position, so none is kept.
import QtQuick
import Rela

QtObject {
    id: size
    required property Window window
    readonly property var _kept: App.savedWindow()
    property int w: _kept.w > 0 ? _kept.w : 1200 // bindings: the window has them before it is made
    property int h: _kept.w > 0 ? _kept.h : 760
    property bool max: _kept.max
    property bool ready: false
    onWChanged: if (ready) _wait.restart()
    onHChanged: if (ready) _wait.restart()
    onMaxChanged: if (ready) _wait.restart()

    function save() {
        if (!_wait.running) return
        _wait.stop()
        App.saveWindow(w, h, max)
    }
    property Timer _wait: Timer { interval: 500; onTriggered: App.saveWindow(size.w, size.h, size.max) } // one write for a whole drag
    property Connections _window: Connections {
        target: size.window
        enabled: size.ready
        function onWidthChanged() { if (size.window.visibility === Window.Windowed) size.w = size.window.width }
        function onHeightChanged() { if (size.window.visibility === Window.Windowed) size.h = size.window.height }
        function onVisibilityChanged() {
            const v = size.window.visibility
            if (v === Window.Windowed || v === Window.Maximized) size.max = v === Window.Maximized
        }
    }
    property Connections _app: Connections { target: Qt.application; function onAboutToQuit() { size.save() } }
    Component.onDestruction: save() // the theme changes
}
