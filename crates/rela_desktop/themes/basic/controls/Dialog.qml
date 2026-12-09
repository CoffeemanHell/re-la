// A rounded dialog: the title and buttons sit on the dialog's own color, with no square boxes of their own.
import QtQuick
import QtQuick.Controls.Basic as B

B.Dialog {
    id: c
    background: Rectangle { radius: 12; color: c.palette.window; border.width: 1; border.color: c.palette.mid }
    header: B.Label {
        text: c.title; visible: c.title !== ""
        elide: Text.ElideRight; font.weight: Font.DemiBold
        leftPadding: 20; rightPadding: 20; topPadding: 18
    }
    footer: B.DialogButtonBox {
        visible: count > 0
        padding: 12; spacing: 8
        background: null
        delegate: Button {}
    }
}
