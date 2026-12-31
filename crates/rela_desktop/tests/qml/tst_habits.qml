// What the mouse and the keys do, the same in every theme (themes/shared: SongItem, SongList, QueueList, Util): each test
// runs against Default, Nothing and Basic.
import QtQuick
import QtQuick.Controls
import QtTest
import "../../themes/default" as D
import "../../themes/nothing" as N
import "../../themes/basic" as B
import Rela
import shared

Item {
    ApplicationWindow {
        id: win
        width: 1000; height: 700; visible: true
        property var opened: null
        function go(page, args) { opened = [page, args] }
        function fmt(t) { return String(t) }
        function tag(s) { return "" }
        function up(s) { return (s || "").toUpperCase() }
        property var notices: []
        function notify(text, action, run) { notices = notices.concat([{ text: text, action: action, run: run }]) }
        property var menued: null
        function menu(k, it, o) { menued = [k, it, o || {}] }
        Item { id: host; anchors.fill: parent }
    }
    Component { id: dTracks; ListView { model: 60; clip: true; ScrollBar.vertical: D.Scroll {} delegate: D.TrackRow { song: tc.song(index); list: tc.songs } } }
    Component { id: nTracks; ListView { model: 60; clip: true; ScrollBar.vertical: N.Scroll {} delegate: N.TrackRow { song: tc.song(index); list: tc.songs } } }
    Component { id: bTracks; ListView { model: 60; clip: true; ScrollBar.vertical: B.Scroll {} delegate: B.TrackRow { song: tc.song(index); list: tc.songs } } }
    Component { id: dPlain; Column { Repeater { model: 3; D.SongRow { song: tc.song(index); list: tc.songs } } } }
    Component { id: nPlain; Column { Repeater { model: 3; N.SongRow { song: tc.song(index); list: tc.songs } } } }
    Component { id: bPlain; Column { Repeater { model: 3; B.SongRow { song: tc.song(index); list: tc.songs } } } }
    Component { id: dQueue; QueueList { clip: true; delegate: D.SongRow { required property var modelData; song: modelData; inQueue: true } ScrollBar.vertical: D.Scroll {} } }
    Component { id: nQueue; QueueList { clip: true; delegate: N.SongRow { required property var modelData; song: modelData; inQueue: true } ScrollBar.vertical: N.Scroll {} } }
    Component { id: bQueue; QueueList { clip: true; delegate: B.SongRow { required property var modelData; song: modelData; inQueue: true } ScrollBar.vertical: B.Scroll {} } }
    Component { id: dList; D.PlaylistPage { args: ({ id: "p1" }) } }
    Component { id: nList; N.PlaylistPage { args: ({ id: "p1" }) } }
    Component { id: bList; B.PlaylistPage { args: ({ id: "p1" }) } }
    Component { id: dAlbum; D.AlbumPage { args: ({ id: "al1" }) } }
    Component { id: nAlbum; N.AlbumPage { args: ({ id: "al1" }) } }
    Component { id: bAlbum; B.AlbumPage { args: ({ id: "al1" }) } }
    Component { id: dCard; D.AlbumCard {} }
    Component { id: nCard; N.AlbumCard {} }
    Component { id: bCard; B.AlbumCard {} }
    Component { id: dHome; D.HomePage {} }
    Component { id: nHome; N.HomePage {} }
    Component { id: bHome; B.HomePage {} }
    Component { id: dLyrics; D.Lyrics {} }
    Component { id: nLyrics; N.Lyrics {} }
    Component { id: bLyrics; B.Lyrics {} }
    Component { id: dStars; D.Stars {} }
    Component { id: dHeart; D.Heart {} }
    Component { id: dLoading; D.Loading {} }
    Component { id: nLoading; N.Loading {} }
    Component { id: bLoading; B.Loading {} }
    Component { id: dSearch; D.SearchPage {} }
    Component { id: nSearch; N.SearchPage {} }
    Component { id: bSearch; B.SearchPage {} }
    Component { id: dMain; D.Main {} }
    Component { id: nMain; N.Main {} }
    Component { id: bMain; B.Main {} }
    Component { id: actions; ItemActions { w: win } }

    TestCase {
        id: tc
        name: "habits"; when: win.visible
        function song(i) { return { id: "s" + i, title: "Song " + i, artist: "Artist", artistId: "ar1", duration: 200 } }
        readonly property var songs: Array.from({ length: 60 }, (x, i) => song(i))
        function init() { Player.reset(); Player.volume = 100; Player.status = ""; Subwave.reset(); Sync.canControl = true; Sync.available = false; win.opened = null; win.notices = []; win.menued = null }
        // one row per theme: the components of a kind
        function themes(d, n, b) { return [{ tag: "default", make: d }, { tag: "nothing", make: n }, { tag: "basic", make: b }] }
        function show(comp, props, w, h) {
            const it = createTemporaryObject(comp, host, props || {})
            it.width = w || host.width; it.height = h || host.height
            win.requestActivate(); tryVerify(() => win.active) // the keys go to the active window
            waitForRendering(it)
            return it
        }
        function named(root, name) { return F.all(root, it => it.objectName === name && it.visible)[0] || null }
        // a double click: the test's own events are too far apart in time for a tap handler to take two as one
        function twice(row) {
            const tap = Array.from(row.data).find(h => h && h.doubleTapped && h.acceptedButtons === Qt.LeftButton)
            let point
            const keep = p => point = p
            tap.tapped.connect(keep); mouseClick(row, 200, 20); tap.tapped.disconnect(keep)
            tap.doubleTapped(point, Qt.LeftButton)
        }
        // a text in any theme: Nothing writes in capitals
        function text(root, t) { return F.all(root, it => it.visible && typeof it.text === "string" && it.text.toLocaleLowerCase(Qt.locale("tr")) === t.toLocaleLowerCase(Qt.locale("tr")))[0] || null }
        function window(comp) {
            const m = createTemporaryObject(comp, null)
            m.width = 1200; m.height = 760
            tryVerify(() => m.visible); m.requestActivate(); tryVerify(() => m.active); waitForRendering(m.contentItem)
            return m
        }

        // ------------------------------------------------------------ a song's row
        function test_row_mouse_data() { return themes(dTracks, nTracks, bTracks) }
        function test_row_mouse(d) {
            const l = show(d.make), r = l.itemAtIndex(2)
            verify(!r.selected)
            mouseClick(r, 200, 20)
            verify(r.selected, "a click selects")
            compare(Player.called("play").length, 0)
            twice(r)
            compare(Player.called("play").map(c => c[2]), [2])
            mouseClick(r, 200, 20, Qt.RightButton)
            compare([win.menued[0], win.menued[1].id], ["song", "s2"])
        }
        function test_row_keys_data() { return themes(dTracks, nTracks, bTracks) }
        function test_row_keys(d) {
            const l = show(d.make, {}, 1000, 400)
            mouseClick(l.itemAtIndex(0), 200, 20)
            keyClick(Qt.Key_Down); keyClick(Qt.Key_Down)
            verify(l.itemAtIndex(2).selected)
            keyClick(Qt.Key_Return)
            compare(Player.called("play").map(c => c[2]), [2])
            keyClick(Qt.Key_End)
            tryVerify(() => l.itemAtIndex(59) && l.itemAtIndex(59).selected)
            verify(l.contentY > 1500, "the selected row is in view")
            keyClick(Qt.Key_PageUp)
            verify(l.currentIndex < 59 && l.currentIndex > 45)
            keyClick(Qt.Key_Menu)
            compare(win.menued[2].at, l.currentItem)
        }
        function test_rows_outside_a_list_data() { return themes(dPlain, nPlain, bPlain) }
        function test_rows_outside_a_list(d) {
            const c = show(d.make)
            const rows = F.all(c, it => it.song !== undefined && it.list !== undefined)
            mouseClick(rows[0], 200, 10)
            keyClick(Qt.Key_Down)
            verify(rows[1].selected)
            keyClick(Qt.Key_Down); keyClick(Qt.Key_Down) // the last one stays
            verify(rows[2].selected)
            keyClick(Qt.Key_Return)
            compare(Player.called("play").map(x => x[2]), [2])
            keyClick(Qt.Key_Home); verify(rows[0].selected)
            keyClick(Qt.Key_End); verify(rows[2].selected)
        }
        function test_row_button_data() { return themes(dTracks, nTracks, bTracks) }
        function test_row_button(d) {
            const l = show(d.make), r = l.itemAtIndex(1)
            mouseMove(r, 300, 20)
            mouseClick(r, 24, 20) // the number's place
            compare(Player.called("play").map(c => c[2]), [1])
            Player.current = song(1); Player.playing = true
            mouseClick(r, 24, 20)
            compare(Player.called("toggle").length, 1, "the song that plays is paused, not started again")
            compare(Player.called("play").length, 1)
            Sync.canControl = false
            mouseClick(r, 24, 20)
            compare(Player.called("toggle").length, 1)
        }
        function test_mouse_drag_does_not_scroll_data() { return themes(dTracks, nTracks, bTracks) }
        function test_mouse_drag_does_not_scroll(d) {
            const l = show(d.make, {}, 1000, 400)
            mousePress(l, 300, 300)
            for (let y = 280; y >= 60; y -= 20) mouseMove(l, 300, y)
            mouseRelease(l, 300, 60)
            compare(l.contentY, 0)
            mouseWheel(l, 300, 100, 0, -240)
            tryVerify(() => l.contentY > 0)
        }

        // ------------------------------------------------------------ the queue
        function queue(d, h) {
            Player.queue = songs.slice(0, 20); Player.index = 0; Player.current = songs[0]
            return show(d.make, {}, 400, h || 600)
        }
        function drag(l, from, dy) {
            const r = l.itemAtIndex(from), p = r.mapToItem(l, 150, r.height / 2)
            mousePress(l, p.x, p.y)
            const n = Math.ceil(Math.abs(dy) / 10)
            for (let i = 1; i <= n; i++) mouseMove(l, p.x, p.y + dy * i / n)
            return p
        }
        function test_queue_drag_data() { return themes(dQueue, nQueue, bQueue) }
        function test_queue_drag(d) {
            const l = queue(d), h = l.itemAtIndex(0).height + l.spacing
            const p = drag(l, 2, 3 * h)
            compare([l.dragFrom, l.dragTo], [2, 5])
            compare(l.itemAtIndex(2).opacity, 0) // its place is empty, a copy goes with the pointer
            verify(l.copy.lifted)
            tryVerify(() => Math.abs(l.itemAtIndex(4).transform[0].y + h) < 1) // the ones between made room
            mouseRelease(l, p.x, p.y + 3 * h)
            compare(Player.called("move"), [["move", 2, 5]])
            verify(l.dragFrom === 2, "stays where it was put until the queue has changed")
            const q = songs.slice(0, 20); q.splice(5, 0, q.splice(2, 1)[0])
            Player.queue = q
            compare(l.dragFrom, -1)
            compare(l.itemAtIndex(5).song.id, "s2")
            compare(l.itemAtIndex(5).opacity, 1)
        }
        function test_queue_drag_in_a_scrolled_list_data() { return themes(dQueue, nQueue, bQueue) }
        function test_queue_drag_in_a_scrolled_list(d) {
            Player.queue = songs.slice(0, 20); Player.index = 8; Player.current = songs[8]
            const l = show(d.make, {}, 400, 300), h = l.itemAtIndex(8).height + l.spacing
            l.contentY = l.originY + 6.5 * h
            waitForRendering(l)
            const p = drag(l, 9, 2 * h)
            compare([l.dragFrom, l.dragTo], [9, 11])
            const c = l.copy.mapToItem(l, 0, 0).y
            verify(Math.abs(c - (p.y + 2 * h - h / 2)) < 2, "the copy is under the pointer: " + c)
            mouseRelease(l, p.x, p.y + 2 * h)
            compare(Player.called("move"), [["move", 9, 11]])
            verify(Math.abs(l.copy.mapToItem(l, 0, 0).y - (l.originY + 11 * h - l.contentY)) < 1, "it lies in its new place")
        }
        function test_queue_drag_refused() { // the one listened to does not take it: the row goes back
            const l = queue({ make: dQueue }), p = drag(l, 2, 60)
            mouseRelease(l, p.x, p.y + 60)
            compare(Player.called("move").length, 1)
            tryVerify(() => l.dragFrom === -1, 2500)
            compare(l.itemAtIndex(2).opacity, 1)
        }
        function test_queue_one_drag_at_a_time() { // the first one waits for the queue: the numbers on the screen are not the queue's yet
            const l = queue({ make: dQueue }), p = drag(l, 2, 60)
            mouseRelease(l, p.x, p.y + 60)
            const first = l.copy, from = l.dragFrom
            const q = drag(l, 8, 60)
            verify(l.copy === first); compare(l.dragFrom, from)
            mouseRelease(l, q.x, q.y + 60)
            compare(Player.called("move").length, 1)
            Player.queue = songs.slice(1, 20)
            compare(l.dragFrom, -1)
            const n = drag(l, 8, 60) // and then the next one
            compare(l.dragFrom, 8)
            mouseRelease(l, n.x, n.y + 60)
            compare(Player.called("move").length, 2)
        }
        function test_queue_drag_back_does_nothing() {
            const l = queue({ make: dQueue }), p = drag(l, 2, 60)
            mouseMove(l, p.x, p.y)
            mouseRelease(l, p.x, p.y)
            compare(Player.called("move").length, 0)
            compare(l.dragFrom, -1)
        }
        function test_queue_changes_during_a_drag() { // the numbers mean other songs: nothing is moved
            const l = queue({ make: dQueue }), p = drag(l, 2, 60)
            Player.queue = songs.slice(1, 20)
            compare(l.dragFrom, -1)
            mouseRelease(l, p.x, p.y + 60)
            compare(Player.called("move").length, 0)
        }
        function test_queue_drag_scrolls_at_the_edge() {
            const l = queue({ make: dQueue }, 300)
            const p = drag(l, 1, 290 - l.itemAtIndex(1).height * 1.5)
            tryVerify(() => l.dragTo > 12, 4000)
            verify(l.contentY > 200)
            const c = l.copy.mapToItem(l, 0, 0).y
            verify(c > 200 && c < 300, "still under the pointer: " + c)
            mouseMove(l, p.x, 150) // away from the edge: it stops
            wait(100)
            const y = l.contentY
            wait(100)
            compare(l.contentY, y)
            mouseRelease(l, p.x, 150)
            compare(Player.called("move")[0][1], 1)
            verify(Player.called("move")[0][2] > 5)
        }
        function test_queue_no_drag_without_control() {
            const l = queue({ make: dQueue })
            Sync.canControl = false
            const p = drag(l, 2, 120)
            compare(l.dragFrom, -1)
            mouseRelease(l, p.x, p.y + 120)
            compare(Player.called("move").length, 0)
        }
        function test_queue_keys_data() { return themes(dQueue, nQueue, bQueue) }
        function test_queue_keys(d) {
            const l = queue(d)
            mouseClick(l.itemAtIndex(3), 150, 20)
            keyClick(Qt.Key_Down, Qt.AltModifier)
            compare(Player.called("move"), [["move", 3, 4]])
            const q = songs.slice(0, 20); q.splice(4, 0, q.splice(3, 1)[0])
            Player.queue = q
            verify(l.itemAtIndex(4).selected, "the moved song stays selected")
            compare(l.itemAtIndex(4).song.id, "s3")
            keyClick(Qt.Key_Delete)
            compare(Player.called("remove"), [["remove", 4]])
            Player.queue = q.filter((s, i) => i !== 4)
            verify(l.itemAtIndex(4).selected, "the next one takes its place")
            keyClick(Qt.Key_Return)
            compare(Player.called("jump"), [["jump", 4]])
        }
        function test_queue_song_menu() { // it is in the queue already: it is not added a second time
            Player.queue = songs.slice(0, 10); Player.index = 2
            const a = createTemporaryObject(actions, host, { owner: host, item: song(6), queueIndex: 6 })
            a.play("now"); a.play("next"); a.play("end"); a.dequeue()
            compare(Player.calls, [["jump", 6], ["move", 6, 3], ["move", 6, 9], ["remove", 6]])
            Player.calls = []
            Player.queue = songs.slice(1, 10) // the queue moved on under the open menu
            a.dequeue()
            compare(Player.calls, [])
            a.play("now")
            compare(Player.called("ask", "play").length, 1)
            Player.queue = songs.slice(0, 10); a.item = song(1); a.queueIndex = 1; Player.calls = []
            a.play("next") // played already: once more
            compare(Player.called("ask", "play").length, 1)
        }

        // ------------------------------------------------------------ messages
        function test_adding_says_so() {
            Player.replies = { play: true }
            const a = createTemporaryObject(actions, host, { owner: host, item: song(1) })
            a.play("end")
            tryCompare(win, "notices", [{ text: "Sıraya eklendi", action: undefined, run: undefined }])
            a.play("now")
            wait(50)
            compare(win.notices.length, 1) // what starts to play needs no words
            Player.refused() // of something else, a moment ago
            Util.queue(songs, win)
            compare(win.notices.length, 2)
        }
        function test_toast_data() { return themes(dMain, nMain, bMain) }
        function test_toast(d) {
            const m = window(d.make)
            Player.replies = { clearUpcoming: songs.slice(3, 5) } // the core went on to s2 meanwhile: it says what went
            Player.queue = songs.slice(0, 5); Player.index = 1
            Util.clearUpcoming(m)
            tryVerify(() => named(m.contentItem, "toast"))
            const t = named(m.contentItem, "toast")
            verify(text(t, "Sıradakiler temizlendi"))
            waitForRendering(t)
            const undo = named(t, "toastAction")
            mouseClick(undo); mouseClick(undo) // the second one while it fades
            compare(Player.called("add").map(c => [c[1].map(s => s.id), c[2]]), [[["s3", "s4"], 1]])
            compare(m.notice, "")
            Player.status = "Çevrimdışı: bu şarkı inmemiş"
            Player.refused()
            compare(m.notice, "Çevrimdışı: bu şarkı inmemiş")
            Util.queue(songs, m); Player.status = "Kuyruk dolu"; Player.refused() // in the core's order: the reason stays
            compare(m.notice, "Kuyruk dolu")
        }
        function test_menu_opens_after_its_row_is_gone_data() { return themes(dMain, nMain, bMain) }
        function test_menu_opens_after_its_row_is_gone(d) {
            Player.replies = { playlist: { playlist: { id: "p1", name: "P", owner: "me", duration: 5000 }, songs: songs, mine: true } }
            const m = window(d.make)
            m.go("playlist", { id: "p1" })
            const lists = () => F.all(m.contentItem, it => it.songs !== undefined && it.itemAtIndex && it.visible && it.count === 60)
            tryVerify(() => lists().length === 1)
            waitForRendering(m.contentItem)
            mouseClick(lists()[0].itemAtIndex(1), 200, 15)
            keyClick(Qt.Key_Menu)
            const items = () => F.all(m.Overlay.overlay, it => it.visible && it.subMenu !== undefined).length // the open menu's
            tryVerify(() => items() > 3)
            keyClick(Qt.Key_Escape); tryVerify(() => items() === 0)
            m.go("genres"); wait(50) // the row is gone
            m.menu("song", song(1))
            tryVerify(() => items() > 3)
            keyClick(Qt.Key_Escape)
        }

        // ------------------------------------------------------------ pages
        function test_playlist_keeps_its_place_data() { return themes(dList, nList, bList) }
        function test_playlist_keeps_its_place(d) {
            Player.replies = { playlist: { playlist: { id: "p1", name: "P", owner: "me", duration: 5000 }, songs: songs, mine: true }, playlistRemove: true }
            const p = show(d.make)
            tryVerify(() => p.songs.length === 60)
            const l = p.scroller
            waitForRendering(l)
            verify(l.contentY <= l.originY + 1, "opens at its top: " + l.contentY + " " + l.originY)
            verify(text(p, "60 şarkı · 1 sa 23 dk · me"))
            l.positionViewAtIndex(40, ListView.Beginning)
            const y = l.contentY
            mouseClick(l.itemAtIndex(42), 200, 20)
            keyClick(Qt.Key_Delete)
            compare(p.songs.length, 59)
            verify(Math.abs(l.contentY - y) < 2, "it does not jump to its top")
            compare(l.currentIndex, 42)
            verify(l.currentItem.selected)
        }
        function test_album_opens_at_its_top_data() { return themes(dAlbum, nAlbum, bAlbum) }
        function test_album_opens_at_its_top(d) {
            Player.replies = { album: { album: { id: "al1", name: "A", artist: "X", artistId: "ar1", year: 1999, duration: 5000 }, genres: ["Rock"], multiDisc: true,
                                        songs: songs.map((s, i) => Object.assign({ discNumber: i < 30 ? 1 : 2, track: i % 30 + 1 }, s)) } }
            const p = show(d.make)
            tryVerify(() => p.songs.length === 60)
            const l = p.scroller
            waitForRendering(l); wait(50)
            verify(Math.abs(l.contentY - l.originY) < 1, "opens at its top: " + l.contentY + " " + l.originY)
            verify(text(l, d.tag === "nothing" ? "Disk 01" : "Disk 1"), "the first disc has its title")
        }
        function test_a_song_without_a_disc_is_on_the_first_data() { return themes(dAlbum, nAlbum, bAlbum) }
        function test_a_song_without_a_disc_is_on_the_first(d) {
            Player.replies = { album: { album: { id: "al1", name: "A" }, genres: [], multiDisc: true, songs: [1, undefined, 1, 2].map((n, i) => Object.assign({ discNumber: n }, song(i))) } }
            const p = show(d.make)
            tryVerify(() => p.songs.length === 4)
            waitForRendering(p)
            const titles = F.all(p.scroller, it => it.visible && typeof it.text === "string" && /^d[iİ]sk /i.test(it.text)).map(it => Number(it.text.slice(5)))
            compare(titles.sort(), [1, 2])
        }
        function test_playing_album_pauses_data() { return themes(dCard, nCard, bCard) }
        function test_playing_album_pauses(d) {
            Player.current = { id: "s1", albumId: "al1" }; Player.playing = true
            const c = createTemporaryObject(d.make, host, { album: { id: "al1", name: "X" } })
            waitForRendering(c)
            mouseMove(c, 60, 60)
            mouseClick(c, c.width / 2, c.width / 2)
            compare(Player.called("toggle").length, 1)
            compare(win.opened, null)
            compare(Player.called("ask", "play").length, 0)
        }
        function test_strip_moves_with_two_fingers_data() { return themes(dHome, nHome, bHome) }
        function test_strip_moves_with_two_fingers(d) {
            Player.replies = { albums: { items: Array.from({ length: 20 }, (x, i) => ({ id: "al" + i, name: "A" + i })), more: false } }
            const p = show(d.make, { args: {} })
            tryVerify(() => F.all(p, it => it instanceof ListView && it.count === 20 && it.visible).length > 0)
            const l = F.all(p, it => it instanceof ListView && it.count === 20)[0]
            waitForRendering(l)
            const x = l.contentX, y = p.scroller.contentY
            mouseWheel(l, 200, 100, -240, 0)
            verify(l.contentX >= x + 100, "at once, not animated")
            compare(p.scroller.contentY, y)
            wait(300) // another turn of the wheel, not the same one
            mouseWheel(l, 200, 100, 0, -240) // up and down is the page's
            tryVerify(() => p.scroller.contentY > y, 2000, p.scroller.contentHeight + " " + p.scroller.height)
        }
        function test_lyrics_wait_while_scrolled_data() { return themes(dLyrics, nLyrics, bLyrics) }
        function test_lyrics_wait_while_scrolled(d) {
            Player.replies = { lyrics: { synced: true, offset: 0, lines: Array.from({ length: 60 }, (x, i) => ({ start: i * 1000, value: "line " + i, side: 0 })) } }
            const p = show(d.make, { song: { id: "s1" } }, 400, 300)
            tryVerify(() => p.lines.length === 60)
            const l = F.all(p, it => it instanceof ListView)[0]
            Player.position = 30
            tryVerify(() => l.contentY > 300)
            wait(600)
            mouseWheel(l, 100, 100, 0, 1200)
            tryVerify(() => p.browsing)
            wait(500)
            const y = l.contentY
            Player.position = 32
            wait(600)
            verify(Math.abs(l.contentY - y) < 40, "stays where the listener looks: " + y + " -> " + l.contentY)
            p.linger = 50
            mouseWheel(l, 100, 100, 0, 1) // the wait starts again
            tryVerify(() => !p.browsing)
            Player.position = 34
            tryVerify(() => l.contentY > y + 40)
        }
        function test_lyrics_wait_for_the_scroll_bar_data() { return themes(dLyrics, nLyrics, bLyrics) }
        function test_lyrics_wait_for_the_scroll_bar(d) {
            Player.replies = { lyrics: { synced: true, offset: 0, lines: Array.from({ length: 60 }, (x, i) => ({ start: i * 1000, value: "line " + i, side: 0 })) } }
            const p = show(d.make, { song: { id: "s1" } }, 400, 300)
            tryVerify(() => p.lines.length === 60)
            const bar = F.all(p, it => it instanceof ListView)[0].ScrollBar.vertical
            p.linger = 100
            mousePress(bar, bar.width / 2, 10)
            verify(p.browsing)
            wait(250)
            verify(p.browsing, "as long as it is held")
            mouseRelease(bar, bar.width / 2, 10)
            verify(p.browsing, "and a little longer")
            tryVerify(() => !p.browsing, 1000)
        }
        function test_loading_does_not_flash_data() { return themes(dLoading, nLoading, bLoading) }
        function test_loading_does_not_flash(d) {
            const l = show(d.make, { loading: true })
            verify(!l.late)
            tryVerify(() => l.late, 1000)
            l.loading = false
            verify(!l.late)
        }
        function test_search_keeps_the_last_results_data() { return themes(dSearch, nSearch, bSearch) }
        function test_search_keeps_the_last_results(d) {
            Player.replies = { search: { artists: [], albums: [], songs: [song(1)] } }
            const p = show(d.make, { args: { query: "so" } })
            tryVerify(() => text(p, "Song 1"))
            Player.hold = true
            Player.replies = { search: { artists: [], albums: [], songs: [song(2)] } }
            p.args = { query: "son" }
            wait(50)
            verify(text(p, "Song 1"), "until the new ones come")
            Player.release()
            tryVerify(() => text(p, "Song 2") && !text(p, "Song 1"))
        }

        // ------------------------------------------------------------ the stars and the heart
        function test_refused_rating_leaves_the_next_song_alone() {
            Player.replies = {}; Player.hold = true // refused, later
            const s = show(dStars, { item: { id: "a", userRating: 2 } })
            s.rate(5)
            s.item = { id: "b", userRating: 3 }
            Player.release()
            tryVerify(() => win.notices.length === 1)
            compare(s.rating, 3)
        }
        function test_only_the_last_tap_is_taken_back() {
            Player.hold = true
            const s = show(dStars, { item: { id: "a", userRating: 2 } }), h = show(dHeart, { item: { id: "a" } })
            s.rate(4); s.rate(5)
            h.fav.toggle(); h.fav.toggle()
            Player.release()
            tryVerify(() => win.notices.length === 4)
            compare(s.rating, 2) // what the server has, not the first refused tap
            compare(h.on, false)
        }

        function test_answers_out_of_order() { // the later tap is refused first, then the earlier one is taken
            Player.replies = { rate: true, star: true }; Player.hold = true
            const s = show(dStars, { item: { id: "a", userRating: 2 } }), h = show(dHeart, { item: { id: "a" } })
            s.rate(4); h.fav.toggle()
            Player.replies = {}
            s.rate(5); h.fav.toggle()
            Player.held = Player.held.slice().reverse()
            Player.release()
            tryVerify(() => win.notices.length === 2)
            compare([s.rating, h.on], [4, true])
            Player.replies = { rate: true }; Player.hold = true // both taken: the later one is what was meant
            s.rate(1); s.rate(3)
            Player.held = Player.held.slice().reverse()
            Player.release()
            compare(s.rating, 3)
        }

        // ------------------------------------------------------------ the window
        function test_now_playing_closes_again_data() { return themes(dMain, nMain, bMain) }
        function test_now_playing_closes_again(d) {
            const m = window(d.make)
            m.go("genres")
            m.toggle("nowplaying")
            compare(m.page, "nowplaying")
            m.toggle("nowplaying")
            compare(m.page, "genres")
            m.go("genre", { name: "Rock" })
            compare(m.section, "genres")
        }
        function test_open_page_is_marked_data() { return [{ tag: "default", make: dMain }, { tag: "basic", make: bMain }] }
        function test_open_page_is_marked(d) {
            const m = window(d.make), nav = t => F.all(m.header, it => it.target === t)[0]
            m.go("album", { id: "al1" })
            compare([nav("albums").checked, nav("genres").checked], [true, false])
            mouseClick(nav("genres")); mouseClick(nav("genres")) // the second click changes no page: still marked
            compare([m.page, nav("albums").checked, nav("genres").checked], ["genres", false, true])
            m.go("home")
            compare(nav("genres").checked, false)
        }
        function test_search_ends_data() { return themes(dMain, nMain, bMain) }
        function test_search_ends(d) {
            Player.replies = { search: { artists: [], albums: [], songs: [song(1)] }, genres: [{ value: "Rock", albumCount: 1, songCount: 2 }] }
            const m = window(d.make), q = named(m.header, "search")
            m.go("genres")
            verify(!named(q, "searchClear"))
            keyClick(Qt.Key_F, Qt.ControlModifier)
            verify(q.activeFocus)
            keyClick(Qt.Key_S); keyClick(Qt.Key_O)
            tryCompare(m, "page", "search")
            verify(named(q, "searchClear"))
            keyClick(Qt.Key_Escape)
            compare(m.page, "genres")
            compare(q.text, "")
            verify(!q.activeFocus)
            m.search("so"); q.text = "so"
            mouseClick(named(q, "searchClear"))
            compare([m.page, q.text], ["genres", ""])
        }
        function test_volume_and_seek_keys_data() { return themes(dMain, nMain, bMain) }
        function test_volume_and_seek_keys(d) {
            Player.current = song(1); Player.queue = [song(1)]; Player.index = 0; Player.duration = 200; Player.position = 50; Player.volume = 60
            window(d.make)
            keyClick(Qt.Key_Up, Qt.ControlModifier); compare(Player.volume, 65)
            keyClick(Qt.Key_Down, Qt.ControlModifier); keyClick(Qt.Key_Down, Qt.ControlModifier); compare(Player.volume, 55)
            keyClick(Qt.Key_M); compare(Player.volume, 0)
            keyClick(Qt.Key_M); compare(Player.volume, 55)
            keyClick(Qt.Key_Right, Qt.ShiftModifier); keyClick(Qt.Key_Left, Qt.ShiftModifier)
            compare(Player.called("seek"), [["seek", 55], ["seek", 45]])
            Player.position = 198
            Util.seekBy(5); compare(Player.called("seek")[2], ["seek", 199]) // not over the end
            Player.station = { id: "1", name: "R" }
            Util.seekBy(5); compare(Player.called("seek").length, 3)
        }
        function test_keys_do_not_reach_past_a_text_field() {
            Player.current = song(1); Player.duration = 200; Player.position = 50; Player.volume = 60
            const m = window(dMain), q = named(m.header, "search")
            q.forceActiveFocus()
            keyClick(Qt.Key_M); keyClick(Qt.Key_Left, Qt.ShiftModifier)
            compare([q.text, q.selectedText, Player.volume, Player.called("seek").length], ["m", "m", 60, 0])
        }
        function test_seek_tip_data() { return [{ tag: "default", make: dMain }, { tag: "basic", make: bMain }] }
        function test_seek_tip(d) {
            Player.current = song(1); Player.queue = [song(1)]; Player.index = 0; Player.duration = 200; Player.position = 50
            const m = window(d.make)
            const seek = F.all(m.footer, it => it.visible && it.snapMode !== undefined && it.to === 200 && it.focusPolicy !== Qt.NoFocus)[0]
            mouseMove(seek, seek.width / 2, seek.height / 2)
            const tip = F.all(seek, it => it.fmt !== undefined)[0] || seek.data.find(o => o.objectName === "seekTip")
            tryVerify(() => tip.visible)
            compare(tip.text, "1:40")
            seek.forceActiveFocus()
            keyClick(Qt.Key_Right)
            compare(Player.called("seek"), [["seek", 55]])
        }
        function test_nothing_seek_follows_the_drag() {
            Player.current = song(1); Player.queue = [song(1)]; Player.index = 0; Player.duration = 200; Player.position = 0
            const m = window(nMain)
            const bar = F.all(m.footer, it => it.visible && it.tip !== undefined && it.tip !== null && it.dots > 0)[0]
            mousePress(bar, 10, 8)
            mouseMove(bar, bar.width / 2, 8)
            verify(Math.abs(bar.shown - 0.5) < 0.02)
            compare(Player.called("seek").length, 0)
            mouseRelease(bar, bar.width / 2, 8)
            compare(Player.called("seek").map(c => Math.round(c[1] / 10)), [10])
        }
    }
}
