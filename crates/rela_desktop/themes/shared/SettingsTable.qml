// The settings window's contents, for every theme: its pages, and each page's rows with their texts, limits and what
// they read and set. A theme draws one row per `kind` and nothing else, so a new setting is one entry here.
//
// Every row has kind, label, name (an object name; "" for none), hint(), shown() and on() (false: greyed out). Those
// with a value have get() and set(v). By kind:
//   switch   danger: a warning colour while it is on
//   slider   from, to, step, text(v); reset: the value "back to default" sets (undefined: no such button)
//   preset   choices() as [{value, text, name}], text(v), reset: a button per choice. name: true for a name, which is not
//            Turkish: a theme in capitals leaves its i alone
//   choice   the same choices, one of a longer list; missing: shown when the value is none of them; wide: long names
//   action   a button at the row's end: button, icon, run(dialog); text() or hint() says what it is about
//   note     hint() alone
//   info     text(); strong: not faint; address: one line, as it is (no capitals)
//   title    label alone
//   key      a keyboard shortcut (Shortcuts, KeyCapture): key, label
// They are functions, so a binding that calls one follows what it reads: the rows themselves never change, and a slider
// keeps its handle while its value does. A row for a thing the theme does not draw is left out by its key.
pragma Singleton
import QtQuick
import Rela

