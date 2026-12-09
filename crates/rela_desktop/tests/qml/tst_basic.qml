// The Basic theme (Default's pages, Qt's Basic style, colors from the user) against the fakes.
import QtQuick
import QtQuick.Controls
import QtTest
import "../../themes/basic"
import Rela
import shared

Item {
    ApplicationWindow {
        id: win
        width: 1200; height: 800; visible: true
        property var opened: null
        function go(page, args) { opened = [page, args] }
        function fmt(t) { return String(t) }
        function tag(s) { return "" }
        function up(s) { return (s || "").toUpperCase() }
        function notify(t) { notice = t }
        property string notice: ""
        property var asked: null    // [title, text, callback] of the last askName
        property var confirmed: null
        function askName(title, text, cb) { asked = [title, text, cb] }
        function confirm(text, cb) { confirmed = [text, cb] }
        property var menued: null      // [kind, item, opts] of the last menu()
        function menu(k, it, o) { menued = [k, it, o || {}] }
        property var infoed: null
        function info(id) { infoed = id }
        property var downloaded: null
        function download(it, k) { downloaded = [it, k] }

        Item { id: host; anchors.fill: parent }
    }
    Component { id: mainWindow; Main {} }
    Component { id: nowPlaying; NowPlayingPage {} }
    property var pages: ["HomePage", "AlbumsPage", "AlbumPage", "ArtistsPage", "ArtistPage", "GenresPage", "GenrePage",
                         "FavoritesPage", "PlaylistsPage", "PlaylistPage", "TracksPage", "RadioPage", "SearchPage", "NowPlayingPage"]

    TestCase {
        name: "basic"; when: win.visible
        property var page: null
        function init() { Player.reset(); Subwave.reset(); Sync.canControl = true; Sync.available = false; Sync.users = []; Sync.listeners = []; Sync.following = ""; win.opened = null; win.notice = "" }
        function cleanup() { if (page) page.destroy(); page = null }
        function make(comp, props) { page = createTemporaryObject(comp, host, props); page.width = host.width; page.height = host.height; if (page instanceof Item) waitForRendering(page); return page }
        function named(root, n) { return F.all(root, it => it.objectName === n)[0] || null }

        // ------------------------------------------------------------ skeleton
        function test_every_page_loads_data() { return pages.map(p => ({ tag: p, file: p })) }
        function test_every_page_loads(d) {
            const c = Qt.createComponent(Qt.resolvedUrl("../../themes/basic/" + d.file + ".qml"))
            compare(c.status, Component.Ready, c.errorString())
            const o = c.createObject(host, { args: { id: "x", name: "x", query: "x" } })
            verify(o !== null)
            o.destroy()
        }
        function test_window_uses_chosen_colors() {
            Player.options = { themeBg: "#f6efb0", themeAccent: "#ff8800" }
            const m = createTemporaryObject(mainWindow, null)
            compare(String(m.palette.window), "#f6efb0")
            verify(m.palette.windowText.hslLightness < 0.3, "dark text on a light background")
            verify(m.palette.highlight.hslHue > 0.05 && m.palette.highlight.hslHue < 0.12, "orange accent")
        }
        function test_default_colors() {
            const m = createTemporaryObject(mainWindow, null)
            compare(String(m.palette.window), "#111317")
        }
        function test_min_width() { compare(createTemporaryObject(mainWindow, null).minimumWidth, 1000) }
    }
}
