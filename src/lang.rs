//! The two languages of the program. Both texts stand next to each other in
//! the code. The choice belongs to the thread of the window, which is the only
//! one that shows texts.

use std::cell::Cell;

use serde_json::Value;

thread_local! {
    static POLISH: Cell<bool> = const { Cell::new(false) };
}

pub fn use_polish(on: bool) {
    POLISH.set(on);
}

pub fn is_polish() -> bool {
    POLISH.get()
}

/// The first one in English, the second one in Polish.
pub fn tr<T>(english: T, polish: T) -> T {
    if is_polish() { polish } else { english }
}

/// Data that differs between the languages has "en" and "pl" inside.
pub fn local(data: &Value) -> &Value {
    let language = if is_polish() { "pl" } else { "en" };
    data.get(language)
        .or_else(|| data.get("en"))
        .unwrap_or(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn texts_follow_the_language() {
        let both = json!({ "en": "Gold", "pl": "Złoto" });
        let (same, only) = (json!("Jhin"), json!({ "en": "Tip" }));
        assert_eq!((tr("a", "b"), local(&both)), ("a", &json!("Gold")));
        use_polish(true);
        assert_eq!((tr("a", "b"), local(&both)), ("b", &json!("Złoto")));
        assert_eq!((local(&same), local(&only)), (&same, &json!("Tip")));
        use_polish(false);
    }
}
