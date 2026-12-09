// The window's bars on the window's own color: no band across the top or the bottom.
import QtQuick
import QtQuick.Controls.Basic as B

B.ToolBar {
    id: c
    background: Rectangle { implicitHeight: 40; color: c.palette.window }
}
