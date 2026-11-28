// What the DJ weighed in its last pick (djState), for its state page. Answered by the core itself, offline too. An
// Item, as Player.get answers only an owner with a parent.
import QtQuick
import Rela

Item {
    id: root
    visible: false // no room in a layout
    property var state: ({})    // {searching, seed: {title, artist}, session: [{tag, weight}], rows: [...]}; {} before a pick
    readonly property bool picked: !!(state.rows && state.rows.length)
    function refresh() { Player.get(root, "djState", {}, r => root.state = r || {}) }
}
