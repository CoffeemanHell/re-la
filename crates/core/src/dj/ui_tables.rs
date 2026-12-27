//! The UIs keep their own copies of the DJ knob tables (shared/DjKnobs.qml, android DjKnobs.kt). These tests keep their
//! defaults equal to the core's, so a changed default shows up here and not as a reset that goes nowhere. The same for
//! the desktop's other settings (shared/SettingsTable.qml).

#[cfg(test)]
mod tests {
    use super::super::knobs::RANGES;

    const QML: &str = include_str!("../../../rela_desktop/themes/shared/DjKnobs.qml");
    const KOTLIN: &str = include_str!("../../../../android/app/src/main/kotlin/app/rela/ui/library/DjKnobs.kt");

    /// The value after `marker` in the table entry that names `key`, up to the entry's end.
    fn field(src: &str, key: &str, marker: &str) -> Option<String> {
        let at = src.find(&format!("\"{key}\""))?;
        let rest = &src[at + key.len() + 2..];
        let end = ["{ key:", "Knob(\"", "DjSwitch(\""].iter().filter_map(|m| rest.find(m)).min().unwrap_or(rest.len());
        let entry = &rest[..end];
        let from = entry.find(marker)? + marker.len();
        let value: String = entry[from..].chars().take_while(|c| !matches!(c, ',' | '}' | ')' | '\n')).collect();
        Some(value.trim().to_string())
    }

    #[test]
    fn ui_tables_carry_the_cores_defaults() {
        for (key, def, ..) in RANGES {
            assert_eq!(field(QML, key, "def: "), Some(def.to_string()), "qml {key}");
            assert_eq!(field(KOTLIN, key, "def = "), Some(def.to_string()), "kotlin {key}");
        }
        // nothing else: every knob the UIs show is one the core reads
        assert_eq!(QML.matches("{ key:").count(), RANGES.len());
        assert_eq!(KOTLIN.matches("Knob(\"").count(), RANGES.len());
    }

    #[test]
    fn the_settings_table_names_the_cores_options_and_defaults() {
        let table = include_str!("../../../rela_desktop/themes/shared/SettingsTable.qml");
        let core = crate::player::default_options();
        let rows: Vec<_> = table.split("_option(\"").skip(1).collect(); // kind", "key", default, {
        assert!(rows.len() > 10, "{}", rows.len());
        for r in rows {
            let mut parts = r.splitn(4, ", ").skip(1);
            let (key, def) = (parts.next().unwrap().trim_matches('"'), parts.next().unwrap());
            assert_eq!(core.get(key), Some(&serde_json::from_str(def).unwrap()), "{key}");
        }
    }

    #[test]
    fn field_reads_the_entry_that_holds_the_key() {
        assert_eq!(field("{ key: \"a\", def: 5, x: 1 }\n{ key: \"b\", def: 7 }", "b", "def: "), Some("7".into()));
        assert_eq!(field("{ key: \"a\", def: 5 }", "zz", "def: "), None);
    }
}
