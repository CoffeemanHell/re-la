package app.rela.ui.library

import app.rela.R
import app.rela.plural
import app.rela.str

/**
 * A DJ setting: option key (the core's rela_core::dj::knobs keeps its default), label, hint, range, unit, default, the
 * settings page it sits on, its control kind, and the switch above it ([under]) when it has one.
 */
data class Knob(
    val key: String, val label: Int, val hint: Int, val unit: Unit, val from: Int, val to: Int, val step: Int,
    val def: Int, val group: Group, val kind: Kind, val under: String? = null, val presets: List<Int> = emptyList(),
) {
    enum class Unit { PERCENT, DAYS, SECONDS, MINUTES, SONGS, NUMBER }
    enum class Group { PICK, SKIPS, MEMORY, FINE }
    enum class Kind { SLIDER, SEG, SPIN, PRESET }
}

/** An on/off option (default on) that heads its page; the knobs under it hide while it is off. */
data class DjSwitch(val key: String, val label: Int, val hint: Int, val group: Knob.Group)

/** The DJ settings in page order; the switches are in [djSwitches]. Every default is checked against the core. */
val djKnobs = listOf(
    Knob("radioLanguage", R.string.language_affinity, R.string.dj_language_hint, Knob.Unit.PERCENT, 0, 100, 10, def = 80, group = Knob.Group.PICK, kind = Knob.Kind.SLIDER),
    Knob("djSmooth", R.string.dj_smooth, R.string.dj_smooth_hint, Knob.Unit.PERCENT, 0, 100, 10, def = 50, group = Knob.Group.PICK, kind = Knob.Kind.SLIDER),
    Knob("radioBatch", R.string.dj_batch, R.string.dj_batch_hint, Knob.Unit.SONGS, 1, 30, 1, def = 5, group = Knob.Group.PICK, kind = Knob.Kind.SEG, presets = listOf(1, 3, 5, 10, 20)),
)

val djSwitches = emptyList<DjSwitch>()

/** The DJ's settings pages, listed on the DJ page: route key, the group it shows, its title and a short hint. */
data class DjPage(val key: String, val group: Knob.Group, val title: Int, val hint: Int)

val djPages = listOf(
    DjPage("djPick", Knob.Group.PICK, R.string.dj_page_pick, R.string.dj_page_pick_hint),
)

/** The index of [v] among the presets, -1 when it is not one of them. */
fun presetIndex(presets: List<Int>, v: Int): Int = presets.indexOf(v)

/** [v] one step up (dir 1) or down (dir -1), kept in the knob's range. */
fun nudged(k: Knob, v: Int, dir: Int): Int = (v + dir * k.step).coerceIn(k.from, k.to)

/** A knob's value as the settings show it. */
fun knobText(k: Knob, v: Int): String = when (k.unit) {
    Knob.Unit.PERCENT -> str(R.string.percent, v)
    Knob.Unit.DAYS -> plural(R.plurals.n_days, v)
    Knob.Unit.SECONDS -> plural(R.plurals.n_seconds, v)
    Knob.Unit.MINUTES -> plural(R.plurals.n_minutes, v)
    Knob.Unit.SONGS -> plural(R.plurals.n_songs, v)
    Knob.Unit.NUMBER -> "$v"
}
