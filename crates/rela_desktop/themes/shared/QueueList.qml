// The queue: it follows the playing song, and its rows are dragged to another place. The rows are SongItems with inQueue
// set; the dragged one leaves its place empty and a copy of it (`lifted`) goes with the pointer.
import QtQuick
import Rela

SongList {
    id: q
    songs: Player.queue
    Component.onCompleted: { model = songs; positionViewAtIndex(Player.index, ListView.Center) }
    property int playing: Player.index // its signal also fires for other state: the handler only on a real change
    onPlayingChanged: Qt.callLater(() => positionViewAtIndex(playing, ListView.Contain)) // after a queue change in the same update (stateChanged comes first)

    property int dragFrom: -1 // the row being dragged, -1: none
    property int dragTo: -1   // where it would land
    property real rowHeight: 0 // with the spacing under it
    property Item copy: null
    // how far a row moves out of the way
    function roomAt(i) { return dragFrom < i && i <= dragTo ? -rowHeight : dragTo <= i && i < dragFrom ? rowHeight : 0 }

    function lift(y) { // y, here and in carry: from the list's top edge
        const i = indexAt(width / 2, contentY + y), it = itemAtIndex(i)
        if (!it) return
        rowHeight = it.height + spacing
        copy = delegate.createObject(holder, { index: i, modelData: songs[i], lifted: true })
        dragTo = i
        dragFrom = i
        carry(y)
    }
    function carry(y) {
        if (dragFrom < 0 || settled.running) return
        holder.y = Math.max(-rowHeight / 2, Math.min(height - rowHeight / 2, y - rowHeight / 2))
        dragTo = Math.max(0, Math.min(count - 1, Math.round((contentY - originY + holder.y) / rowHeight)))
    }
    // The row stays where it was put until the queue comes back changed. The one listened to may refuse: then it goes back.
    function drop() {
        if (dragFrom < 0) return
        if (dragTo === dragFrom) return rest()
        holder.y = originY + dragTo * rowHeight - contentY
        settled.restart()
        Player.move(dragFrom, dragTo)
    }
    function rest() {
        settled.stop()
        dragFrom = -1
        dragTo = -1
        if (copy) copy.destroy()
        copy = null
    }
    onSongsChanged: rest() // the numbers mean other songs now
    Timer { id: settled; interval: 1500; onTriggered: q.rest() }
    DragHandler {
        id: drag
        enabled: Sync.canControl && q.count > 1 && !settled.running // until then the rows are not where the queue has them
        acceptedDevices: PointerDevice.Mouse
        target: null
        dragThreshold: 6
        // from the window: centroid.position goes with the scrolled content, which a ListView gives its handlers to
        function at(p) { return q.mapFromItem(null, p).y }
        onActiveChanged: active ? q.lift(at(centroid.scenePressPosition)) : q.drop()
        onCentroidChanged: if (active) q.carry(at(centroid.scenePosition))
    }
    // near the top or the bottom the list goes on under the row
    Timer {
        interval: 16; repeat: true
        running: q.dragFrom >= 0 && drag.active
        onTriggered: {
            const y = drag.at(drag.centroid.scenePosition), edge = 40
            const by = y < edge ? y - edge : y > q.height - edge ? y - q.height + edge : 0
            if (!by) return
            q.contentY = Math.max(q.originY, Math.min(q.originY + Math.max(0, q.contentHeight - q.height), q.contentY + Math.max(-20, Math.min(20, by / 3))))
            q.carry(y)
        }
    }
    Item { id: holder; parent: q; z: 3; width: q.width - q.rightMargin; visible: q.dragFrom >= 0 }
}
