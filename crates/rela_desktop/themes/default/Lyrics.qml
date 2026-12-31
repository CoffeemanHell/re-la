// Lyrics of a song (getLyricsBySongId). Synced lyrics follow the playback: the current line is
// highlighted and kept in the middle; clicking a line jumps there. Loads only while active.
// live: lyrics of a SUB/WAVE stream (from `subwave`), timed by the stream clock; a stream has no seek.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import shared
import Rela

LyricsData {
    id: ly

    ListView {
        id: view
        anchors.fill: parent
        clip: true
        spacing: 6
        model: ly.lines
        currentIndex: ly.line
        highlightRangeMode: ly.synced && !ly.browsing ? ListView.ApplyRange : ListView.NoHighlightRange
        highlightFollowsCurrentItem: !ly.browsing
        onMovementStarted: ly.browse()
        onMovementEnded: ly.browse()
        preferredHighlightBegin: height / 2 - 24; preferredHighlightEnd: height / 2 + 24
        highlightMoveDuration: 450; highlightMoveVelocity: -1 // glide to the line at a fixed pace
        topMargin: 16; bottomMargin: 16
        ScrollBar.vertical: Scroll {}
        delegate: Label {
            required property var modelData
            required property int index
            id: lyricLine
            // ListView sets its delegates' x, so the margins are padding: 12 px, and in a duet a middle column
            // (on a wide window its two sides stay close enough to read as one exchange)
            width: ListView.view.width - ListView.view.rightMargin
            readonly property real full: width - 24
            leftPadding: 12 + (ly.duet ? full - Math.min(full, Math.max(480, full * 0.6)) : 0) / 2; rightPadding: leftPadding
            text: ly.lineText(index, palette.windowText, Qt.rgba(color.r, color.g, color.b, 0.4))
            textFormat: ly.styled(index) ? Text.StyledText : Text.PlainText
            renderType: Text.CurveRendering // glyphs as curves: stay sharp while `shrink` scales the other lines
            wrapMode: Text.Wrap
            horizontalAlignment: ly.align(index)
            readonly property bool on: !ly.synced || index === ly.line
            // one font size for all lines (no reflow); the current line grows and brightens smoothly
            font.pointSize: Qt.application.font.pointSize * 1.3
            font.weight: Font.DemiBold
            color: palette.windowText
            property real shrink: on ? 1 : 0.88
            // shrink toward the side the text keeps to, so a duet's lines stay on their edge of the column
            transform: Scale {
                origin.x: lyricLine.horizontalAlignment === Text.AlignLeft ? lyricLine.leftPadding
                        : lyricLine.horizontalAlignment === Text.AlignRight ? lyricLine.width - lyricLine.rightPadding : lyricLine.width / 2
                origin.y: lyricLine.height / 2
                xScale: lyricLine.shrink; yScale: lyricLine.shrink
            }
            opacity: on ? 1 : hov.hovered ? 0.8 : 0.45
            Behavior on shrink { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }
            Behavior on opacity { NumberAnimation { duration: 300 } }

            HoverHandler { id: hov; enabled: tap.enabled; cursorShape: Qt.PointingHandCursor } // a click plays from this line
            TapHandler {
                id: tap
                enabled: ly.synced && !ly.live && Sync.canControl
                onTapped: Player.seek(Math.max(0, (lyricLine.modelData.start - ly.offset) / 1000))
            }
        }
    }
    Empty {
        visible: !ly.loading && !ly.failed && ly.songId !== "" && ly.lines.length === 0 && (!ly.live || ly.lyState !== "")
        text: ly.lyState === "auth" ? qsTr("Parola gerekli") : ly.lyState === "off" ? qsTr("Sözler kapalı") : qsTr("Söz bulunamadı")
    }
    Loading { loading: ly.loading; failed: ly.failed; onRetry: { ly.forId = ""; ly.load() } }
}
