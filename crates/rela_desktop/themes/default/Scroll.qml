// Vertical scroll bar that keeps rows out from under it: a list with no rightMargin of its own gets one as wide
// as the bar, and rows size themselves to ListView.view.width - rightMargin (gutter: false for a grid or a page, which
// leave the room themselves). The list then moves by the wheel, the bar and fingers, not by dragging it with the mouse
// as a phone's: a mouse drag is for the rows.
import QtQuick
import QtQuick.Controls

ScrollBar {
    property bool gutter: true
    onParentChanged: {
        const f = parent as Flickable
        if (!f) return
        f.acceptedButtons = Qt.NoButton
        if (gutter && f.rightMargin === 0) f.rightMargin = Qt.binding(() => width)
    }
}
