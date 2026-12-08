//! Lidarr's audio qualities (`NzbDrone.Core/Qualities/Quality.cs` at the
//! pin): the 38 a file or a release can have, in the order and with the
//! weights and groups of `DefaultQualityDefinitions`, which the quality
//! definitions, the profiles and the resources that name a quality read.

/// One audio quality as Lidarr defines it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioQuality {
    pub id: i64,
    pub name: &'static str,
    pub weight: i64,
    pub min_size: i64,
    pub max_size: Option<i64>,
    pub preferred_size: i64,
    /// The group a new profile puts it in (`GroupName`), if any.
    pub group: Option<&'static str>,
    pub group_weight: i64,
}

/// `Quality.DefaultQualityDefinitions`, in its order.
pub const ALL: &[AudioQuality] = &[
    AudioQuality {
        id: 0,
        name: "Unknown",
        weight: 1,
        min_size: 0,
        max_size: Some(350),
        preferred_size: 195,
        group: None,
        group_weight: 1,
    },
    AudioQuality {
        id: 32,
        name: "MP3-8",
        weight: 2,
        min_size: 0,
        max_size: Some(10),
        preferred_size: 5,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 31,
        name: "MP3-16",
        weight: 3,
        min_size: 0,
        max_size: Some(20),
        preferred_size: 15,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 30,
        name: "MP3-24",
        weight: 4,
        min_size: 0,
        max_size: Some(30),
        preferred_size: 25,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 29,
        name: "MP3-32",
        weight: 5,
        min_size: 0,
        max_size: Some(40),
        preferred_size: 35,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 28,
        name: "MP3-40",
        weight: 6,
        min_size: 0,
        max_size: Some(45),
        preferred_size: 40,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 27,
        name: "MP3-48",
        weight: 7,
        min_size: 0,
        max_size: Some(55),
        preferred_size: 50,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 26,
        name: "MP3-56",
        weight: 8,
        min_size: 0,
        max_size: Some(65),
        preferred_size: 60,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 25,
        name: "MP3-64",
        weight: 9,
        min_size: 0,
        max_size: Some(75),
        preferred_size: 70,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 24,
        name: "MP3-80",
        weight: 10,
        min_size: 0,
        max_size: Some(95),
        preferred_size: 90,
        group: Some("Trash Quality Lossy"),
        group_weight: 2,
    },
    AudioQuality {
        id: 23,
        name: "MP3-96",
        weight: 11,
        min_size: 0,
        max_size: Some(110),
        preferred_size: 95,
        group: Some("Poor Quality Lossy"),
        group_weight: 3,
    },
    AudioQuality {
        id: 33,
        name: "MP3-112",
        weight: 12,
        min_size: 0,
        max_size: Some(125),
        preferred_size: 95,
        group: Some("Poor Quality Lossy"),
        group_weight: 3,
    },
    AudioQuality {
        id: 22,
        name: "MP3-128",
        weight: 13,
        min_size: 0,
        max_size: Some(140),
        preferred_size: 95,
        group: Some("Poor Quality Lossy"),
        group_weight: 3,
    },
    AudioQuality {
        id: 19,
        name: "OGG Vorbis Q5",
        weight: 14,
        min_size: 0,
        max_size: Some(175),
        preferred_size: 95,
        group: Some("Poor Quality Lossy"),
        group_weight: 3,
    },
    AudioQuality {
        id: 5,
        name: "MP3-160",
        weight: 14,
        min_size: 0,
        max_size: Some(175),
        preferred_size: 95,
        group: Some("Poor Quality Lossy"),
        group_weight: 3,
    },
    AudioQuality {
        id: 1,
        name: "MP3-192",
        weight: 15,
        min_size: 0,
        max_size: Some(210),
        preferred_size: 95,
        group: Some("Low Quality Lossy"),
        group_weight: 4,
    },
    AudioQuality {
        id: 18,
        name: "OGG Vorbis Q6",
        weight: 15,
        min_size: 0,
        max_size: Some(210),
        preferred_size: 95,
        group: Some("Low Quality Lossy"),
        group_weight: 4,
    },
    AudioQuality {
        id: 9,
        name: "AAC-192",
        weight: 15,
        min_size: 0,
        max_size: Some(210),
        preferred_size: 95,
        group: Some("Low Quality Lossy"),
        group_weight: 4,
    },
    AudioQuality {
        id: 20,
        name: "WMA",
        weight: 15,
        min_size: 0,
        max_size: Some(350),
        preferred_size: 195,
        group: Some("Low Quality Lossy"),
        group_weight: 4,
    },
    AudioQuality {
        id: 34,
        name: "MP3-224",
        weight: 16,
        min_size: 0,
        max_size: Some(245),
        preferred_size: 95,
        group: Some("Low Quality Lossy"),
        group_weight: 4,
    },
    AudioQuality {
        id: 17,
        name: "OGG Vorbis Q7",
        weight: 17,
        min_size: 0,
        max_size: Some(245),
        preferred_size: 95,
        group: Some("Mid Quality Lossy"),
        group_weight: 5,
    },
    AudioQuality {
        id: 8,
        name: "MP3-VBR-V2",
        weight: 18,
        min_size: 0,
        max_size: Some(280),
        preferred_size: 95,
        group: Some("Mid Quality Lossy"),
        group_weight: 5,
    },
    AudioQuality {
        id: 3,
        name: "MP3-256",
        weight: 18,
        min_size: 0,
        max_size: Some(280),
        preferred_size: 95,
        group: Some("Mid Quality Lossy"),
        group_weight: 5,
    },
    AudioQuality {
        id: 16,
        name: "OGG Vorbis Q8",
        weight: 18,
        min_size: 0,
        max_size: Some(280),
        preferred_size: 95,
        group: Some("Mid Quality Lossy"),
        group_weight: 5,
    },
    AudioQuality {
        id: 10,
        name: "AAC-256",
        weight: 18,
        min_size: 0,
        max_size: Some(280),
        preferred_size: 95,
        group: Some("Mid Quality Lossy"),
        group_weight: 5,
    },
    AudioQuality {
        id: 2,
        name: "MP3-VBR-V0",
        weight: 19,
        min_size: 0,
        max_size: Some(350),
        preferred_size: 195,
        group: Some("High Quality Lossy"),
        group_weight: 6,
    },
    AudioQuality {
        id: 12,
        name: "AAC-VBR",
        weight: 19,
        min_size: 0,
        max_size: Some(350),
        preferred_size: 195,
        group: Some("High Quality Lossy"),
        group_weight: 6,
    },
    AudioQuality {
        id: 4,
        name: "MP3-320",
        weight: 20,
        min_size: 0,
        max_size: Some(350),
        preferred_size: 195,
        group: Some("High Quality Lossy"),
        group_weight: 6,
    },
    AudioQuality {
        id: 15,
        name: "OGG Vorbis Q9",
        weight: 20,
        min_size: 0,
        max_size: Some(350),
        preferred_size: 195,
        group: Some("High Quality Lossy"),
        group_weight: 6,
    },
    AudioQuality {
        id: 11,
        name: "AAC-320",
        weight: 20,
        min_size: 0,
        max_size: Some(350),
        preferred_size: 195,
        group: Some("High Quality Lossy"),
        group_weight: 6,
    },
    AudioQuality {
        id: 14,
        name: "OGG Vorbis Q10",
        weight: 21,
        min_size: 0,
        max_size: Some(550),
        preferred_size: 295,
        group: Some("High Quality Lossy"),
        group_weight: 6,
    },
    AudioQuality {
        id: 6,
        name: "FLAC",
        weight: 22,
        min_size: 0,
        max_size: None,
        preferred_size: 895,
        group: Some("Lossless"),
        group_weight: 7,
    },
    AudioQuality {
        id: 7,
        name: "ALAC",
        weight: 22,
        min_size: 0,
        max_size: None,
        preferred_size: 895,
        group: Some("Lossless"),
        group_weight: 7,
    },
    AudioQuality {
        id: 35,
        name: "APE",
        weight: 22,
        min_size: 0,
        max_size: None,
        preferred_size: 895,
        group: Some("Lossless"),
        group_weight: 7,
    },
    AudioQuality {
        id: 36,
        name: "WavPack",
        weight: 22,
        min_size: 0,
        max_size: None,
        preferred_size: 895,
        group: Some("Lossless"),
        group_weight: 7,
    },
    AudioQuality {
        id: 21,
        name: "FLAC 24bit",
        weight: 23,
        min_size: 0,
        max_size: None,
        preferred_size: 895,
        group: Some("Lossless"),
        group_weight: 7,
    },
    AudioQuality {
        id: 37,
        name: "ALAC 24bit",
        weight: 23,
        min_size: 0,
        max_size: None,
        preferred_size: 895,
        group: Some("Lossless"),
        group_weight: 7,
    },
    AudioQuality {
        id: 13,
        name: "WAV",
        weight: 24,
        min_size: 0,
        max_size: None,
        preferred_size: 895,
        group: None,
        group_weight: 8,
    },
];

