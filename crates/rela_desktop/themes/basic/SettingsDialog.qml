// The settings window: categories on the left, one page of switches and sliders per category.
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic
import "controls"
import QtQuick.Layouts
import QtQuick.Dialogs
import shared
import Rela

Dialog {
    id: d
    property var w // the window
    property string cat: "Genel"
    function show(c) { cat = c || "Genel"; open() }

    component LabeledSlider: ColumnLayout {
        id: ls
        property string label
        property string valueText
        property string hint
        property alias from: s.from
        property alias to: s.to
        property alias stepSize: s.stepSize
        property alias value: s.value
        property alias enabledSlider: s.enabled
        signal moved(real v)
        Layout.fillWidth: true
        spacing: 2
        RowLayout {
            Plain { text: ls.label; Layout.fillWidth: true }
            Plain { text: ls.valueText; color: ls.enabled ? palette.highlight : palette.windowText; font.weight: Font.DemiBold } // disabled: as faint as the label, not fainter
        }
        Slider { id: s; Layout.fillWidth: true; snapMode: Slider.SnapAlways; onMoved: ls.moved(value) }
        Hint { text: ls.hint }
    }
    // a color setting: the presets as dots, and a button for any color
    component ColorRow: RowLayout {
        id: cr
        required property string label
        required property string key
        required property color current
        required property var presets
        required property string prefix // object names: <prefix>Pick, <prefix>Swatch_<hex>
        Layout.fillWidth: true
        spacing: 8
        Plain { text: cr.label; Layout.fillWidth: true }
        Repeater {
            model: cr.presets
            delegate: AbstractButton {
                id: dot
                required property string modelData
                readonly property bool on: String(cr.current) === modelData
                objectName: cr.prefix + "Swatch_" + modelData
                implicitWidth: 26; implicitHeight: 26
                background: Rectangle {
                    radius: width / 2; color: dot.modelData
                    border.width: dot.on ? 2 : 1; border.color: dot.on ? dot.palette.highlight : dot.palette.mid
                }
                ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: modelData
                onClicked: Player.setOption(cr.key, modelData)
            }
        }
        Button { objectName: cr.prefix + "Pick"; text: qsTr("Seç…"); enabled: cr.enabled; onClicked: d.pickColor(cr.key, cr.current) }
    }
    property alias colorDialog: colorDlg
    function pickColor(key, c) { colorDlg.key = key; colorDlg.selectedColor = c; colorDlg.open() }
    ColorDialog {
        id: colorDlg
        property string key
        onAccepted: Player.setOption(key, String(selectedColor))
    }

    component ComboRow: RowLayout { // laid out like a SwitchRow, a combo box in place of the switch
        id: cr
        property string label
        property string hint
        property alias box: cb.objectName
        property alias model: cb.model
        property alias currentIndex: cb.currentIndex
        property alias displayText: cb.displayText
        property real boxWidth: cb.implicitWidth
        signal picked(int i)
        Layout.fillWidth: true
        ColumnLayout {
            Layout.fillWidth: true; spacing: 2
            Plain { text: cr.label }
            Hint { text: cr.hint }
        }
        ComboBox { id: cb; Layout.preferredWidth: cr.boxWidth; onActivated: i => cr.picked(i) }
    }
    component Page: ColumnLayout {
        required property string name
        visible: d.cat === name
        Layout.fillWidth: true
        spacing: 10
    }
    // One DJ setting: its name and value (accent when changed) with a one-value reset, then the control its kind asks
    // for. The rows under a switch hide while it is off.
    component DjKnob: ColumnLayout {
        id: kn
        required property var modelData
        readonly property var k: modelData
        readonly property var stored: Player.options[k.key]
        readonly property bool atDefault: DjKnobs.isDefault(k, stored)
        readonly property var cur: stored ?? k.def
        readonly property var steps: k.kind === "seg" ? Array.from({ length: (k.to - k.from) / k.step + 1 }, (_, i) => k.from + i * k.step) : []
        objectName: "knob_" + k.key
        visible: !k.under || Player.options[k.under] !== false
        enabled: Player.dj
        Layout.fillWidth: true
        spacing: 4
        signal moved(var v)
        onMoved: v => Player.setOption(k.key, v)
        RowLayout {
            Layout.fillWidth: true
            Plain { text: kn.k.label; Layout.fillWidth: true }
            Plain {
                visible: kn.k.kind !== "switch" && kn.k.kind !== "spin" // a number box shows its own value
                text: DjKnobs.text(kn.k, kn.cur)
                color: kn.atDefault ? palette.placeholderText : palette.highlight
                font.weight: Font.DemiBold
                font.features: { "tnum": 1 }
            }
            ToolButton {
                objectName: "reset_" + kn.k.key
                visible: !kn.atDefault
                text: "↺" // a glyph: some icon themes have no edit-undo
                ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: qsTr("Varsayılana dön")
                onClicked: Player.setOption(kn.k.key, kn.k.def)
            }
            Switch { visible: kn.k.kind === "switch"; checked: kn.cur !== false; onToggled: kn.moved(checked) }
        }
        Slider {
            visible: kn.k.kind === "slider"
            Layout.fillWidth: true
            from: kn.k.from; to: kn.k.to; stepSize: kn.k.step; snapMode: Slider.SnapAlways
            value: kn.cur
            onMoved: kn.moved(Math.round(value))
        }
        Flow { // a choice per button: segments and the memory presets
            visible: kn.k.kind === "seg" || kn.k.kind === "preset"
            Layout.fillWidth: true
            spacing: 6
            ButtonGroup { id: choices; exclusive: true }
            Repeater {
                model: kn.k.kind === "preset" ? kn.k.presets : kn.steps
                Button {
                    required property var modelData
                    text: DjKnobs.text(kn.k, modelData)
                    checkable: true
                    checked: kn.cur === modelData
                    ButtonGroup.group: choices
                    onClicked: kn.moved(modelData)
                }
            }
        }
        SpinBox {
            objectName: "spin_" + kn.k.key
            visible: kn.k.kind === "spin"
            Layout.alignment: Qt.AlignLeft
            from: kn.k.from; to: kn.k.to; stepSize: kn.k.step
            editable: true
            value: kn.cur
            textFromValue: v => DjKnobs.text(kn.k, v)
            validator: RegularExpressionValidator { regularExpression: /\d{0,4}\D*/ } // the number with the unit it shows; no digit while retyping it
            valueFromText: t => parseInt(t) || kn.k.from
            onValueModified: kn.moved(value)
        }
        Hint { text: kn.k.hint }
    }

    objectName: "settings"
    onAboutToShow: { Player.refreshAudioDevices() } // not opened: that waits for the style's opening animation
    anchors.centerIn: Overlay.overlay
    modal: true
    width: Math.min(960, d.w.width - 40); height: Math.min(680, d.w.height - 40)
    padding: 0
    contentItem: RowLayout {
        spacing: 0
        ListView {
            id: catList
            Layout.preferredWidth: 190; Layout.fillHeight: true
            Layout.topMargin: 16
            readonly property var icons: ({ "Genel": "configure", "Görünüm": "color-picker", "Çalma": "audio-volume-high", "DJ": "media-playlist-shuffle",
                                            "Önbellek": "drive-harddisk", "Klavye": "input-keyboard",
                                            "Scrobble": "view-statistics", "Hesap": "user-identity", "Hakkında": "help-about" })
            // the DJ's four pages sit under "DJ", indented and without an icon
            readonly property var subs: ["Seçim"]
            // the keys stay Turkish (d.cat, objectName, openSettings); qsTr shows them
            model: [QT_TR_NOOP("Genel"), QT_TR_NOOP("Görünüm"), QT_TR_NOOP("Çalma"), "DJ", QT_TR_NOOP("Seçim"),
                    QT_TR_NOOP("Önbellek"), QT_TR_NOOP("Klavye"), "Scrobble", QT_TR_NOOP("Hesap"), QT_TR_NOOP("Hakkında")]
            delegate: ItemDelegate {
                required property string modelData
                readonly property bool sub: catList.subs.indexOf(modelData) >= 0
                objectName: "cat_" + modelData
                width: ListView.view.width
                text: qsTr(modelData)
                icon.source: catList.icons[modelData] ? "icons/" + catList.icons[modelData] + ".svg" : ""
                leftPadding: sub ? 40 : 12
                spacing: 6 // Breeze's own; Fluent has none here
                highlighted: d.cat === modelData
                onClicked: d.cat = modelData
            }
        }
        ToolSeparator { orientation: Qt.Vertical; Layout.fillHeight: true }
        Flickable {
            id: settingsFlick
            Layout.fillWidth: true; Layout.fillHeight: true
            contentHeight: sc.implicitHeight + 48
            clip: true
            ScrollBar.vertical: ScrollBar {}
            ColumnLayout {
                id: sc
                x: 24; y: 16; width: settingsFlick.width - 48
                spacing: 10
                RowLayout {
                    PageTitle { text: qsTr(d.cat); Layout.fillWidth: true }
                    ToolButton { icon.source: "icons/window-close.svg"; onClicked: d.close() }
                }

                Page {
                    name: "Genel"
                    ComboRow {
                        label: qsTr("Tema")
                        hint: qsTr("Uygulamanın görünümü.")
                        box: "themeBox"
                        model: App.themeNames.map(n => App.themeTitles[n] || n)
                        currentIndex: App.themeNames.indexOf(Player.theme)
                        onPicked: i => Player.theme = App.themeNames[i]
                    }
                    SwitchRow {
                        visible: App.trayAvailable
                        label: qsTr("Sistem tepsisi")
                        hint: qsTr("Tepside simge durur; pencereyi kapatınca müzik durmaz. Çıkış: simgeye sağ tık. Kapalıyken pencereyi kapatmak uygulamadan çıkar.")
                        checked: Player.options.closeToTray === true
                        onToggled: on => Player.setOption("closeToTray", on)
                    }
                    LabeledSlider {
                        label: qsTr("Izgara boyutu")
                        valueText: qsTr("%1 px").arg(Player.options.gridSize || 172)
                        hint: qsTr("Albüm ve sanatçı kartlarının genişliği.")
                        from: 120; to: 260; stepSize: 10; value: Player.options.gridSize || 172
                        onMoved: v => Player.setOption("gridSize", v)
                    }
                    SwitchRow {
                        label: qsTr("Dalga formu")
                        hint: qsTr("Çalma çubuğunda şarkının dalga formu görünür. Kapalıyken düz çubuk görünür.")
                        checked: Player.options.waveform !== false
                        onToggled: on => Player.setOption("waveform", on)
                    }
                    SwitchRow {
                        enabled: Player.options.waveform !== false
                        label: qsTr("Renkli dalga formu")
                        hint: qsTr("Dalga formu, şarkının o anki sesine göre renklenir: bas kırmızı, orta yeşil, tiz mavi (moodbar). Renkleri re-with hesaplar.")
                        checked: Player.options.moodbar !== false
                        onToggled: on => Player.setOption("moodbar", on)
                    }
                    SwitchRow {
                        label: qsTr("Kayıplı kaynak uyarısı")
                        hint: qsTr("Kayıpsız bir dosyanın spektrumu kayıplı kodlamanın ya da yükseltmenin bıraktığı gibi kesikse, çalan şarkının bilgisinde yazar. Bu bir tahmindir: 320 kbps MP3 CD'den ayırt edilemez, bazı masterlar da kendiliğinden kesiktir.")
                        checked: Player.options.sourceCheck !== false
                        onToggled: on => Player.setOption("sourceCheck", on)
                    }
                }

                Page {
                    name: "Görünüm"
                    Hint {
                        Layout.fillWidth: true
                        text: qsTr("Zemin ve vurgu rengini seç. Yazı, yüzey ve çizgi renkleri bunlardan hesaplanır ve her seçimde okunur kalır.")
                    }
                    SwitchRow {
                        objectName: "systemColors"
                        label: qsTr("Sistem renklerini kullan")
                        hint: qsTr("Zemin ve vurgu sistem temasından gelir; sistem teması değişince uygulama da değişir.")
                        checked: Player.options.systemColors === true
                        onToggled: on => Player.setOption("systemColors", on)
                    }
                    ColorRow {
                        enabled: Player.options.systemColors !== true
                        label: qsTr("Zemin"); key: "themeBg"; prefix: "bg"
                        current: d.w.colors.window
                        presets: ["#111317", "#15110e", "#1a1020", "#0f1a14", "#f4f1ea"]
                    }
                    ColorRow {
                        enabled: Player.options.systemColors !== true
                        label: qsTr("Vurgu"); key: "themeAccent"; prefix: "accent"
                        current: Player.options.themeAccent || d.w.colors.defaultAccent
                        presets: ["#4fd1c5", "#f0a04b", "#e0607e", "#7aa2ff", "#9bd35a"]
                    }
                    SwitchRow {
                        objectName: "fromCover"
                        label: qsTr("Vurguyu kapaktan al")
                        hint: qsTr("Vurgu rengi çalan şarkının kapağından gelir. Kapak yoksa seçtiğin vurgu kullanılır.")
                        enabled: Player.options.systemColors !== true
                        checked: Player.options.accentFromCover === true
                        onToggled: on => Player.setOption("accentFromCover", on)
                    }
                    RowLayout {
                        Hint { text: qsTr("Renkleri ilk hâline getirir."); Layout.fillWidth: true }
                        Button {
                            objectName: "lookDefaults"
                            text: qsTr("Varsayılana dön"); icon.source: "icons/edit-undo.svg"
                            onClicked: {
                                Player.setOption("themeBg", String(d.w.colors.defaultBg))
                                Player.setOption("themeAccent", String(d.w.colors.defaultAccent))
                                Player.setOption("accentFromCover", false)
                                Player.setOption("systemColors", false)
                            }
                        }
                    }
                }

                Page {
                    name: "Çalma"
                    ComboRow {
                        readonly property var outputs: Util.outputs()
                        label: qsTr("Ses çıkışı")
                        hint: qsTr("Sesin çalacağı aygıt.")
                        box: "outputBox"
                        boxWidth: 300
                        model: outputs.map(o => o.description)
                        currentIndex: outputs.findIndex(o => o.name === (Player.options.audioDevice || "auto"))
                        displayText: currentIndex < 0 ? qsTr("Bağlı değil") : outputs[currentIndex].description
                        onPicked: i => Player.setOption("audioDevice", outputs[i].name)
                    }
                    LabeledSlider {
                        label: qsTr("Şarkı geçişi (crossfade)")
                        valueText: Player.crossfade ? qsTr("%1 sn").arg(Player.crossfade) : qsTr("Kapalı · gapless")
                        hint: Player.exclusive ? qsTr("Exclusive modda kapalı: ses kartını tek deck tutabilir.") : qsTr("0 = boşluksuz (gapless) ve bit-perfect geçiş.")
                        from: 0; to: 12; stepSize: 1; value: Player.crossfade
                        enabledSlider: !Player.exclusive && Sync.following === ""
                        onMoved: v => Player.crossfade = v
                    }
                    SwitchRow {
                        visible: Qt.platform.os === "windows"
                        label: qsTr("WASAPI Exclusive")
                        hint: qsTr("Ses kartını uygulamaya ayırır, Windows mikseri atlanır: bit-perfect.")
                        checked: Player.exclusive
                        onToggled: on => Player.exclusive = on
                    }
                    SwitchRow {
                        label: qsTr("Ses seviyesi eşitleme")
                        hint: qsTr("re-with'in ölçtüğü loudness ile şarkılar -18 LUFS hedefine çekilir; tepe payı yetmezse daha az yükseltilir. Albüm sırayla çalarken tek bir albüm kazancı kullanılır, şarkılar arasındaki fark korunur. Limiter yok, tepe noktası kırpılmaz.")
                        checked: Player.options.loudness !== false
                        onToggled: on => Player.setOption("loudness", on)
                    }
                    SwitchRow {
                        label: qsTr("Otomatik devam")
                        hint: qsTr("Kuyruk bitmeden benzer şarkılar eklenir. Nasıl seçileceğini DJ modu belirler.")
                        checked: Player.options.autoContinue === true
                        onToggled: on => Player.setOption("autoContinue", on)
                    }
                }

                Page {
                    name: "DJ"
                    SwitchRow {
                        label: qsTr("DJ modu")
                        hint: qsTr("Kapalıyken Navidrome'un benzer şarkıları olduğu gibi eklenir. Açıkken Navidrome'un benzerleri dil, tür ve geçişe göre yumuşakça yeniden sıralanır.")
                        checked: Player.dj
                        onToggled: on => Player.dj = on
                    }
                    RowLayout {
                        Hint { text: qsTr("DJ ayarlarını ilk hâline getirir."); Layout.fillWidth: true }
                        Button { text: qsTr("Varsayılanlara dön"); icon.source: "icons/edit-undo.svg"; onClicked: Player.resetDjSettings() }
                    }
                }

                Page {
                    name: "Seçim"
                    Repeater { model: DjKnobs.of("pick"); delegate: DjKnob {} }
                }

                Page {
                    name: "Önbellek"
                    Hint { text: qsTr("Dinlediğin ve sıradaki şarkılar diske iner. Sunucuya ulaşılamayınca uygulama son kuyrukla açılır, inen şarkılar çalar. Kendin atladığın bir şarkı bir kez çalarken, bir kez de önbellek için iner.") }
                    ComboRow {
                        label: qsTr("Boyut sınırı")
                        hint: qsTr("Dolunca en uzun süredir dinlenmeyen silinir.")
                        box: "cacheBox"
                        model: Util.cacheSizes.map(g => g ? qsTr("%1 GB").arg(g) : qsTr("Kapalı"))
                        currentIndex: Util.cacheSizes.indexOf(Player.options.offlineGb || 0)
                        onPicked: i => Player.setOption("offlineGb", Util.cacheSizes[i])
                    }
                    LabeledSlider {
                        label: qsTr("Önden inen")
                        enabled: Player.options.offlineGb > 0
                        valueText: qsTr("%n şarkı", "", Player.options.offlineAhead || 0)
                        hint: qsTr("Kuyrukta sıradaki kaç şarkı diskte hazır olsun.")
                        from: 0; to: 20; stepSize: 1; value: Player.options.offlineAhead || 0
                        onMoved: v => Player.setOption("offlineAhead", v)
                    }
                    RowLayout {
                        Plain { text: qsTr("Diskte: %1").arg(Util.dataSize(Player.cacheBytes)); Layout.fillWidth: true }
                        Button { text: qsTr("Temizle"); icon.source: "icons/edit-clear-all.svg"; enabled: Player.cacheBytes > 0; onClicked: Player.clearSongCache() }
                    }
                    Plain {
                        objectName: "packageStatus"
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        text: Player.packageComplete ? qsTr("re-with verileri: eşitlendi, %n şarkı.", "", Player.packageSongs)
                            : Player.packageSongs === 0 ? qsTr("re-with verileri: henüz eşitlenmedi.")
                            : qsTr("re-with verileri: yarım kaldı, %n şarkı. Kalanı sonraki eşitlemede gelir.", "", Player.packageSongs)
                    }
                    Hint { text: qsTr("Ses analizi ve ses seviyeleri re-with'ten iner ve diskte kalır. Dalga biçimlerinin en eskileri sınır dolunca silinir, şarkı çalınca yeniden iner. Şarkı önbelleğini temizlemek bunları silmez.") }
                }

                Page {
                    name: "Klavye"
                    Hint { text: qsTr("Değiştirmek için kısayola bas, sonra yeni tuşlara. Vazgeçmek: Esc.") }
                    Repeater {
                        model: Shortcuts.all
                        RowLayout {
                            id: keyRow
                            required property var modelData
                            Layout.fillWidth: true
                            ColumnLayout {
                                Layout.fillWidth: true; spacing: 2
                                Plain { text: keyRow.modelData.title; Layout.fillWidth: true }
                                Hint { visible: text !== ""; text: cap.problem; color: "#e5484d" }
                            }
                            KeyCapture { id: cap; action: keyRow.modelData.key }
                            Button {
                                objectName: "key_" + keyRow.modelData.key
                                Layout.preferredWidth: 160
                                text: cap.on ? qsTr("Tuşlara bas…") : Shortcuts.label(keyRow.modelData.key)
                                highlighted: cap.on
                                onClicked: cap.start()
                            }
                            ToolButton {
                                objectName: "reset_" + keyRow.modelData.key
                                icon.source: "icons/edit-undo.svg"
                                enabled: !!Player.options[keyRow.modelData.key]
                                onClicked: Player.setOption(keyRow.modelData.key, "")
                                ToolTip.visible: hovered; ToolTip.delay: 500; ToolTip.text: qsTr("Standart")
                            }
                        }
                    }
                }

                Page {
                    name: "Scrobble"
                    Hint { text: qsTr("Dinlediklerin Navidrome'a (ve sunucuda bağlıysa Last.fm / ListenBrainz'e) gider.") }
                    SwitchRow {
                        label: qsTr("Dinlenenleri gönder")
                        hint: qsTr("Şarkının yarısı (en fazla 4 dakikası) çalınca bir dinleme sayılır.")
                        checked: Player.options.scrobble === true
                        onToggled: on => Player.setOption("scrobble", on)
                    }
                    SwitchRow {
                        label: qsTr("Şimdi çalıyor bilgisini gönder")
                        hint: qsTr("Şarkı başlayınca sunucuya ne çaldığını bildirir.")
                        checked: Player.options.nowPlaying === true
                        onToggled: on => Player.setOption("nowPlaying", on)
                    }
                }

                Page {
                    name: "Hesap"
                    Hint { text: qsTr("%1 @ %2").arg(Player.user).arg(Player.setting("url")); elide: Text.ElideMiddle; wrapMode: Text.NoWrap }
                    Button { text: qsTr("Çıkış yap"); icon.source: "icons/system-log-out.svg"; onClicked: { d.close(); Player.logout() } }
                }

                Page {
                    name: "Hakkında"
                    Plain { text: "re-la"; font.weight: Font.DemiBold }
                    Hint { text: qsTr("Sürüm: %1").arg(App.version || qsTr("geliştirme")) } // App.version: empty in a local build
                    Hint { text: qsTr("Yapı tarihi: %1").arg(App.buildDate) }
                    SwitchRow {
                        visible: App.updatesItself
                        label: qsTr("Otomatik güncelleme")
                        hint: qsTr("Yeni sürüm GitHub'dan iner, re-la yeniden açılınca başlar.")
                        checked: Player.options.autoUpdate !== false
                        onToggled: on => Player.setOption("autoUpdate", on)
                    }
                }
            }
        }
    }
}
