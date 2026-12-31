// A list of songs that keeps its place and its selected row when it gets a new array, which would put a ListView back to
// its top: set `songs` in place of `model`.
import QtQuick

ListView {
    id: list
    property var songs: []
    highlightFollowsCurrentItem: false // the rows bring the selected one into view (SongItem); a new array must not
    onSongsChanged: {
        const y = contentY, at = currentIndex, had = activeFocus, kept = count > 0
        model = songs
        if (!kept) return // the first songs: from the top
        contentY = y
        if (!had || !count) return
        currentIndex = Math.min(Math.max(0, at), count - 1)
        forceLayout()
        if (currentItem) currentItem.forceActiveFocus()
    }
    Component.onCompleted: model = songs
    // the header above the songs grows as its texts and buttons come: at the top the list stays at the top
    property real begin: 0
    onOriginYChanged: { if (Math.abs(contentY - begin) < 1) contentY = originY; begin = originY }
}
