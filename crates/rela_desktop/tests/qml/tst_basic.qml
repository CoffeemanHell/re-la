// The Basic theme (Default's pages, Qt's Basic style, colors from the user) against the fakes.
import QtQuick
import QtQuick.Controls.Basic
import QtTest
import "../../themes/basic"
import "../../themes/basic/controls" as BC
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
    SystemPalette { id: sys }
    Component { id: nowPlaying; NowPlayingPage {} }
    Component { id: albumPage; AlbumPage {} }
    Component { id: artistPage; ArtistPage {} }
    Component { id: homePage; HomePage {} }
    Component { id: link; Link { text: "Gone" } }
    Component { id: songInfo; SongInfo {} }
    Component { id: bcButton; BC.Button { text: "Go" } }
    Component { id: bcFlat; BC.Button { text: "Go"; flat: true } }
    Component { id: bcDelegate; BC.ItemDelegate { text: "Row"; width: 200 } }
    Component { id: bcSwitch; BC.Switch {} }
    Component { id: bcSlider; BC.Slider {} }
    Component { id: bcMenuItem; BC.MenuItem { text: "Item"; width: 200 } }
    ThemeColors { id: tc }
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
        function test_waveform_keeps_the_sliders_handle() {
            Player.current = { id: "1", title: "Song", duration: 200 }
            Player.duration = 200; Player.position = 50
            const m = createTemporaryObject(mainWindow, null)
            const seek = F.all(m.footer, it => it instanceof Slider && it.to === 200)[0]
            const look = () => [seek.handle.visible, seek.opacity, seek.handle.x, seek.handle.y, seek.handle.width, seek.handle.height, String(seek.handle.color)].join()
            tryVerify(() => seek.value === 50 && seek.background.visible)
            const plain = look()
            Player.waveform = [0.2, 0.9, 0.5, 0.7]; Player.waveformRms = [0.1, 0.5, 0.3, 0.4]
            tryVerify(() => !seek.background.visible)
            compare(look(), plain)
            const wave = F.all(m.footer, it => it.levels !== undefined)[0]
            verify(Math.abs(wave.x + wave.cut - seek.handle.x - seek.handle.width / 2) <= 1) // the played part ends under it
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
            const dlg = named(m.settingsDialog.contentItem, "lookPage").colorDialog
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
            const c = Player.called("ask", "rate")
            compare(c.length, 1)
            compare(c[0][2].rating, 4)
        }
        // ------------------------------------------------------------ the queue at the right edge
        function shell(w) {
            const m = createTemporaryObject(mainWindow, null, { width: w || 1400, height: 800 })
            m.show(); tryVerify(() => m.visible); waitForRendering(m.contentItem)
            mouseMove(m.contentItem, 10, 300) // away from the edge
            return m
        }
        function edge(m) { return named(m.contentItem, "queueEdge") }
        function hoverEdge(m) { const e = edge(m); mouseMove(e, e.width / 2, e.height / 2) }
        function test_queue_hidden_at_start() {
            const m = shell()
            verify(!m.queueOpen)
            compare(m.queueSpace, 0)
        }
        function test_queue_edge_opens_after_delay() {
            const m = shell()
            hoverEdge(m)
            verify(!m.queueOpen)
            tryVerify(() => m.queueOpen, 500)
        }
        function test_queue_leaving_closes() {
            const m = shell()
            hoverEdge(m)
            tryVerify(() => m.queueOpen, 500)
            mouseMove(m.contentItem, 10, 300)
            tryVerify(() => !m.queueOpen, 1000)
        }
        function test_queue_pin_keeps_open_and_saves() {
            const m = shell()
            hoverEdge(m)
            tryVerify(() => m.queueOpen, 500)
            const panel = named(m.contentItem, "queuePanel")
            tryVerify(() => panel.x === m.contentItem.width - panel.width) // slid in: the pin is where it will stay
            mouseClick(named(m.contentItem, "queuePin"))
            compare(lastOption("queuePinned"), true)
            mouseMove(m.contentItem, 10, 300)
            wait(500)
            verify(m.queueOpen)
        }
        function test_queue_pinned_at_start() {
            Player.options = { queuePinned: true }
            const m = shell()
            verify(m.queueOpen)
            compare(m.queueSpace, 320)
        }
        function test_queue_hover_covers_browse_pages() {
            const m = shell()
            m.go("genres")
            hoverEdge(m)
            tryVerify(() => m.queueOpen, 500)
            compare(m.queueSpace, 0)
            m.go("nowplaying")
            compare(m.queueSpace, 320)
        }
        function test_queue_not_under_popup() {
            const m = shell()
            m.openSettings("Genel")
            tryVerify(() => m.settingsDialog.opened)
            hoverEdge(m)
            wait(400)
            verify(!m.queueOpen)
        }
        function test_queue_empty_text() {
            Player.options = { queuePinned: true }
            const m = shell()
            const panel = named(m.contentItem, "queuePanel")
            verify(F.text(panel, "Kuyruk boş.\nAlbümlerden ya da aramadan şarkı ekle; Radyo açıksa gerisi kendiliğinden gelir."))
            verify(!named(panel, "queueSave").visible && !named(panel, "queueClear").visible)
        }
        function test_queue_lists_songs() {
            Player.options = { queuePinned: true }
            Player.queue = [{ id: "a", title: "One" }, { id: "b", title: "Two" }]
            Player.index = 0
            const m = shell()
            const panel = named(m.contentItem, "queuePanel")
            tryVerify(() => F.text(panel, "Two"))
            verify(named(panel, "queueSave").visible && named(panel, "queueClear").visible)
        }
        function test_queue_rows_leave_the_quality_out() {
            Player.options = { queuePinned: true }
            Player.queue = [{ id: "a", title: "One", duration: 214, suffix: "flac", bitDepth: 24, samplingRate: 96000 }]
            Player.index = 0
            const m = shell()
            const panel = named(m.contentItem, "queuePanel")
            tryVerify(() => F.text(panel, "3:34"))
            verify(!F.text(panel, "FLAC 24/96"))
        }
        function test_queue_hidden_when_not_usable() {
            Player.options = { queuePinned: true }
            Player.online = false
            const m = shell()
            verify(!m.queueOpen)
            verify(!named(m.contentItem, "queuePanel").visible)
        }
        // ------------------------------------------------------------ Now Playing: the cover and the lyrics
        function live() {
            Player.station = { id: "1", name: "SUB/WAVE" }
            Subwave.active = true
            Subwave.now = { id: "abc", title: "The News", artist: "Dead Confederate", album: "W", dj: "wave", show: "", listeners: 1, upcoming: [] }
        }
        function visibleTabs(root) { return F.all(root, it => it instanceof TabButton && it.visible).map(b => b.text) }
        function lyricsOf(root) { return F.all(root, it => it.objectName === "npLyrics" && it.visible)[0] || null }
        function test_np_no_queue_tab() {
            Player.current = { id: "s1", title: "T", coverArt: "c1" }
            Player.queue = [{ id: "s1", title: "T" }]; Player.index = 0
            make(nowPlaying, { args: {} })
            compare(visibleTabs(page), [])
            verify(lyricsOf(page) !== null)
            verify(!F.all(page, it => it instanceof ListView && it.visible && it.count === 1 && it.objectName !== "lyricsList").length, "no queue list")
        }
        function test_np_live_tabs() {
            live()
            make(nowPlaying, { args: {} })
            tryVerify(() => visibleTabs(page).length === 2)
            compare(visibleTabs(page), ["Sözler", "İstek"])
        }
        function test_np_cover_rate_present() {
            Player.current = { id: "s1", title: "T", coverArt: "c1" }
            make(nowPlaying, { args: {} })
            const heart = F.all(page, it => it.objectName === "coverHeart" && it.visible)[0]
            verify(heart)
            const cover = named(page, "cover")
            const c = cover.mapToItem(null, cover.width, cover.height), h = heart.mapToItem(null, heart.width, heart.height)
            verify(h.x <= c.x && h.x > c.x - 40 && h.y <= c.y && h.y > c.y - 40, "on the cover's lower right")
        }
        function test_np_lyrics_narrow_when_queue_open() {
            Player.current = { id: "s1", title: "T", coverArt: "c1" }
            const m = shell(1400)
            m.go("nowplaying")
            tryVerify(() => lyricsOf(m.contentItem) !== null)
            const ly = lyricsOf(m.contentItem)
            waitForRendering(m.contentItem)
            const before = ly.width
            Player.setOption("queuePinned", true)
            tryVerify(() => Math.abs(before - ly.width - 320) < 8, 2000, "lyrics " + before + " -> " + ly.width)
            wait(200) // the layout has settled: the cover column kept its width, the lyrics gave up the queue's
            verify(Math.abs(before - ly.width - 320) < 8, "lyrics " + before + " -> " + ly.width)
        }
        // ------------------------------------------------------------ the playing song on the left; the page bar
        function nowPanel(m) { return named(m.contentItem, "nowPanel") }
        function test_panel_on_browse_pages_data() { return [{ tag: "genres", page: "genres" }, { tag: "artists", page: "artists" }, { tag: "home", page: "home" }] }
        function test_panel_on_browse_pages(d) {
            Player.current = { id: "s1", title: "Tango", artist: "The Stranglers", coverArt: "c1" }
            const m = shell(1400)
            m.go(d.page)
            const p = nowPanel(m)
            tryVerify(() => p.visible)
            compare(p.width, Math.round(Math.min(380, Math.max(280, 1400 * 0.26))))
            verify(F.text(p, "Tango") && F.text(p, "The Stranglers"))
        }
        function test_no_panel_on_now_playing() {
            const m = shell()
            m.go("nowplaying")
            verify(!nowPanel(m).visible)
        }
        function test_panel_cover_opens_now_playing() {
            Player.current = { id: "s1", title: "Tango", coverArt: "c1" }
            const m = shell()
            m.go("genres")
            const c = named(m.contentItem, "nowPanelCover")
            tryVerify(() => c.visible && c.width > 0)
            mouseClick(c, c.width / 4, c.height / 4)
            compare(m.page, "nowplaying")
        }
        function test_panel_nothing_playing() {
            const m = shell()
            m.go("genres")
            verify(F.text(nowPanel(m), "Çalan bir şey yok"))
        }
        function test_station_in_panel() {
            live()
            const m = shell()
            m.go("genres")
            tryVerify(() => F.text(nowPanel(m), "The News") && F.text(nowPanel(m), "Dead Confederate"))
        }
        function test_nav_icon_only() {
            const m = shell(1800)
            const navs = F.all(named(m.header, "nav"), it => it instanceof ToolButton)
            verify(navs.length >= 8)
            for (const b of navs) compare(b.display, AbstractButton.IconOnly)
        }
        function test_queue_unpin_stays_until_leave() {
            Player.options = { queuePinned: true }
            const m = shell()
            const panel = named(m.contentItem, "queuePanel")
            tryVerify(() => panel.x === m.contentItem.width - panel.width)
            const pin = named(m.contentItem, "queuePin")
            mouseMove(pin, pin.width / 2, pin.height / 2)
            tryVerify(() => panel.pointerIn)
            mouseClick(pin)
            compare(lastOption("queuePinned"), false)
            wait(500)
            verify(m.queueOpen, "the pointer is still on it")
            mouseMove(m.contentItem, 10, 300)
            tryVerify(() => !m.queueOpen, 1000)
        }
        function test_queue_station_drops_hover() {
            const m = shell()
            hoverEdge(m)
            tryVerify(() => m.queueOpen, 500)
            live() // a SUB/WAVE station: the panel goes
            verify(!m.queueOpen)
            mouseMove(m.contentItem, 10, 300)
            Player.station = {}; Subwave.active = false
            wait(500)
            verify(!m.queueOpen, "no pointer at the edge: it stays shut")
        }
        // ------------------------------------------------------------ the system's colors
        function test_system_colors_follow_the_system() {
            Player.options = { systemColors: true, themeBg: "#f4f1ea", themeAccent: "#ff0000" }
            const m = createTemporaryObject(mainWindow, null)
            compare(String(m.colors.window), String(sys.window))
            const want = m.colors.contrast(sys.highlight, m.colors.window) >= 3 ? String(sys.highlight) : ""
            if (want) compare(String(m.colors.acc), want)
        }
        function test_system_colors_switch() {
            const m = look()
            const row = named(m.settingsDialog.contentItem, "systemColors")
            mouseClick(F.all(row, it => it.checkable === true)[0])
            compare(lastOption("systemColors"), true)
            Player.options = { systemColors: true }
            verify(!named(m.settingsDialog.contentItem, "bgPick").enabled)
            verify(!named(m.settingsDialog.contentItem, "accentPick").enabled)
        }
        function test_defaults_turn_system_colors_off() {
            Player.options = { systemColors: true }
            const m = look()
            mouseClick(named(m.settingsDialog.contentItem, "lookDefaults"))
            compare(lastOption("systemColors"), false)
        }
        // ------------------------------------------------------------ keyboard focus shows on every control
        // keyboard focus needs an active window that has drawn the item; the first focus after that can be lost
        function focusable(it) {
            win.requestActivate()
            tryVerify(() => win.active, 5000, "active")
            waitForRendering(it)
        }
        function test_controls_show_focus_data() {
            return [{ tag: "button", comp: bcButton, part: "background" }, { tag: "flat", comp: bcFlat, part: "background" },
                    { tag: "delegate", comp: bcDelegate, part: "background" }, { tag: "switch", comp: bcSwitch, part: "indicator" },
                    { tag: "slider", comp: bcSlider, part: "handle" }]
        }
        function test_controls_show_focus(d) {
            const c = createTemporaryObject(d.comp, host)
            focusable(c)
            const before = c[d.part].visible ? c[d.part].border.width : 0
            // the window may hand focus back as it turns active: ask again until it holds
            tryVerify(() => { if (!c.activeFocus) c.forceActiveFocus(Qt.TabFocusReason); return c.visualFocus }, 5000, "visualFocus " + c.activeFocus + " " + c.focusReason + " " + win.activeFocusItem)
            verify(c[d.part].visible && c[d.part].border.width > before, d.tag + " border " + c[d.part].border.width)
        }
        function test_menu_item_highlight_readable_data() {
            const rows = [{ tag: "basic style" }]
            for (const bg of ["#757575", "#808080", "#6a6a6a", "#111317", "#f4f1ea"]) {
                const p = Qt.createQmlObject('import shared; ThemeColors {}', host)
                p.bg = bg
                rows.push({ tag: bg, window: String(p.window), fg: String(p.fg) })
                p.destroy()
            }
            return rows
        }
        function test_menu_item_highlight_readable(d) {
            const m = createTemporaryObject(bcMenuItem, host)
            if (d.window) { m.palette.window = d.window; m.palette.windowText = d.fg }
            m.highlighted = true
            const b = m.background.color, w = m.palette.window
            const under = Qt.rgba(w.r + (b.r - w.r) * b.a, w.g + (b.g - w.g) * b.a, w.b + (b.b - w.b) * b.a, 1)
            verify(tc.contrast(m.contentItem.color, under) >= 4.5, "contrast " + tc.contrast(m.contentItem.color, under))
        }
        // ------------------------------------------------------------ links take the keyboard too
        function test_link_keyboard() {
            const l = createTemporaryObject(link, host)
            focusable(l)
            let n = 0
            l.activated.connect(() => n++)
            verify(l.activeFocusOnTab, "tab")
            tryVerify(() => { if (!l.activeFocus) l.forceActiveFocus(Qt.TabFocusReason); return l.activeFocus })
            keyClick(Qt.Key_Return)
            keyClick(Qt.Key_Space)
            compare(n, 2)
            verify(l.font.underline, "focus shows")
            l.active = false
            verify(!l.activeFocusOnTab, "inactive tab")
        }
        // ------------------------------------------------------------ system colors win over the cover
        function test_system_colors_suppress_cover() {
            Player.options = { systemColors: true, accentFromCover: true }
            const m = look()
            verify(!m.colors.fromCover)
            const sw = named(m.settingsDialog.contentItem, "fromCover")
            tryVerify(() => sw !== null)
            verify(!sw.enabled, "cover switch off while the system colors rule")
            compare(Player.options.accentFromCover, true) // kept for later
        }
        // ------------------------------------------------------------ narrow artist page, big home cards
        function test_artist_actions_fit_a_narrow_page() {
            Player.replies = { artist: { artist: { id: "ar1", name: "The Stranglers" }, albums: [] } }
            page = createTemporaryObject(artistPage, host, { args: { id: "ar1" }, width: 392, height: 600 })
            tryVerify(() => F.all(page, it => it.objectName === "artistActions").length === 1)
            const row = F.all(page, it => it.objectName === "artistActions")[0]
            waitForRendering(page)
            const kids = row.children.filter(k => k.visible && k.width > 0)
            compare(kids.length, 4) // heart, play, radio, more
            for (const k of kids) {
                const p = k.mapToItem(page, 0, 0)
                verify(p.x >= 0 && p.x + k.width <= page.width, (k.text || k.objectName) + " at " + p.x + "+" + k.width)
            }
        }
        function test_home_strip_fits_big_cards() {
            Player.options = { gridSize: 240 }
            Player.replies = { albums: { items: [{ id: "al1", name: "A", artist: "B" }], more: false } }
            page = make(homePage, {})
            const lists = () => F.all(page, it => it instanceof ListView && it.orientation === ListView.Horizontal)
            tryVerify(() => lists().length > 0 && lists()[0].count > 0)
            const l = lists()[0], card = l.itemAtIndex(0)
            tryVerify(() => l.height > 0) // laid out
            verify(card.y + card.height <= l.height, "strip " + l.height + " card " + card.y + "+" + card.height)
        }
        // ------------------------------------------------------------ a station without SUB/WAVE shows no song lyrics
        function test_np_no_song_lyrics_on_station() {
            Player.current = { id: "s1", title: "Queued" }
            Player.station = { id: "st1", name: "Radio" }
            page = make(nowPlaying, {})
            const ly = named(page, "npLyrics")
            verify(!ly.visible && !ly.active)
        }
        // ------------------------------------------------------------ song info: the last asked song wins
        function test_song_info_late_reply_dropped() {
            const i = createTemporaryObject(songInfo, host, { owner: host })
            Player.hold = true
            Player.replies = {}
            i.load("a") // will fail, and late
            Player.replies = { songInfo: [{ key: "title", value: "B" }] }
            i.load("b")
            const h = Player.held; Player.held = []; Player.hold = false
            h.reverse().forEach(f => f())
            compare(i.rows.find(r => r.key === "title").value, "B")
            verify(!i.failed)
        }
        // ------------------------------------------------------------ about: the version (App.version from #32; empty until then)
        function test_about_shows_the_version() {
            App.version = "0.0.17-alpha"
            const m = createTemporaryObject(mainWindow, null)
            m.openSettings("Hakkında")
            tryVerify(() => F.text(m.settingsDialog.contentItem, "Sürüm: 0.0.17-alpha"))
            App.version = "" // a local build
            tryVerify(() => F.text(m.settingsDialog.contentItem, "Sürüm: geliştirme"))
        }
        // ------------------------------------------------------------ narrow pages (1000 px, queue pinned: 392 px)
        function test_album_actions_fit_a_narrow_page() {
            Player.replies = { album: { album: { id: "al1", name: "La Folie", artist: "The Stranglers" }, genres: [], multiDisc: false, songs: [{ id: "a", title: "A" }, { id: "b", title: "B" }] } }
            page = createTemporaryObject(albumPage, host, { args: { id: "al1" }, width: 392, height: 600 })
            tryVerify(() => F.all(page, it => it.objectName === "albumActions").length === 1)
            const row = F.all(page, it => it.objectName === "albumActions")[0]
            waitForRendering(page)
            const kids = row.children.filter(k => k.visible && k.width > 0)
            compare(kids.length, 6) // play, shuffle, queue, playlist, heart, more
            for (const k of kids) {
                const p = k.mapToItem(page, 0, 0)
                verify(p.x >= 0 && p.x + k.width <= page.width, (k.text || k.objectName) + " at " + p.x + "+" + k.width)
            }
        }
    }
}
