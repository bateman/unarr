use super::*;

#[test]
fn timespans_format_as_dotnet() {
    assert_eq!(format_ticks(0), "00:00:00");
    assert_eq!(format_ticks(ticks_from_seconds(1.5)), "00:00:01.5000000");
    assert_eq!(format_ticks(ticks_from_seconds(3725.0)), "01:02:05");
    assert_eq!(format_ticks(ticks_from_seconds(90000.0)), "1.01:00:00");
}

#[test]
fn dates_parse_as_dotnet() {
    assert_eq!(try_parse_date("2020"), None);
    assert_eq!(try_parse_date("2020-05-17"), NaiveDate::from_ymd_opt(2020, 5, 17));
    assert_eq!(try_parse_date("2020-05"), NaiveDate::from_ymd_opt(2020, 5, 1));
    assert_eq!(
        try_parse_date("2020-05-17T10:00:00"),
        NaiveDate::from_ymd_opt(2020, 5, 17)
    );
}

#[test]
fn an_unreadable_file_gives_the_quality_of_its_name() {
    let tag = read(Path::new("/nonexistent/Artist - Album - 01 - Title.flac"));
    assert!(!tag.is_valid);
    assert_eq!(
        tag.quality.quality.quality_id,
        crate::music::parser::quality::FLAC
    );
    let p = ParsedTrackInfo::from(&tag);
    let v = parsed_track_info_resource(&p);
    assert_eq!(v["duration"], "00:00:00");
    assert_eq!(v["trackNumbers"], serde_json::json!([]));
}

#[test]
#[ignore = "prints what the readers make of the clips"]
fn dump_clips() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/music");
    let mut files: Vec<_> = ["tagged", "untagged", "formats"]
        .iter()
        .flat_map(|d| {
            std::fs::read_dir(root.join(d))
                .unwrap()
                .map(|e| e.unwrap().path())
        })
        .collect();
    files.sort();
    for f in files {
        let t = read(&f);
        println!("{} {:?}", f.display(), t.media_info);
        println!("  {}", parsed_track_info_resource(&ParsedTrackInfo::from(&t)));
        println!(
            "  extras: media={:?} date={:?} odate={:?} label={:?} rtid={:?}",
            t.media, t.date, t.original_release_date, t.publisher, t.mb_release_track_id
        );
    }
}

/// The original's reading of the clips (`manualimport` on each folder of
/// tests/fixtures/music, recorded from Lidarr 3.1.6): every `audioTags`
/// field equals Unarr's.
#[test]
fn clips_read_as_the_original_reads_them() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut compared = 0;
    for folder in ["formats", "tagged", "untagged"] {
        let golden: serde_json::Value = serde_json::from_slice(
            &std::fs::read(repo.join(format!("tests/fixtures/lidarr/tags/{folder}.json"))).unwrap(),
        )
        .unwrap();
        for item in golden["body"].as_array().unwrap() {
            let rel = item["path"]
                .as_str()
                .unwrap()
                .replace("{MUSIC}", "tests/fixtures/music");
            let ours = parsed_track_info_resource(&read_tags(&repo.join(&rel)));
            let mut theirs = item["audioTags"].clone();
            // `manualimport` answers after the aggregation, whose file name
            // step gives an untagged file the title of its name.
            if folder == "untagged" {
                assert_eq!(theirs["title"], item["name"], "{rel}");
                theirs.as_object_mut().unwrap().remove("title");
            }
            assert_eq!(ours, theirs, "{rel}");
            compared += 1;
        }
    }
    assert_eq!(compared, 15);
}
