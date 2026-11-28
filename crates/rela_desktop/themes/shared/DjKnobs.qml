// The DJ's settings as the settings windows show them: option key, label, hint, range, unit, default and where it
// sits. The core (rela_core::dj::knobs) reads the same keys and keeps the defaults; a core test checks `def` against
// them. Android's copy is DjKnobs.kt.
pragma Singleton
import QtQuick

QtObject {
    // group: "pick" (the settings page); kind: "slider"; unit: "%"
    readonly property var knobs: [
        { key: "radioLanguage", label: qsTr("Dil bağlılığı"), unit: "%", from: 0, to: 100, step: 10, def: 80, group: "pick", kind: "slider",
          hint: qsTr("Çalan şarkının dilinde ne kadar kalınsın. Yüksekken Türkçe bir şarkıdan sonra Türkçe şarkılar gelir; 0'da Navidrome'un önerdiği gibi karışık.") },
        { key: "djSmooth", label: qsTr("Geçiş yumuşaklığı"), unit: "%", from: 0, to: 100, step: 10, def: 50, group: "pick", kind: "slider",
          hint: qsTr("Bir şarkıdan ötekine tempo ve enerji ne kadar az sıçrasın. Yüksekken sakin bir şarkının ardından birden hareketli bir şarkı gelmesi zorlaşır.") }
    ]
    // the entries of one settings page, in table order
    function of(group) { return knobs.filter(k => k.group === group) }
    // at the default: nothing to reset (an unset value is the default)
    function isDefault(k, v) { return v === undefined || v === k.def }
    // capitals for themes that write in them: Turkish i is İ (the UI is English only off a Turkish system)
    function upper(s) {
        s = s || ""
        return Qt.uiLanguage && !Qt.uiLanguage.startsWith("tr") ? s.toUpperCase() : s.replace(/i/g, "İ").toUpperCase()
    }
    // a knob's value as the settings show it
    function text(k, v) {
        if (k.unit === "%") return qsTr("%%1").arg(v) // Turkish puts the sign first, English after
        return String(v)
    }
}