/// The quality of an id; `Unknown` for an id Lidarr does not have, as
/// `Quality.FindById` would throw for and the resources never show.
pub fn by_id(id: i64) -> &'static AudioQuality {
    ALL.iter().find(|q| q.id == id).unwrap_or(&ALL[0])
}

/// The position of a quality in the profile `GetDefaultProfile` builds:
/// every quality in the definitions' order, those of one group together
/// as one item. What the release resources weigh qualities by.
pub fn default_profile_index(id: i64) -> i64 {
    let mut slots: Vec<Option<&str>> = Vec::new();
    let mut found = 0;
    for q in ALL {
        let slot = q.group;
        let index = match slot {
            Some(g) => match slots.iter().position(|s| *s == Some(g)) {
                Some(i) => i,
                None => {
                    slots.push(Some(g));
                    slots.len() - 1
                }
            },
            None => {
                slots.push(None);
                slots.len() - 1
            }
        };
        if q.id == id {
            found = index;
        }
    }
    found as i64
}

/// `{"id": .., "name": ..}`, as a resource names a quality.
pub fn resource(id: i64) -> serde_json::Value {
    let q = by_id(id);
    serde_json::json!({ "id": q.id, "name": q.name })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_qualities_are_lidarrs() {
        assert_eq!(ALL.len(), 38);
        assert_eq!(by_id(6).name, "FLAC");
        assert_eq!(by_id(21).weight, 23);
        assert_eq!(by_id(999).name, "Unknown");
        // As the recorded releases weigh them: FLAC and FLAC 24bit in the
        // lossless group, the seventh item.
        assert_eq!(default_profile_index(6), 6);
        assert_eq!(default_profile_index(21), 6);
        assert_eq!(default_profile_index(0), 0);
        let mut ids: Vec<i64> = ALL.iter().map(|q| q.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 38);
    }
}

