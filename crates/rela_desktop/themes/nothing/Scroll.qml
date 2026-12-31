// Thin scroll bar. The list then moves by the wheel, the bar and fingers, not by dragging it with the mouse as a phone's:
// a mouse drag is for the rows.
import QtQuick
import QtQuick.Controls.Basic
import Rela

ScrollBar {
    width: 3
    onParentChanged: { const f = parent as Flickable; if (f) f.acceptedButtons = Qt.NoButton }
    contentItem: Rectangle { radius: 1; color: App.theme.muted }
    background: Item {}
}