QtObject {
    // key: Turkish in every language (openSettings, object names). sub: listed under the page before it, without an icon.
    readonly property var pages: [
        { key: "Genel", title: qsTr("Genel"), icon: "configure" },
        { key: "Çalma", title: qsTr("Çalma"), icon: "audio-volume-high" },
        { key: "DJ", title: "DJ", icon: "media-playlist-shuffle" },
        { key: "Seçim", title: qsTr("Seçim"), icon: "", sub: true },
        { key: "Önbellek", title: qsTr("Önbellek"), icon: "drive-harddisk" },
        { key: "Klavye", title: qsTr("Klavye"), icon: "input-keyboard" },
        { key: "Scrobble", title: "Scrobble", icon: "view-statistics" },
        { key: "Hesap", title: qsTr("Hesap"), icon: "user-identity" },
        { key: "Hakkında", title: qsTr("Hakkında"), icon: "help-about" }
    ]
    function rows(page) { return _rows[page] || [] }

    function _row(kind, o) {
        const hint = o.hint
        return Object.assign({ kind: kind, key: "", name: "", label: "", text: () => "", shown: () => true, on: () => true }, o,
                             { hint: typeof hint === "function" ? hint : () => hint || "" })
    }
    // a row for one of Player.options; def: the core's default (a core test compares them)
    function _option(kind, key, def, o) {
        return _row(kind, Object.assign({ key: key, get: () => Player.options[key] ?? def, set: v => Player.setOption(key, v) }, o))
    }
    readonly property var _rows: ({
        "Genel": [
            _row("choice", { key: "theme", name: "theme", label: qsTr("Tema"), hint: qsTr("Uygulamanın görünümü."),
                choices: () => App.themeNames.map(n => ({ value: n, text: App.themeTitles[n] || n, name: true })),
                get: () => Player.theme, set: v => Player.theme = v }),
            _option("switch", "closeToTray", false, { label: qsTr("Sistem tepsisi"), shown: () => App.trayAvailable,
                hint: qsTr("Tepside simge durur; pencereyi kapatınca müzik durmaz. Çıkış: simgeye sağ tık. Kapalıyken pencereyi kapatmak uygulamadan çıkar.") }),
            _option("slider", "gridSize", 172, { label: qsTr("Izgara boyutu"), hint: qsTr("Albüm ve sanatçı kartlarının genişliği."),
                from: 120, to: 260, step: 10, text: v => qsTr("%1 px").arg(v) }),
            _option("switch", "waveform", true, { label: qsTr("Dalga formu"),
                hint: qsTr("Çalma çubuğunda şarkının dalga formu görünür. Kapalıyken düz çubuk görünür.") }),
            _option("switch", "moodbar", true, { label: qsTr("Renkli dalga formu"), on: () => Player.options.waveform !== false,
                hint: qsTr("Dalga formu, şarkının o anki sesine göre renklenir: bas kırmızı, orta yeşil, tiz mavi (moodbar). Renkleri re-with hesaplar.") }),
            _option("switch", "sourceCheck", true, { label: qsTr("Kayıplı kaynak uyarısı"),
                hint: qsTr("Kayıpsız bir dosyanın spektrumu kayıplı kodlamanın ya da yükseltmenin bıraktığı gibi kesikse, çalan şarkının bilgisinde yazar. Bu bir tahmindir: 320 kbps MP3 CD'den ayırt edilemez, bazı masterlar da kendiliğinden kesiktir.") })
        ],
        "Çalma": [
            _option("choice", "audioDevice", "auto", { name: "output", label: qsTr("Ses çıkışı"), hint: qsTr("Sesin çalacağı aygıt."),
                choices: () => Util.outputs().map(o => ({ value: o.name, text: o.description, name: o.name !== "auto" })), missing: qsTr("Bağlı değil"), wide: true }),
            _row("slider", { key: "crossfade", label: qsTr("Şarkı geçişi (crossfade)"), from: 0, to: 12, step: 1,
                hint: () => Player.exclusive ? qsTr("Exclusive modda kapalı: ses kartını tek deck tutabilir.") : qsTr("0 = boşluksuz (gapless) ve bit-perfect geçiş."),
                on: () => !Player.exclusive && Sync.following === "",
                text: v => v ? qsTr("%1 sn").arg(v) : qsTr("Kapalı · gapless"),
                get: () => Player.crossfade, set: v => Player.crossfade = v }),
            _row("switch", { key: "exclusive", label: qsTr("WASAPI Exclusive"), danger: true, shown: () => Qt.platform.os === "windows",
                hint: qsTr("Ses kartını uygulamaya ayırır, Windows mikseri atlanır: bit-perfect."),
                get: () => Player.exclusive, set: v => Player.exclusive = v }),
            _option("switch", "loudness", true, { label: qsTr("Ses seviyesi eşitleme"),
                hint: qsTr("re-with'in ölçtüğü loudness ile şarkılar -18 LUFS hedefine çekilir; tepe payı yetmezse daha az yükseltilir. Albüm sırayla çalarken tek bir albüm kazancı kullanılır, şarkılar arasındaki fark korunur. Limiter yok, tepe noktası kırpılmaz.") }),
            _option("switch", "autoContinue", true, { label: qsTr("Otomatik devam"),
                hint: qsTr("Kuyruk bitmeden benzer şarkılar eklenir. Nasıl seçileceğini DJ modu belirler.") })
        ],
        "DJ": [
            _row("switch", { key: "dj", label: qsTr("DJ modu"), get: () => Player.dj, set: v => Player.dj = v,
                hint: qsTr("Kapalıyken Navidrome'un benzer şarkıları olduğu gibi eklenir. Açıkken Navidrome'un benzerleri dil, tür ve geçişe göre yumuşakça yeniden sıralanır.") }),
            _row("action", { hint: qsTr("DJ ayarlarını ilk hâline getirir."), button: qsTr("Varsayılanlara dön"), icon: "edit-undo",
                run: () => Player.resetDjSettings() })
        ],
        "Seçim": DjKnobs.of("pick").map(k => _option(k.kind, k.key, k.def, { name: "knob_" + k.key, label: k.label, hint: k.hint,
            on: () => Player.dj, from: k.from, to: k.to, step: k.step, reset: k.def, text: v => DjKnobs.text(k, v),
            choices: () => k.presets.map(p => ({ value: p, text: DjKnobs.text(k, p) })) })),
        "Önbellek": [
            _row("note", { hint: qsTr("Dinlediğin ve sıradaki şarkılar diske iner. Sunucuya ulaşılamayınca uygulama son kuyrukla açılır, inen şarkılar çalar. Kendin atladığın bir şarkı bir kez çalarken, bir kez de önbellek için iner.") }),
            _option("choice", "offlineGb", 0, { name: "cache", label: qsTr("Boyut sınırı"), hint: qsTr("Dolunca en uzun süredir dinlenmeyen silinir."),
                choices: () => Util.cacheSizes.map(g => ({ value: g, text: g ? qsTr("%1 GB").arg(g) : qsTr("Kapalı") })) }),
            _option("slider", "offlineAhead", 3, { label: qsTr("Önden inen"), hint: qsTr("Kuyrukta sıradaki kaç şarkı diskte hazır olsun."),
                on: () => Player.options.offlineGb > 0, from: 0, to: 20, step: 1, text: v => qsTr("%n şarkı", "", v) }),
            _row("action", { text: () => qsTr("Diskte: %1").arg(Util.dataSize(Player.cacheBytes)), button: qsTr("Temizle"), icon: "edit-clear-all",
                on: () => Player.cacheBytes > 0, run: () => Player.clearSongCache() }),
            _row("info", { name: "packageStatus", strong: true,
                text: () => Player.packageComplete ? qsTr("re-with verileri: eşitlendi, %n şarkı.", "", Player.packageSongs)
                    : Player.packageSongs === 0 ? qsTr("re-with verileri: henüz eşitlenmedi.")
                    : qsTr("re-with verileri: yarım kaldı, %n şarkı. Kalanı sonraki eşitlemede gelir.", "", Player.packageSongs) }),
            _row("note", { hint: qsTr("Ses analizi ve ses seviyeleri re-with'ten iner ve diskte kalır. Dalga biçimlerinin en eskileri sınır dolunca silinir, şarkı çalınca yeniden iner. Şarkı önbelleğini temizlemek bunları silmez.") })
        ],
        "Klavye": [
            _row("note", { hint: qsTr("Değiştirmek için kısayola bas, sonra yeni tuşlara. Vazgeçmek: Esc.") })
        ].concat(Shortcuts.all.map(a => _row("key", { key: a.key, label: a.title }))),
        "Scrobble": [
            _row("note", { hint: qsTr("Dinlediklerin Navidrome'a (ve sunucuda bağlıysa Last.fm / ListenBrainz'e) gider.") }),
            _option("switch", "scrobble", true, { label: qsTr("Dinlenenleri gönder"),
                hint: qsTr("Şarkının yarısı (en fazla 4 dakikası) çalınca bir dinleme sayılır.") }),
            _option("switch", "nowPlaying", true, { label: qsTr("Şimdi çalıyor bilgisini gönder"),
                hint: qsTr("Şarkı başlayınca sunucuya ne çaldığını bildirir.") }),
            _option("switch", "discord", false, { label: qsTr("Discord'da göster"),
                hint: qsTr("Çalan şarkı, bu bilgisayarda açık olan Discord'da görünür. Kapak bağlantısı sunucunun adresini içerir. Sunucuda Discord eklentisi de açıksa şarkı iki kez görünebilir.") })
        ],
        "Hesap": [
            _row("info", { text: () => qsTr("%1 @ %2").arg(Player.user).arg(Player.setting("url")), address: true }),
            _row("action", { button: qsTr("Çıkış yap"), icon: "system-log-out", run: d => { d.close(); Player.logout() } })
        ],
        "Hakkında": [
            _row("title", { label: "re-la" }),
            _row("info", { text: () => qsTr("Sürüm: %1").arg(App.version || qsTr("geliştirme")) }), // no version: a local build
            _row("info", { text: () => qsTr("Yapı tarihi: %1").arg(App.buildDate) }),
            // the app's own window changes it: no theme may
            _row("action", { key: "autoUpdate", name: "updates", shown: () => App.updatesItself, button: qsTr("Değiştir…"), icon: "configure",
                text: () => Player.options.autoUpdate === false ? qsTr("Otomatik güncelleme kapalı") : qsTr("Otomatik güncelleme açık"),
                run: () => App.openUpdates() })
        ]
    })
}