/// `QualityParser.CodecRegex` of the pin: the codec a tag's audio format
/// (TagLib's description, `Flac Audio`, `MPEG Version 1 Audio, Layer 3`)
/// or a release title names.
const CODEC_PATTERN: &str = r"(?i)\b(?:(?<MP1>MPEG Version \d(.5)? Audio, Layer 1|MP1)|(?<MP2>MPEG Version \d(.5)? Audio, Layer 2|MP2)|(?<MP3VBR>MP3.*VBR|MPEG Version \d(.5)? Audio, Layer 3 vbr)|(?<MP3CBR>MP3|MPEG Version \d(.5)? Audio, Layer 3)|(?<FLAC>(web)?flac(?:24(?:[-._ ]?bit)?)?|TR24)|(?<WAVPACK>wavpack|wv)|(?<ALAC>alac)|(?<WMA>WMA\d?)|(?<WAV>WAV|PCM)|(?<AAC>M4A|M4P|M4B|AAC|mp4a|MPEG-4 Audio(?!.*alac))|(?<OGG>OGG|OGA|Vorbis))\b|(?<APE>monkey's audio|[\[|\(].*\bape\b.*[\]|\)])|(?<OPUS>Opus Version \d(.5)? Audio|[\[|\(].*\bopus\b.*[\]|\)])";

/// `QualityParser.ParseCodec`: the codec's group, in the order the
/// original tests them; `None` for `Codec.Unknown`.
pub fn parse_codec(name: &str) -> Option<&'static str> {
    static CODEC: std::sync::OnceLock<fancy_regex::Regex> = std::sync::OnceLock::new();
    let re =
        CODEC.get_or_init(|| fancy_regex::Regex::new(CODEC_PATTERN).expect("the codec pattern compiles"));
    let caps = re.captures(name).ok()??;
    [
        "FLAC", "ALAC", "WMA", "WAV", "AAC", "OGG", "OPUS", "MP1", "MP2", "MP3VBR", "MP3CBR", "WAVPACK",
        "APE",
    ]
    .into_iter()
    .find(|group| caps.name(group).is_some())
}

/// `MediaInfoFormatter.FormatAudioCodec`: the name the resources give a
/// file's codec, `Unknown` when the format names none.
pub fn format_audio_codec(audio_format: &str) -> &'static str {
    match parse_codec(audio_format) {
        Some("MP1") => "MP1",
        Some("MP2") => "MP2",
        Some("AAC") => "AAC",
        Some("ALAC") => "ALAC",
        Some("APE") => "APE",
        Some("FLAC") => "FLAC",
        Some("MP3CBR" | "MP3VBR") => "MP3",
        Some("OGG") => "OGG",
        Some("OPUS") => "OPUS",
        Some("WAV") => "PCM",
        Some("WAVPACK") => "WavPack",
        Some("WMA") => "WMA",
        _ => "Unknown",
    }
}

#[cfg(test)]
mod codec_tests {
    use super::*;

    /// The descriptions TagLib gives the formats of the maintainer's files.
    #[test]
    fn the_tags_formats_name_their_codec() {
        assert_eq!(format_audio_codec("Flac Audio"), "FLAC");
        assert_eq!(format_audio_codec("MPEG Version 1 Audio, Layer 3"), "MP3");
        assert_eq!(format_audio_codec("MPEG Version 1 Audio, Layer 3 VBR"), "MP3");
        assert_eq!(format_audio_codec("MPEG-4 Audio (mp4a)"), "AAC");
        assert_eq!(format_audio_codec("MPEG-4 Audio (alac)"), "ALAC");
        assert_eq!(format_audio_codec("Microsoft WMA2 Audio"), "WMA");
        assert_eq!(format_audio_codec("WavPack Version 4 Audio"), "WavPack");
        assert_eq!(format_audio_codec(""), "Unknown");
        assert_eq!(parse_codec("MPEG Version 1 Audio, Layer 3 VBR"), Some("MP3VBR"));
    }
}
