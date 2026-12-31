// The search field: ✕ or Esc empties it and goes back to where the search began.
import QtQuick
import QtQuick.Controls

TextField {
    id: f
    signal ended()
    rightPadding: clear.width + 4
    ToolButton {
        id: clear
        objectName: "searchClear"
        anchors.right: parent.right; anchors.rightMargin: 2; anchors.verticalCenter: parent.verticalCenter
        implicitWidth: 28; implicitHeight: 28
        visible: f.text !== ""
        focusPolicy: Qt.NoFocus
        icon.name: "window-close"; icon.width: 16; icon.height: 16
        text: qsTr("Aramayı bitir"); display: AbstractButton.IconOnly
        ToolTip.visible: hovered; ToolTip.text: text; ToolTip.delay: 500
        onClicked: f.ended()
    }
    Keys.onEscapePressed: { ended(); focus = false }
}
