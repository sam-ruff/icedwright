//! The language the app's dates and labels follow.

use std::borrow::Cow;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Locale {
    tag: Cow<'static, str>,
}

impl Locale {
    pub const EN_GB: Self = Self::new("en-GB");
    pub const EN_US: Self = Self::new("en-US");
    pub const RU: Self = Self::new("ru-RU");

    pub const fn new(tag: &'static str) -> Self {
        Self {
            tag: Cow::Borrowed(tag),
        }
    }

    /// The locale `LANG` names, such as `en_GB.UTF-8`, or British English.
    pub fn system() -> Self {
        std::env::var("LANG")
            .ok()
            .and_then(|lang| Self::from_posix(&lang))
            .unwrap_or(Self::EN_GB)
    }

    fn from_posix(lang: &str) -> Option<Self> {
        let name = lang.split(['.', '@']).next()?;
        if name.is_empty() || name == "C" || name == "POSIX" {
            return None;
        }
        Some(Self {
            tag: Cow::Owned(name.replace('_', "-")),
        })
    }

    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The label before a note's last-saved time.
    pub fn updated_label(&self) -> &'static str {
        if self.tag.starts_with("ru") {
            return "Изменено";
        }
        "Updated"
    }
}

impl Default for Locale {
    fn default() -> Self {
        Self::EN_GB
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_names_become_language_tags() {
        assert_eq!(Locale::from_posix("en_US.UTF-8"), Some(Locale::EN_US));
        assert_eq!(Locale::from_posix("ru_RU@euro"), Some(Locale::RU));
        assert_eq!(Locale::from_posix("C"), None);
    }

    #[test]
    fn russian_has_its_own_label() {
        assert_eq!(Locale::RU.updated_label(), "Изменено");
        assert_eq!(Locale::EN_GB.updated_label(), "Updated");
    }
}
