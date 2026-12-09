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
    Component { id: coverRate; CoverRate { item: ({ id: "s1", title: "T", userRating: 0 }) } }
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
        // ------------------------------------------------------------ appearance settings
        function look() {
            const m = createTemporaryObject(mainWindow, null)
            m.openSettings("Görünüm")
            tryVerify(() => m.settingsDialog.opened)
            return m
        }
        function lastOption(k) { const c = Player.called("setOption").filter(x => x[1] === k); return c.length ? c[c.length - 1][2] : undefined }
        function test_look_category_listed() {
            const m = look()
            tryVerify(() => named(m.settingsDialog.contentItem, "cat_Görünüm") !== null) // the list builds its rows later
        }
        function test_swatch_sets_bg() {
            const m = look()
            const sw = named(m.settingsDialog.contentItem, "bgSwatch_#15110e")
            verify(sw !== null)
            mouseClick(sw)
            compare(lastOption("themeBg"), "#15110e")
        }
        function test_color_dialog_sets_accent() {
            const m = look()
            mouseClick(named(m.settingsDialog.contentItem, "accentPick"))
            const dlg = m.settingsDialog.colorDialog
            tryVerify(() => dlg.visible)
            dlg.selectedColor = "#ff8800"
            dlg.accept()
            compare(lastOption("themeAccent"), "#ff8800")
        }
        function test_from_cover_switch() {
            const m = look()
            const row = named(m.settingsDialog.contentItem, "fromCover")
            mouseClick(F.all(row, it => it.checkable === true)[0])
            compare(lastOption("accentFromCover"), true)
        }
        function test_look_defaults() {
            Player.options = { themeBg: "#f4f1ea", themeAccent: "#ff0000", accentFromCover: true }
            const m = look()
            mouseClick(named(m.settingsDialog.contentItem, "lookDefaults"))
            compare(lastOption("themeBg"), "#111317")
            compare(lastOption("themeAccent"), "#4fd1c5")
            compare(lastOption("accentFromCover"), false)
        }
        // ------------------------------------------------------------ the cover's color
        function test_cover_tint_reads_only_when_on() {
            Player.current = { id: "s1", title: "T", coverArt: "c1" }
            const m = createTemporaryObject(mainWindow, null)
            compare(String(m.coverTint.source), "")
            Player.setOption("accentFromCover", true)
            compare(String(m.coverTint.source), "image://cover/c1")
            Player.current = { id: "s2", title: "U" } // no cover: no source, the user's accent stays
            compare(String(m.coverTint.source), "")
        }
        // ------------------------------------------------------------ heart and stars on the cover
        function test_stars_hidden_until_hover() {
            const r = make(coverRate, {})
            r.width = r.implicitWidth; r.height = r.implicitHeight; waitForRendering(r)
            const stars = named(r, "coverStars"), heart = named(r, "coverHeart")
            mouseMove(host, host.width - 1, host.height - 1) // the pointer may still sit where the last test left it
            tryVerify(() => !stars.enabled && stars.opacity === 0)
            verify(!stars.enabled && stars.opacity === 0, "enabled " + stars.enabled + " opacity " + stars.opacity)
            mouseMove(heart, heart.width / 2, heart.height / 2)
            tryVerify(() => stars.enabled && stars.opacity === 1)
            mouseMove(host, 1, 1)
            tryVerify(() => !stars.enabled && stars.opacity === 0)
        }
        function test_star_click_rates() {
            const r = make(coverRate, {})
            r.width = r.implicitWidth; r.height = r.implicitHeight; waitForRendering(r)
            mouseMove(named(r, "coverHeart"), 5, 5)
            const st = named(r, "star4")
            tryVerify(() => named(r, "coverStars").opacity === 1)
            mouseClick(st)
            const c = Player.called("set", "setRating")
            compare(c.length, 1)
            compare(c[0][2].rating, 4)
        }
    }
}
