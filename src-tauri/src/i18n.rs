use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_language(lang: &str) {
    ENGLISH.store(lang.eq_ignore_ascii_case("en"), Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

#[inline]
pub fn tr(ru: &'static str, en: &'static str) -> &'static str {
    if is_english() {
        en
    } else {
        ru
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_between_russian_and_english() {
        let prev = is_english();
        set_language("en");
        assert!(is_english());
        assert_eq!(tr("привет", "hello"), "hello");
        set_language("ru");
        assert!(!is_english());
        assert_eq!(tr("привет", "hello"), "привет");
        ENGLISH.store(prev, Ordering::Relaxed);
    }
}
