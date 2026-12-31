// Basic theme: the same look on every platform. Qt Quick Controls' Basic style, never the system's; the colors come
// from the two the user picks (ThemeColors), the font (Inter) and the icons (Breeze) from this folder.
// A theme is this folder: Main.qml (window, toolbar, player bar) and one file per page and dialog.
// It only draws: what the pages load and do is in themes/shared (`import shared`), the same for every App.theme.
// Everything comes from the re-la singletons (Player, Sync, Subwave, App). Pages reach the window as ApplicationWindow.window.
import QtQuick
import QtQuick.Controls.Basic
import "controls"
import QtQuick.Layouts
import QtQuick.Dialogs
import QtCore
import shared
import Rela

ApplicationWindow {
    id: win
    width: Math.max(minimumWidth, geo.w); height: Math.max(minimumHeight, geo.h); minimumWidth: 1000; minimumHeight: 600
    visible: true
    visibility: geo.max ? Window.Maximized : Window.AutomaticVisibility
    WindowSize { id: geo; window: win } // kept between runs
    title: Player.station.id ? Player.station.name + " · re-la" : Player.current.title ? Player.current.title + " · " + Player.current.artist : "re-la"
    color: palette.window
    font.family: App.theme.font || Qt.application.font.family

    // ---------------------------------------------------------------- colors: the user's background and accent
    // with systemColors, the system's window and accent colors in place of the user's two (and following them live)
    readonly property bool systemColors: Player.options.systemColors === true
    SystemPalette { id: systemPalette }
    readonly property ThemeColors colors: ThemeColors {
        bg: win.systemColors ? String(systemPalette.window) : Player.options.themeBg
        accent: win.systemColors ? String(systemPalette.highlight) : Player.options.themeAccent
        fromCover: !win.systemColors && Player.options.accentFromCover === true // the system's accent wins; the choice is kept
        coverColor: coverTint.color
    }
    // the playing cover's color, read only while the accent follows it; a station without SUB/WAVE has no cover
    property alias coverTint: coverTint
    CoverColor {
        id: coverTint
        parent: win.contentItem
        source: !win.colors.fromCover ? "" : win.live ? Subwave.coverUrl
              : !Player.station.id && Player.current.coverArt ? "image://cover/" + Player.current.coverArt : ""
    }
    palette {
        window: colors.window; windowText: colors.fg; base: colors.surface; alternateBase: colors.surface2
        text: colors.fg; button: colors.surface2; buttonText: colors.fg; brightText: colors.fg
        placeholderText: colors.muted; highlight: colors.acc; highlightedText: colors.accentFg
        accent: colors.acc; link: colors.acc; linkVisited: colors.acc
        light: colors.mix(colors.window, colors.fg, 0.2); midlight: colors.line; mid: colors.line
        dark: colors.mix(colors.window, Qt.color("#000000"), 0.4); shadow: "#000000"
        toolTipBase: colors.surface2; toolTipText: colors.fg
        disabled.windowText: colors.muted; disabled.text: colors.muted; disabled.buttonText: colors.muted
    }

    readonly property bool usable: Player.online || Player.offline // offline: no server, but songs on disk
    readonly property bool hasSong: Player.current.id !== undefined
    readonly property bool live: !!Player.station.id && Subwave.active // a SUB/WAVE station is playing

    // ---------------------------------------------------------------- the queue at the right edge
    // Opens while the pointer rests at the edge and closes when it leaves the panel; pinned, it stays (and is saved).
    // Pinned, or on Now Playing, it takes its width from the pages; over the other pages it lies on top of them.
    // A SUB/WAVE station has no queue: the DJ picks.
    property bool queueHovered: false
    readonly property bool queueOpen: usable && !live && (Player.options.queuePinned === true || queueHovered)
    readonly property bool queuePushes: queueOpen && (Player.options.queuePinned === true || page === "nowplaying")
    readonly property real queueSpace: queuePushes ? 320 : 0
    // a popup open (dialog, menu): the edge opens nothing, and the panel stays while a menu from it is up
    function popupUp() {
        const kids = Overlay.overlay ? Overlay.overlay.children : []
        for (let i = 0; i < kids.length; i++) if (kids[i].visible) return true
        return false
    }
    function fmt(t) { t = Math.max(0, Math.floor(t || 0)); return Math.floor(t / 60) + ":" + String(t % 60).padStart(2, "0") }
    function tag(s) {
        if (!s || !s.suffix) return ""
        const t = s.suffix.toUpperCase()
        return s.bitDepth ? t + " " + s.bitDepth + "/" + (s.samplingRate / 1000) : t
    }

    // ---------------------------------------------------------------- pages and history
    Navigation {
        id: route
        loader: view; searchField: q
        onLoad: (file, props) => { view.setSource(file, props); fade.restart() }
    }
    property alias history: route.history // [{page, args}]
    property alias at: route.at
    readonly property bool canBack: route.canBack
    readonly property bool canForward: route.canForward
    readonly property string page: route.page
    function go(page, args) { route.go(page, args) }
    function back() { route.back() }
    function forward() { route.forward() }
    function reload() { route.reload() } // fresh from the server
    function toggle(page) { route.toggle(page) }
    readonly property string section: route.section
    function search(text) { route.search(text) }
    function start() { route.start() }
    Connections { target: Player; function onStatusChanged() { win.start() } }

    // short messages from pages ("Sıraya eklendi"), over the page; action: a button on it ("Geri al") that calls run
    readonly property string notice: toast.shown ? toast.text : ""
    function notify(text, action, run) { toast.show(text, action, run) }
    Connections { target: Player; function onRefused() { win.notify(Player.status) } }
    Connections {
        target: Sync
        function onListenerJoined(name) { win.notify(qsTr("%1 seni dinliyor").arg(name)) }
        function onListenerLeft(name) { win.notify(qsTr("%1 ayrıldı").arg(name)) }
    }
    // a name from the user (new / renamed playlist); cb(name) runs only for a non-empty name
    function askName(title, text, cb) { nameDialog.title = title; nameField.text = text; nameDialog.cb = cb; nameDialog.open() }
    function confirm(text, cb) { confirmDialog.text = text; confirmDialog.cb = cb; confirmDialog.open() }
    Dialog {
        id: nameDialog
        property var cb: null
        anchors.centerIn: Overlay.overlay; modal: true; width: 360
        standardButtons: Dialog.Ok | Dialog.Cancel
        onOpened: nameField.forceActiveFocus()
        onAccepted: if (nameField.text.trim()) cb(nameField.text.trim())
        TextField { id: nameField; anchors.left: parent.left; anchors.right: parent.right; onAccepted: nameDialog.accept() }
    }
    Dialog {
        id: confirmDialog
        property var cb: null
        property alias text: confirmLabel.text
        anchors.centerIn: Overlay.overlay; modal: true
        standardButtons: Dialog.Yes | Dialog.No
        onAccepted: cb()
        Plain { id: confirmLabel }
    }

    // ---------------------------------------------------------------- shared menu, track info, downloads
    // menu(kind, item, opts): the right-click menu of a song / album / artist / playlist at the cursor.
    // opts: queueIndex (a queue row), onRemove (a playlist row: "Playlist'ten çıkar")
    function menu(kind, item, opts) {
        opts = opts || {}
        itemMenu.kind = kind
        itemMenu.item = item
        itemMenu.queueIndex = opts.queueIndex === undefined ? -1 : opts.queueIndex
        itemMenu.removeFn = opts.onRemove || null
        const p = opts.at ? opts.at.mapToItem(contentItem, 24, opts.at.height) : null // in the window: a menu whose parent item goes with its page opens no more
        p ? itemMenu.popup(contentItem, p.x, p.y) : itemMenu.popup()
    }
    function info(id) { infoDialog.show(id) }
    function download(item, kind) {
        saveDialog.item = item
        saveDialog.selectedFile = saveDialog.currentFolder + "/" + Util.fileName(item, kind)
        saveDialog.open()
    }
    ItemMenu { id: itemMenu; w: win }
    InfoDialog { id: infoDialog }
    FileDialog {
        id: saveDialog
        property var item: null
        title: qsTr("İndir")
        fileMode: FileDialog.SaveFile
        currentFolder: StandardPaths.writableLocation(StandardPaths.DownloadLocation)
        onAccepted: Player.download(item.id, selectedFile)
    }

    // ---------------------------------------------------------------- toolbar
    header: ToolBar {
        id: bar
        visible: win.usable
        component Tool: ToolButton {
            property string tip
            display: AbstractButton.IconOnly
            text: tip // its name for a screen reader
            ToolTip.visible: hovered && tip !== ""; ToolTip.text: tip; ToolTip.delay: 500
        }
        component Nav: ToolButton {
            required property string target
            display: AbstractButton.IconOnly
            checked: win.section === target
            onClicked: win.go(target)
            ToolTip.visible: hovered && display === AbstractButton.IconOnly; ToolTip.text: text; ToolTip.delay: 500
        }
        // the page buttons sit at the window's centre; the side groups keep to their half
        readonly property real side: (width - nav.width) / 2 - 12
        RowLayout {
            anchors.left: parent.left; anchors.leftMargin: 6
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2
            Tool { icon.source: "icons/go-home.svg"; tip: qsTr("Ana sayfa"); checked: win.page === "home"; onClicked: win.go("home") }
            Tool { icon.source: "icons/go-previous.svg"; tip: qsTr("Geri"); enabled: win.canBack; onClicked: win.back() }
            Tool { icon.source: "icons/go-next.svg"; tip: qsTr("İleri"); enabled: win.canForward; onClicked: win.forward() }
            Tool { icon.source: "icons/view-refresh.svg"; tip: qsTr("Yenile"); onClicked: win.reload() }
        }
        Row {
            id: nav
            objectName: "nav"
            anchors.centerIn: parent
            spacing: 2
            Nav { target: "nowplaying"; icon.source: "icons/audio-headphones.svg"; text: qsTr("Şimdi çalan") }
            Nav { target: "favorites"; icon.source: "icons/love.svg"; text: qsTr("Favoriler") }
            Nav { target: "albums"; icon.source: "icons/media-optical-audio.svg"; text: qsTr("Albümler") }
            Nav { target: "artists"; icon.source: "icons/view-media-artist.svg"; text: qsTr("Sanatçılar") }
            Nav { target: "genres"; icon.source: "icons/view-media-genre.svg"; text: qsTr("Türler") }
            Nav { target: "playlists"; icon.source: "icons/view-media-playlist.svg"; text: qsTr("Playlist'ler") }
            Nav { target: "tracks"; icon.source: "icons/view-media-track.svg"; text: qsTr("Tüm parçalar") }
            Nav { target: "radio"; icon.source: "icons/radio.svg"; text: qsTr("Radyo") }
        }
        RowLayout {
            anchors.right: parent.right; anchors.rightMargin: 6
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, bar.side)

            spacing: 2
            SearchBox {
                id: q
                objectName: "search"
                Layout.fillWidth: true; Layout.preferredWidth: 240; Layout.minimumWidth: 80
                placeholderText: qsTr("Şarkı, sanatçı, albüm ara…")
                onTextEdited: searchTimer.restart()
                onAccepted: { searchTimer.stop(); win.search(text) }
                onEnded: { searchTimer.stop(); route.endSearch() }
            }
            Timer { id: searchTimer; interval: 300; onTriggered: win.search(q.text) }
            // listening together: who we follow (click leaves), or how many are online (relay not reachable: hidden)
            ToolButton {
                visible: Sync.available
                Layout.maximumWidth: 220
                text: Sync.following ? qsTr("%1 ile dinliyorsun").arg(Sync.following)
                    : Sync.listeners.length ? qsTr("%n kişi seni dinliyor", "", Sync.listeners.length)
                    : Sync.users.length ? qsTr("%n kişi çevrimiçi", "", Sync.users.length) : qsTr("Yalnız")
                font.weight: Sync.listeners.length ? Font.DemiBold : Font.Normal
                onClicked: win.openTogether()
            }
            Tool { icon.source: "icons/configure.svg"; tip: qsTr("Ayarlar"); onClicked: win.openSettings("Genel") }
        }
    }

    // ---------------------------------------------------------------- player bar
    footer: ToolBar {
        id: playerBar
        visible: win.usable
        implicitHeight: 80
        RowLayout {
            id: playerRow
            anchors.fill: parent
            anchors.leftMargin: 10; anchors.rightMargin: 10
            spacing: 16

            RowLayout {
                Layout.preferredWidth: 350; Layout.maximumWidth: 350; Layout.minimumWidth: 240
                spacing: 10
                Cover {
                    Layout.preferredWidth: 56; Layout.preferredHeight: 56
                    radius: 8
                    art: Player.station.id ? "" : Player.current.coverArt || ""
                    url: win.live ? Subwave.coverUrl : ""
                    TapHandler { onTapped: win.toggle("nowplaying") }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    RowLayout {
                        spacing: 0
                        Plain {
                            Layout.fillWidth: true; Layout.maximumWidth: Math.ceil(implicitWidth) // layouts round down; a fractional width would elide the last letter
                            elide: Text.ElideRight; font.weight: Font.DemiBold
                            text: win.live && Subwave.now.title ? Subwave.now.title : Player.station.id ? Player.station.name : Player.current.title || qsTr("Çalan bir şey yok")
                        }
                        ToolButton {
                            objectName: "songMenu"
                            visible: !Player.station.id && win.hasSong
                            text: "⋮"; implicitWidth: 24; implicitHeight: 24
                            onClicked: win.menu("song", Player.current, { queueIndex: Player.index })
                        }
                        Item { Layout.fillWidth: true }
                    }
                    Plain { visible: !!Player.station.id; text: qsTr("● Canlı"); color: "#e5484d" }
                    Plain { Layout.fillWidth: true; elide: Text.ElideRight; visible: win.live; text: Subwave.now.artist || "" }
                    Link {
                        Layout.fillWidth: true
                        visible: !Player.station.id
                        text: Player.current.artist || ""
                        active: !!Player.current.artistId
                        onActivated: win.go("artist", { id: Player.current.artistId })
                    }
                    Link {
                        Layout.fillWidth: true
                        text: Player.current.album || ""
                        color: palette.placeholderText
                        visible: !Player.station.id
                        active: !!Player.current.albumId
                        onActivated: win.go("album", { id: Player.current.albumId })
                    }
                }
            }

            ColumnLayout {
                id: middleColumn
                Layout.fillWidth: true
                Layout.preferredWidth: 1 // takes what the sides leave, whatever the seek row holds: the volume slider must not move
                Layout.minimumWidth: transport.implicitWidth // never narrower than the buttons: the left column gives way instead
                spacing: 0
                RowLayout {
                    id: transport
                    objectName: "transport"
                    Layout.alignment: Qt.AlignHCenter
                    ToolButton {
                        objectName: "shuffle"
                        icon.source: "icons/media-playlist-shuffle.svg"
                        checkable: true; checked: Player.shuffle
                        enabled: Sync.canControl && !Player.station.id
                        onClicked: Player.shuffle = !Player.shuffle
                        ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: qsTr("Karıştır")
                    }
                    Tool { icon.source: "icons/media-skip-backward.svg"; tip: qsTr("Önceki"); enabled: Sync.canControl && !Player.station.id; onClicked: Player.prev() }
                    Tool {
                        tip: Player.playing ? qsTr("Duraklat") : qsTr("Çal")
                        icon.source: Player.playing ? "icons/media-playback-pause.svg" : "icons/media-playback-start.svg"
                        icon.width: 32; icon.height: 32
                        enabled: Sync.canControl
                        onClicked: Player.toggle()
                    }
                    Tool { icon.source: "icons/media-skip-forward.svg"; tip: qsTr("Sonraki"); enabled: Sync.canControl && !Player.station.id; onClicked: Player.next() }
                    ToolButton {
                        objectName: "repeat"
                        icon.source: Player.repeat === 2 ? "icons/media-playlist-repeat-song.svg" : "icons/media-playlist-repeat.svg"
                        checkable: true; checked: Player.repeat > 0
                        enabled: Sync.canControl && !Player.station.id
                        onClicked: Player.repeat = (Player.repeat + 1) % 3
                        ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: Player.repeat === 2 ? qsTr("Tekrar (tek şarkı)") : qsTr("Tekrar")
                    }
                }
                RowLayout { // SUB/WAVE: how far into the track the station is (read only, there is no seek in a stream)
                    readonly property real total: Subwave.now.duration || 0
                    readonly property real done: total > 0 ? Math.min(Subwave.elapsedMs / 1000, total) : Subwave.elapsedMs / 1000
                    visible: win.live
                    Layout.preferredHeight: 28
                    Plain { text: win.fmt(parent.done); color: palette.placeholderText; font.features: { "tnum": 1 } }
                    ProgressBar { Layout.fillWidth: true; visible: parent.total > 0; from: 0; to: Math.max(1, parent.total); value: parent.done }
                    Item { Layout.fillWidth: true; visible: parent.total <= 0 }
                    Plain { visible: parent.total > 0; text: win.fmt(parent.total); color: palette.placeholderText; font.features: { "tnum": 1 } }
                }
                Item { visible: !!Player.station.id && !win.live; Layout.fillWidth: true; Layout.preferredHeight: 28 } // a stream without a timeline keeps the row's height
                RowLayout {
                    visible: !Player.station.id // a live stream has no timeline
                    Plain { text: win.fmt(seek.pressed ? seek.value : Player.position); color: palette.placeholderText; font.features: { "tnum": 1 } }
                    Item {
                        id: seekArea
                        readonly property bool wave: Player.options.waveform !== false && Player.waveform.length > 0
                        Layout.fillWidth: true; implicitHeight: Math.max(28, seek.implicitHeight)
                        // the waveform in the place of the slider's track; the handle stays as it is
                        Wave { anchors.fill: parent; anchors.margins: 4; anchors.leftMargin: seek.leftPadding; anchors.rightMargin: seek.rightPadding; visible: seekArea.wave; levels: Player.waveform; rms: Player.waveformRms; mood: Player.options.moodbar !== false ? Player.waveformMood : []; value: (seek.handle.x + seek.handle.width / 2 - x) / width }
                        Slider {
                            id: seek
                            anchors.fill: parent
                            background.visible: !seekArea.wave
                            enabled: Sync.canControl && win.hasSong
                            from: 0; to: Math.max(1, Player.duration)
                            onPressedChanged: if (!pressed) Player.seek(value)
                            Keys.onLeftPressed: Util.seekBy(-5)
                            Keys.onRightPressed: Util.seekBy(5)
                            SeekTip { seek: seek; fmt: win.fmt }
                        }
                    }
                    Binding { target: seek; property: "value"; value: Player.position; when: !seek.pressed; restoreMode: Binding.RestoreNone }
                    Plain { text: win.fmt(Player.duration); color: palette.placeholderText; font.features: { "tnum": 1 } }
                }
            }

            ColumnLayout {
                Layout.preferredWidth: 350; Layout.maximumWidth: 350; Layout.minimumWidth: 240 // as wide as the left side: the transport stays centered
                spacing: 0
                RowLayout {
                    Layout.alignment: Qt.AlignRight
                    ToolButton {
                        text: "DJ"; checkable: true; checked: Player.dj
                        onToggled: Player.dj = checked
                        ToolTip.visible: hovered; ToolTip.delay: 500
                        ToolTip.text: qsTr("Açıkken dil ve tür ağırlıklarıyla seçer; kapalıyken Navidrome'un benzer şarkıları")
                    }
                    ToolButton { // SUB/WAVE: heart the track on air
                        objectName: "swHeart"
                        visible: win.live && Subwave.likeEnabled
                        enabled: !Subwave.liked && Subwave.likeBlockedMs === 0
                        text: Subwave.liked ? "♥" : "♡"
                        font.pointSize: Qt.application.font.pointSize * 1.3
                        ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: Subwave.liked ? qsTr("Beğendin") : qsTr("Beğen")
                        onClicked: Subwave.like()
                    }
                    Tool { // the same as the panel's own pin: the way to the queue for who has not met the window's edge
                        objectName: "queueButton"
                        visible: !win.live
                        checkable: true; checked: Player.options.queuePinned === true
                        icon.source: "icons/view-media-queue.svg"
                        tip: qsTr("Sıra")
                        onToggled: Player.setOption("queuePinned", checked)
                    }
                    Tool {
                        objectName: "mute"
                        icon.source: Player.volume > 0 ? "icons/audio-volume-high.svg" : "icons/audio-volume-muted.svg"
                        tip: Player.volume > 0 ? qsTr("Sesi kapat") : qsTr("Sesi aç")
                        onClicked: Util.mute()
                    }
                    Slider { objectName: "volume"; Layout.preferredWidth: 100; from: 0; to: 100; stepSize: 5; wheelEnabled: true; value: Player.volume; onMoved: Player.volume = value
                        ToolTip.visible: hovered || pressed; ToolTip.text: qsTr("%%1").arg(Math.round(Player.volume)); ToolTip.delay: pressed ? 0 : 500 }
                }
                Plain {
                    objectName: "status"
                    Layout.fillWidth: true; horizontalAlignment: Text.AlignRight; elide: Text.ElideLeft
                    text: Player.status; color: palette.placeholderText
                    font.pointSize: Qt.application.font.pointSize * 0.8
                }
            }
        }
    }

    // ---------------------------------------------------------------- pages
    Rectangle {
        anchors.fill: parent
        color: palette.window
        visible: win.usable
        anchors.rightMargin: win.queueSpace
        // the playing song on the left of every page but Now Playing, which is that song already
        NowPanel {
            id: nowPanel
            visible: win.page !== "nowplaying"
            anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
            width: visible ? Math.round(Math.min(380, Math.max(280, win.width * 0.26))) : 0
        }
        Loader {
            id: view
            anchors { left: nowPanel.right; leftMargin: nowPanel.visible ? 8 : 0; right: parent.right; top: parent.top; bottom: parent.bottom }
            NumberAnimation on opacity { id: fade; from: 0; to: 1; duration: 120; running: false }
        }
        TapHandler {
            acceptedButtons: Qt.BackButton | Qt.ForwardButton
            onTapped: (point, button) => button === Qt.BackButton ? win.back() : win.forward()
        }
    }

    Item {
        objectName: "queueEdge"
        anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
        width: 8
        visible: win.usable && !win.live && !win.queueOpen
        HoverHandler { id: edgeHover; onHoveredChanged: hovered ? edgeTimer.restart() : edgeTimer.stop() }
        Timer {
            id: edgeTimer
            interval: 150
            // a held button: dragging a scroll bar along the edge, not asking for the queue
            onTriggered: if (edgeHover.hovered && edgeHover.point.pressedButtons === Qt.NoButton && !win.popupUp()) win.queueHovered = true
        }
    }
    QueuePanel {
        id: queuePanel
        w: win
        width: 320; height: parent.height
        x: win.queueOpen ? parent.width - width : parent.width
        Behavior on x { NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
        visible: x < parent.width
        z: 2
        onPointerInChanged: pointerIn ? queueCloser.stop() : queueCloser.restart()
    }
    onQueueHoveredChanged: if (queueHovered && !queuePanel.pointerIn) queueCloser.restart() // opened, the pointer may never come in
    Timer {
        id: queueCloser
        interval: 300
        onTriggered: {
            if (queuePanel.pointerIn) return
            if (win.popupUp()) restart()
            else win.queueHovered = false
        }
    }

    Item { // over the page, not over what lies beside it
        x: view.x; y: view.y; width: view.width; height: view.height
        Toast { id: toast }
    }

    // ---------------------------------------------------------------- login
    Pane {
        anchors.centerIn: parent
        width: 400
        visible: !win.usable
        padding: 32
        ColumnLayout {
            anchors.fill: parent
            spacing: 12
            Plain { text: "re-la"; font.pointSize: Qt.application.font.pointSize * 2.2; font.weight: Font.Bold }
            Plain { text: qsTr("Navidrome üzerinden birlikte, kayıpsız dinle."); color: palette.placeholderText; Layout.bottomMargin: 10 }
            // the form is the app's own window; here the connection's status (with retries) and a way out
            BusyIndicator { Layout.alignment: Qt.AlignHCenter; running: Player.connecting; visible: running }
            Button {
                Layout.fillWidth: true; Layout.topMargin: 6
                highlighted: !Player.signedIn // while connecting this is "Vazgeç": a hanging connect can be abandoned

                text: Player.signedIn ? qsTr("Vazgeç") : qsTr("Giriş yap")
                onClicked: Player.signedIn ? Player.logout() : App.openLogin()
            }
            Plain {
                text: Player.status
                color: Player.loginFailed ? "#e5484d" : palette.placeholderText
                wrapMode: Text.WordWrap; Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter
            }
        }
    }

    // ---------------------------------------------------------------- settings and listening together (the top bar opens them)
    property alias settingsDialog: settingsDialog
    property alias togetherDialog: togetherDialog
    function openSettings(c) { settingsDialog.show(c) }
    function openTogether() { togetherDialog.show() }
    SettingsDialog {
        id: settingsDialog
        w: win
        ownPages: [{ key: "Görünüm", title: qsTr("Görünüm"), icon: "color-picker" }]
        LookPage { w: win }
    }
    TogetherDialog { id: togetherDialog; w: win }

    // --settings opens the panel at start (handy while designing a theme with --demo)
    // Plain items (Rectangle, Text) take the system palette, controls the window's: the window's colors go to the
    // parts that sit beside the content (header, footer, popups), so all match.
    function followStyle(item) {
        for (const group of ["active", "inactive", "disabled"])
            for (const role of ["window", "windowText", "base", "alternateBase", "text", "placeholderText", "button", "buttonText",
                                "brightText", "highlight", "highlightedText", "link", "linkVisited", "light", "midlight",
                                "mid", "dark", "shadow", "toolTipBase", "toolTipText", "accent"])
                item.palette[group][role] = Qt.binding(() => win.palette[group][role])
    }
    Component.onCompleted: {
        Util.plainTips(ToolTip.toolTip)
        for (const item of [contentItem, header, footer, Overlay.overlay]) followStyle(item) // header, footer, popups sit beside the content
        geo.ready = true
        start()
        if (Qt.application.arguments.indexOf("--settings") >= 0) openSettings("Genel")
    }
    Shortcut { sequences: Shortcuts.sequences("keyToggle"); onActivated: Player.toggle() }
    Shortcut { sequences: Shortcuts.sequences("keySearch"); onActivated: { q.forceActiveFocus(Qt.ShortcutFocusReason); q.selectAll() } }
    Shortcut { sequences: Shortcuts.sequences("keyNext"); onActivated: Player.next() }
    Shortcut { sequences: Shortcuts.sequences("keyPrev"); onActivated: Player.prev() }
    Shortcut { sequences: Shortcuts.sequences("keySeekForward"); onActivated: Util.seekBy(5) }
    Shortcut { sequences: Shortcuts.sequences("keySeekBack"); onActivated: Util.seekBy(-5) }
    Shortcut { sequences: Shortcuts.sequences("keyVolumeUp"); onActivated: Util.volumeBy(5) }
    Shortcut { sequences: Shortcuts.sequences("keyVolumeDown"); onActivated: Util.volumeBy(-5) }
    Shortcut { sequences: Shortcuts.sequences("keyMute"); onActivated: Util.mute() }
    Shortcut { sequences: Shortcuts.sequences("keyBack"); onActivated: win.back() }
    Shortcut { sequences: Shortcuts.sequences("keyForward"); onActivated: win.forward() }
}
