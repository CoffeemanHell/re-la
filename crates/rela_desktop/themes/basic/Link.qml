// Text that opens a page when clicked (artist, album), or with Return / Space when it has keyboard focus.
// Plain text when there is nowhere to go.
import QtQuick
import QtQuick.Controls.Basic
import "controls"

Plain {
    id: link
    signal activated()
    property bool active: true
    elide: Text.ElideRight
    activeFocusOnTab: link.active
    // Qt keeps tab focus on the focused item: let go of the focus first
    onActiveChanged: { if (!link.active) link.focus = false; link.activeFocusOnTab = link.active }
    font.underline: link.active && (hov.hovered || link.activeFocus)
    HoverHandler { id: hov; enabled: link.active; cursorShape: Qt.PointingHandCursor }
    TapHandler { enabled: link.active; onTapped: link.activated() }
    Keys.onPressed: e => {
        if (link.active && (e.key === Qt.Key_Return || e.key === Qt.Key_Enter || e.key === Qt.Key_Space)) {
            e.accepted = true
            link.activated()
        }
    }
}
