//! `DistanceFixture`.

use crate::music::identification::distance::Distance;

fn penalties(expected: &[(&'static str, &[f64])]) -> Vec<(&'static str, Vec<f64>)> {
    expected.iter().map(|(k, v)| (*k, v.to_vec())).collect()
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn test_add() {
    let mut dist = Distance::new();
    dist.add("add", 1.0);
    assert_eq!(dist.penalties, penalties(&[("add", &[1.0])]));
}

#[test]
fn test_equality() {
    let options = strings(&["abc", "def", "ghi"]);
    let mut dist = Distance::new();
    dist.add_equality("equality", &"ghi".to_string(), &options);
    assert_eq!(dist.penalties, penalties(&[("equality", &[0.0])]));

    dist.add_equality("equality", &"xyz".to_string(), &options);
    assert_eq!(dist.penalties, penalties(&[("equality", &[0.0, 1.0])]));

    dist.add_equality("equality", &"abc".to_string(), &options);
    assert_eq!(dist.penalties, penalties(&[("equality", &[0.0, 1.0, 0.0])]));
}

#[test]
fn test_add_bool() {
    let mut dist = Distance::new();
    dist.add_bool("expr", true);
    assert_eq!(dist.penalties, penalties(&[("expr", &[1.0])]));

    dist.add_bool("expr", false);
    assert_eq!(dist.penalties, penalties(&[("expr", &[1.0, 0.0])]));
}

#[test]
fn test_add_number() {
    let mut dist = Distance::new();
    dist.add_number("number", 1, 1);
    assert_eq!(dist.penalties, penalties(&[("number", &[0.0])]));

    dist.add_number("number", 1, 2);
    assert_eq!(dist.penalties, penalties(&[("number", &[0.0, 1.0])]));

    dist.add_number("number", 2, 1);
    assert_eq!(dist.penalties, penalties(&[("number", &[0.0, 1.0, 1.0])]));

    dist.add_number("number", -1, 2);
    assert_eq!(
        dist.penalties,
        penalties(&[("number", &[0.0, 1.0, 1.0, 1.0, 1.0, 1.0])])
    );
}

#[test]
fn test_add_priority_value() {
    let mut dist = Distance::new();
    dist.add_priority("priority", &"abc".to_string(), &strings(&["abc"]));
    assert_eq!(dist.penalties, penalties(&[("priority", &[0.0])]));

    dist.add_priority("priority", &"def".to_string(), &strings(&["abc", "def"]));
    assert_eq!(dist.penalties, penalties(&[("priority", &[0.0, 0.5])]));

    dist.add_priority("priority", &"xyz".to_string(), &strings(&["abc", "def"]));
    assert_eq!(dist.penalties, penalties(&[("priority", &[0.0, 0.5, 1.0])]));
}

#[test]
fn test_add_priority_list() {
    let mut dist = Distance::new();
    dist.add_priority_any("priority", &strings(&["abc"]), &strings(&["abc"]));
    assert_eq!(dist.penalties, penalties(&[("priority", &[0.0])]));

    dist.add_priority_any("priority", &strings(&["def"]), &strings(&["abc"]));
    assert_eq!(dist.penalties, penalties(&[("priority", &[0.0, 1.0])]));

    dist.add_priority_any("priority", &strings(&["abc", "xyz"]), &strings(&["abc"]));
    assert_eq!(dist.penalties, penalties(&[("priority", &[0.0, 1.0, 0.0])]));

    dist.add_priority_any("priority", &strings(&["def", "xyz"]), &strings(&["abc", "def"]));
    assert_eq!(dist.penalties, penalties(&[("priority", &[0.0, 1.0, 0.0, 0.5])]));
}

#[test]
fn test_add_ratio() {
    let mut dist = Distance::new();
    dist.add_ratio("ratio", 25.0, 100.0);
    assert_eq!(dist.penalties, penalties(&[("ratio", &[0.25])]));

    dist.add_ratio("ratio", 10.0, 5.0);
    assert_eq!(dist.penalties, penalties(&[("ratio", &[0.25, 1.0])]));

    dist.add_ratio("ratio", -5.0, 5.0);
    assert_eq!(dist.penalties, penalties(&[("ratio", &[0.25, 1.0, 0.0])]));

    dist.add_ratio("ratio", 5.0, 0.0);
    assert_eq!(dist.penalties, penalties(&[("ratio", &[0.25, 1.0, 0.0, 0.0])]));
}

#[test]
fn test_add_string() {
    let mut dist = Distance::new();
    dist.add_string("string", Some("abcd"), Some("bcde"));
    assert_eq!(dist.penalties, penalties(&[("string", &[0.5])]));
}

#[test]
fn test_add_string_none() {
    let mut dist = Distance::new();
    dist.add_string("string", Some(""), Some("bcd"));
    assert_eq!(dist.penalties, penalties(&[("string", &[1.0])]));
}

#[test]
fn test_add_string_both_none() {
    let mut dist = Distance::new();
    dist.add_string("string", Some(""), Some(""));
    assert_eq!(dist.penalties, penalties(&[("string", &[0.0])]));
}

#[test]
fn test_distance() {
    let mut dist = Distance::new();
    dist.add("album", 0.5);
    dist.add("media_count", 0.25);
    dist.add("media_count", 0.75);

    assert_eq!(dist.normalized_distance(), 0.5);
}

#[test]
fn test_max_distance() {
    let mut dist = Distance::new();
    dist.add("album", 0.5);
    dist.add("media_count", 0.0);
    dist.add("media_count", 0.0);

    assert_eq!(dist.max_distance(), 5.0);
}

#[test]
fn test_raw_distance() {
    let mut dist = Distance::new();
    dist.add("album", 0.5);
    dist.add("media_count", 0.25);
    dist.add("media_count", 0.5);

    assert_eq!(dist.raw_distance(), 2.25);
}

#[test]
fn test_add_string_null_handling() {
    let mut dist = Distance::new();

    dist.add_string("string", None, Some("target"));
    assert_eq!(dist.penalties, penalties(&[("string", &[1.0])]));

    dist.add_string("string2", Some("value"), None);
    assert_eq!(
        dist.penalties,
        penalties(&[("string", &[1.0]), ("string2", &[1.0])])
    );

    dist.add_string("string3", None, None);
    assert_eq!(
        dist.penalties,
        penalties(&[("string", &[1.0]), ("string2", &[1.0]), ("string3", &[0.0])])
    );
}
