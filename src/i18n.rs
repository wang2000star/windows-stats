//! Language is local to the UI and each worker. A sample uses one language
//! throughout, even if the menu changes while counters are being read.
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    #[serde(rename = "zh-CN")]
    Chinese,
}

thread_local! {
    static CURRENT: Cell<Language> = const { Cell::new(Language::English) };
}

impl Language {
    pub fn activate(self) {
        CURRENT.set(self);
    }
    pub fn current() -> Self {
        CURRENT.get()
    }
}

pub fn tr(en: &'static str, zh: &'static str) -> &'static str {
    match Language::current() {
        Language::English => en,
        Language::Chinese => zh,
    }
}

// Keep format strings literal so rustc checks both sets of placeholders.
macro_rules! tr_format {
    ($en:literal, $zh:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::Language::current() {
            $crate::i18n::Language::English => format!($en $(, $arg)*),
            $crate::i18n::Language::Chinese => format!($zh $(, $arg)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Metric, Settings, Style};

    #[test]
    fn language_is_independent_of_layout_and_old_settings() {
        let mut prefs: Settings = serde_json::from_str(r#"{"style":"Mini"}"#).unwrap();
        assert_eq!(prefs.language, Language::English);
        assert_eq!(Metric::Network.name(), "Network");
        prefs.language = Language::Chinese;
        prefs.choose_style(Style::Classic, false);
        let saved = serde_json::to_string(&prefs).unwrap();
        let restored: Settings = serde_json::from_str(&saved).unwrap();
        restored.language.activate();
        assert_eq!(Metric::Network.name(), "网络");
        assert_eq!(tr_format!("{} s", "{} 秒", 3), "3 秒");
        Language::English.activate();
        assert_eq!(tr_format!("{} s", "{} 秒", 3), "3 s");
    }
}
