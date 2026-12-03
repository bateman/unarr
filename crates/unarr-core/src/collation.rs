//! String ordering as the originals produce it.
//!
//! .NET's default string comparison is culture-aware; with ICU present (the
//! Docker images) it follows the CLDR root collation: letters compare
//! case-insensitively first, whitespace sorts before punctuation before digits
//! before letters, and only when everything else is equal does case decide,
//! lower before upper. Ordinal order would put `LQ` before `Language`, and
//! `NTb` before `cakes`; the originals do neither.
//!
//! This is an approximation that covers names made of ASCII letters, digits
//! and punctuation, which is what release groups, custom formats and
//! providers are called in practice, and the Cyrillic of the Russian and
//! Ukrainian trackers' forums.

use std::cmp::Ordering;

/// The Cyrillic letters in the order of CLDR's root collation.
const CYRILLIC: &str = "абвгґдђѓеєжзѕиійјклљмнњопрстћќуўфхцчџшщъыьэюя";

/// Weight of one character at the primary level.
fn primary(c: char) -> (u8, u32) {
    if c.is_whitespace() {
        (0, 0)
    } else if c.is_numeric() {
        (2, c as u32)
    } else if c.is_alphabetic() {
        // A letter with a diacritic weighs as its base letter (`ё` as
        // `е`, `é` as `e`): the mark only counts at the secondary level.
        let base = base_letter(c);
        let lower = base.to_lowercase().next().unwrap_or(base);
        // Cyrillic in the root's order, where Ukrainian and Serbian letters
        // sit beside their neighbours (`є` after `е`, `і` after `и`).
        match CYRILLIC.chars().position(|x| x == lower) {
            Some(i) => (3, 0x400 + i as u32),
            None => (3, lower as u32),
        }
    } else {
        // Punctuation and symbols, in CLDR root order for the common ones.
        let rank = match c {
            '_' => 1,
            '-' => 2,
            ',' => 3,
            ';' => 4,
            ':' => 5,
            '!' => 6,
            '?' => 7,
            '.' => 8,
            '\'' => 9,
            '"' => 10,
            '(' => 11,
            ')' => 12,
            '[' => 13,
            ']' => 14,
            '{' => 15,
            '}' => 16,
            '@' => 17,
            '*' => 18,
            '/' => 19,
            '\\' => 20,
            '&' => 21,
            '#' => 22,
            '%' => 23,
            '+' => 24,
            '<' => 25,
            '=' => 26,
            '>' => 27,
            '|' => 28,
            '~' => 29,
            '$' => 30,
            other => 100 + other as u32,
        };
        (1, rank)
    }
}

/// The letter a character's canonical decomposition starts with.
fn base_letter(c: char) -> char {
    use unicode_normalization::char::decompose_canonical;
    // CLDR's root collation keeps `й`, `ў`, `ѓ` and `ќ` letters of their
    // own (golden `native-rutracker-caps`), where `ё` weighs as `е` and
    // `ї` as `і`.
    if matches!(c, 'й' | 'Й' | 'ў' | 'Ў' | 'ѓ' | 'Ѓ' | 'ќ' | 'Ќ') {
        return c;
    }
    // A Hangul syllable decomposes into its jamo, which are not a letter
    // and its marks: it weighs as itself.
    if ('\u{AC00}'..='\u{D7A3}').contains(&c) {
        return c;
    }
    let mut first = None;
    decompose_canonical(c, |d| {
        first.get_or_insert(d);
    });
    first.unwrap_or(c)
}

/// Compare two strings the way the originals sort names.
pub fn compare(a: &str, b: &str) -> Ordering {
    let pa = a.chars().map(primary);
    let pb = b.chars().map(primary);
    match pa.cmp(pb) {
        Ordering::Equal => {}
        other => return other,
    }
    // Secondary level: a letter without its diacritic first.
    let sa = a.chars().map(|c| base_letter(c) != c);
    let sb = b.chars().map(|c| base_letter(c) != c);
    match sa.cmp(sb) {
        Ordering::Equal => {}
        other => return other,
    }
    // Tertiary level: lower case before upper case, position by position.
    let ta = a.chars().map(|c| c.is_uppercase());
    let tb = b.chars().map(|c| c.is_uppercase());
    ta.cmp(tb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted<'a>(items: &[&'a str]) -> Vec<&'a str> {
        let mut v = items.to_vec();
        v.sort_by(|a, b| compare(a, b));
        v
    }

    #[test]
    fn letters_ignore_case_first_then_lower_before_upper() {
        assert_eq!(
            sorted(&["NTb", "CAKES", "PECULATE", "cakes"]),
            ["cakes", "CAKES", "NTb", "PECULATE"]
        );
        assert_eq!(
            sorted(&["SuccessfulCrab", "NTb", "successfulcrab"]),
            ["NTb", "successfulcrab", "SuccessfulCrab"]
        );
        assert_eq!(sorted(&["NTb", "monkee"]), ["monkee", "NTb"]);
    }

    #[test]
    fn a_diacritic_counts_after_the_letters() {
        // RuTracker's forums, as the original sorts them (golden
        // `native-rutracker-caps`).
        assert_eq!(
            sorted(&["|- Встроенная", "|- Всё для дома", "|- Восточные"]),
            ["|- Восточные", "|- Всё для дома", "|- Встроенная"]
        );
        assert_eq!(
            sorted(&[
                "|- Лига Наций",
                "|- Лёгкая атлетика/Водные виды спорта",
                "|- Легкая атлетика. Плавание"
            ]),
            [
                "|- Легкая атлетика. Плавание",
                "|- Лёгкая атлетика/Водные виды спорта",
                "|- Лига Наций"
            ]
        );
    }

    #[test]
    fn ukrainian_letters_sit_beside_their_neighbours() {
        // Toloka's forums, as the original sorts them (golden
        // `native-toloka-caps`).
        assert_eq!(
            sorted(&["|-Українські історичні", "|-Українізації, доповнення"]),
            ["|-Українізації, доповнення", "|-Українські історичні"]
        );
        assert_eq!(
            sorted(&["|-Жанри", "|-Єврокубки", "|-Ера"]),
            ["|-Ера", "|-Єврокубки", "|-Жанри"]
        );
    }

    #[test]
    fn punctuation_and_digits_before_letters() {
        assert_eq!(
            sorted(&["LQ", "Language: Not Original", "Language not Italian"]),
            ["Language not Italian", "Language: Not Original", "LQ"]
        );
        assert_eq!(
            sorted(&["x265", "x264", "WEB Tier 01", "AMZN"]),
            ["AMZN", "WEB Tier 01", "x264", "x265"]
        );
        assert_eq!(
            sorted(&["Newznab 2", "Newznab 1", "Torznab 7"]),
            ["Newznab 1", "Newznab 2", "Torznab 7"]
        );
    }

    #[test]
    fn hangul_syllables_weigh_as_themselves() {
        assert_eq!(compare("가", "각"), Ordering::Less);
        assert_eq!(compare("가나", "각가"), Ordering::Less);
        assert_eq!(compare("각가", "가나"), Ordering::Greater);
    }
}
