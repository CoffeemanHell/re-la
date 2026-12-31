// A song's row, whatever it looks like: a click selects it, a double click or Return plays it, a right click or the Menu
// key opens its menu, Delete takes it out where it can be taken out. Up, Down, Page Up / Down, Home and End go to
// another row; with Alt held, Up and Down move a queue row. A theme draws the row from this and shows `hovered`,
// `selected` and `current`.
import QtQuick
import Rela

FocusScope {
    id: row
    required property var song
    required property int index
    property var list: null         // the songs this row belongs to: playing it plays them from here
    property int number: index + 1
    property bool inQueue: false
    property bool removable: false  // a playlist page's row: the menu offers "Playlist'ten çıkar"
    property bool lifted: false     // the copy under the pointer while a queue row is dragged (QueueList)
    signal removeRequested()

    readonly property var w: Window.window
    readonly property var view: ListView.view
    readonly property bool current: inQueue ? index === Player.index : !!song && song.id !== undefined && song.id === Player.current.id
    readonly property bool sounding: current && Player.playing && !Player.station.id // a pause button has something to pause
    readonly property bool playable: Sync.canControl
    readonly property bool hovered: hov.hovered && !dragging
    readonly property bool selected: activeFocus
    readonly property bool dragging: inQueue && !!view && view.dragFrom >= 0

    function play() {
        if (!playable) return
        if (inQueue) Player.jump(index)
        else if (list) Player.play(list, index)
        else Player.add([song], 0)
    }
    function toggle() { current && !Player.station.id ? Player.toggle() : play() } // the button in the number's place
    function takeOut() {
        if (removable) removeRequested()
        else if (inQueue && Sync.canControl) Player.remove(index)
    }
    // at: the menu opens under this item (the keyboard), not at the pointer
    function openMenu(at) {
        w.menu("song", song, { queueIndex: inQueue ? index : -1, onRemove: removable ? () => row.removeRequested() : null, at: at })
    }
    function select() {
        if (view) view.currentIndex = index
        forceActiveFocus(Qt.MouseFocusReason)
    }
    // the row n further, at most the first or last one; in a list it is brought into view
    function step(n) {
        if (view) {
            view.currentIndex = Math.max(0, Math.min(view.count - 1, index + n))
            view.positionViewAtIndex(view.currentIndex, ListView.Contain)
            return
        }
        const rows = Array.from(parent.children).filter(c => c.song !== undefined)
        const to = Math.max(0, Math.min(rows.length - 1, index + n)), next = rows.find(c => c.index === to)
        if (next) next.forceActiveFocus(Qt.TabFocusReason)
    }

    activeFocusOnTab: !view || view.currentIndex === index
    HoverHandler { id: hov }
    TapHandler {
        onTapped: row.select()
        onDoubleTapped: row.play()
    }
    TapHandler { acceptedButtons: Qt.RightButton; onTapped: { row.select(); row.openMenu() } }
    Keys.onPressed: e => {
        const up = e.key === Qt.Key_Up, page = view ? Math.max(1, Math.floor(view.height / height) - 1) : 1
        if (up || e.key === Qt.Key_Down) {
            const n = up ? -1 : 1
            if (!(e.modifiers & Qt.AltModifier)) step(n)
            else if (inQueue && Sync.canControl && index + n >= 0 && index + n < Player.queueLength) { step(n); Player.move(index, index + n) }
        } else if (e.key === Qt.Key_PageUp || e.key === Qt.Key_PageDown) step(e.key === Qt.Key_PageUp ? -page : page)
        else if (e.key === Qt.Key_Home || e.key === Qt.Key_End) step(e.key === Qt.Key_Home ? -index : Infinity)
        else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) play()
        else if (e.key === Qt.Key_Delete && (removable || inQueue)) takeOut()
        else if (e.key === Qt.Key_Menu || e.key === Qt.Key_F10 && e.modifiers & Qt.ShiftModifier) openMenu(row)
        else return
        e.accepted = true
    }

    // while another queue row is dragged past it, this one makes room; the dragged one leaves its place empty
    opacity: dragging && view.dragFrom === index ? 0 : 1
    transform: Translate {
        y: row.dragging ? row.view.roomAt(row.index) : 0
        Behavior on y { enabled: row.dragging; NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
    }
}
