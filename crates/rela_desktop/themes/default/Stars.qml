// Star rating 0..5 (setRating): click a star to rate, the same star again to clear.
// Changes at once; a failed write puts the old rating back and says so.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import shared

Row {
    id: st
    property var item
    property bool quiet: false // in a table: the empty stars step back until the row is under the pointer
    readonly property var w: ApplicationWindow.window
    readonly property Rating rated: Rating { item: st.item; w: st.w; owner: st }
    readonly property int rating: rated.rating
    function rate(n) { rated.rate(n) }
    Repeater {
        model: 5
        ToolButton {
            required property int index
            id: star
            objectName: "star" + (index + 1)
            text: index < st.rating ? "★" : "☆"
            implicitWidth: 26; implicitHeight: 26
            opacity: index < st.rating || !st.quiet || visualFocus ? 1 : 0.35
            contentItem: Plain {
                text: star.text
                color: star.index < st.rating ? st.palette.highlight : st.palette.placeholderText
                font.pointSize: Qt.application.font.pointSize * 1.2
                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
            }
            ToolTip.visible: hovered; ToolTip.delay: 500
            ToolTip.text: index + 1 === st.rating ? qsTr("Puanı kaldır") : qsTr("%n yıldız", "", index + 1)
            onClicked: st.rate(index + 1)
        }
    }
}
