//! Port of Lidarr's `QualityParser`: the audio quality a release title, or
//! a file's tag description with its bit rate and sample size, names. The
//! patterns are the original's on the .NET-flavoured regex layer; its test
//! cases (`tests/vectors/lidarr/parser/QualityParserFixture.json`,
//! `ExtendedQualityParserRegex.json`) are the specification.

use crate::model::QualityModel;
use crate::net_regex;
use crate::parser::netregex::Lazy;

// Quality ids, as `Quality` numbers them.
pub const UNKNOWN: i64 = 0;
pub const MP3_192: i64 = 1;
pub const MP3_VBR: i64 = 2;
pub const MP3_256: i64 = 3;
pub const MP3_320: i64 = 4;
pub const MP3_160: i64 = 5;
pub const FLAC: i64 = 6;
pub const ALAC: i64 = 7;
pub const MP3_VBR_V2: i64 = 8;
pub const AAC_192: i64 = 9;
pub const AAC_256: i64 = 10;
pub const AAC_320: i64 = 11;
pub const AAC_VBR: i64 = 12;
pub const WAV: i64 = 13;
pub const VORBIS_Q10: i64 = 14;
pub const VORBIS_Q9: i64 = 15;
pub const VORBIS_Q8: i64 = 16;
pub const VORBIS_Q7: i64 = 17;
pub const VORBIS_Q6: i64 = 18;
pub const VORBIS_Q5: i64 = 19;
pub const WMA: i64 = 20;
pub const FLAC_24: i64 = 21;
pub const MP3_128: i64 = 22;
pub const MP3_096: i64 = 23;
pub const MP3_080: i64 = 24;
pub const MP3_064: i64 = 25;
pub const MP3_056: i64 = 26;
pub const MP3_048: i64 = 27;
pub const MP3_040: i64 = 28;
pub const MP3_032: i64 = 29;
pub const MP3_024: i64 = 30;
pub const MP3_016: i64 = 31;
pub const MP3_008: i64 = 32;
pub const MP3_112: i64 = 33;
pub const MP3_224: i64 = 34;
pub const APE: i64 = 35;
pub const WAVPACK: i64 = 36;
pub const ALAC_24: i64 = 37;

/// `QualityDetectionSource`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetectionSource {
    #[default]
    Name,
    Extension,
    TagLib,
}

/// Lidarr's `QualityModel`: the quality, its revision, and where each came
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAudioQuality {
    pub quality: QualityModel,
    pub quality_source: DetectionSource,
    pub revision_source: DetectionSource,
}

impl Default for ParsedAudioQuality {
    fn default() -> Self {
        ParsedAudioQuality {
            quality: QualityModel {
                quality_id: UNKNOWN,
                version: 1,
                real: 0,
                is_repack: false,
            },
            quality_source: DetectionSource::Name,
            revision_source: DetectionSource::Name,
        }
    }
}

/// `Codec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Mp1,
    Mp2,
    Mp3Cbr,
    Mp3Vbr,
    Flac,
    Alac,
    Ape,
    WavPack,
    Wma,
    Aac,
    Ogg,
    Opus,
    Wav,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BitRate {
    B096,
    B128,
    B160,
    B192,
    B224,
    B256,
    B320,
    B500,
    VbrV0,
    VbrV2,
    Unknown,
}

static PROPER_RE: Lazy = net_regex!(r"\b(?<proper>proper)\b");
static REPACK_RE: Lazy = net_regex!(r"\b(?<repack>repack\d?|rerip\d?)\b");
static VERSION_RE: Lazy = net_regex!(
    r"(?:\d(?<!\bMP3\b))[-._ ]?v(?<version>\d)[-._ ]|\[v(?<version>\d)\]|repack(?<version>\d)|rerip(?<version>\d)"
);
static REAL_RE: Lazy = net_regex!(r"\b(?<real>REAL)\b", case_sensitive);
// The original's pattern is written over lines under
// `IgnorePatternWhitespace`; this is it with that whitespace taken out.
static BIT_RATE_RE: Lazy = net_regex!(
    r"\b(?:(?<B096>96[ ]?kbps|96|[\[\(].*96.*[\]\)])|(?<B128>128[ ]?kbps|128|[\[\(].*128.*[\]\)])|(?<B160>160[ ]?kbps|160|[\[\(].*160.*[\]\)]|q5)|(?<B192>192[ ]?kbps|192|[\[\(].*192.*[\]\)]|q6)|(?<B224>224[ ]?kbps|224|[\[\(].*224.*[\]\)]|q7)|(?<B256>256[ ]?kbps|256|itunes\splus|[\[\(].*256.*[\]\)]|q8)|(?<B320>320[ ]?kbps|320|[\[\(].*320.*[\]\)]|q9)|(?<B500>500[ ]?kbps|500|[\[\(].*500.*[\]\)]|q10)|(?<VBRV0>V0[ ]?kbps|V0|[\[\(].*V0.*[\]\)])|(?<VBRV2>V2[ ]?kbps|V2|[\[\(].*V2.*[\]\)]))\b"
);
static SAMPLE_SIZE_RE: Lazy = net_regex!(
    r"\b(?:(?<S24>24[-._ ]?bit|flac24(?:[-._ ]?bit)?|tr24|24-(?:44|48|96|192)|[\[\(].*24bit.*[\]\)]))\b",
    case_sensitive
);
static CODEC_RE: Lazy = net_regex!(
    r"\b(?:(?<MP1>MPEG Version \d(.5)? Audio, Layer 1|MP1)|(?<MP2>MPEG Version \d(.5)? Audio, Layer 2|MP2)|(?<MP3VBR>MP3.*VBR|MPEG Version \d(.5)? Audio, Layer 3 vbr)|(?<MP3CBR>MP3|MPEG Version \d(.5)? Audio, Layer 3)|(?<FLAC>(web)?flac(?:24(?:[-._ ]?bit)?)?|TR24)|(?<WAVPACK>wavpack|wv)|(?<ALAC>alac)|(?<WMA>WMA\d?)|(?<WAV>WAV|PCM)|(?<AAC>M4A|M4P|M4B|AAC|mp4a|MPEG-4 Audio(?!.*alac))|(?<OGG>OGG|OGA|Vorbis))\b|(?<APE>monkey's audio|[\[|\(].*\bape\b.*[\]|\)])|(?<OPUS>Opus Version \d(.5)? Audio|[\[|\(].*\bopus\b.*[\]|\)])"
);
static WEB_RE: Lazy = net_regex!(r"\b(?<web>WEB)(?:\b|$|[ .])");

/// `MediaFileExtensions` of Lidarr: the audio extensions, with the quality
/// each alone names.
pub const AUDIO_EXTENSIONS: &[(&str, i64)] = &[
    (".mp2", UNKNOWN),
    (".mp3", UNKNOWN),
    (".m4a", UNKNOWN),
    (".m4b", UNKNOWN),
    (".m4p", UNKNOWN),
    (".ogg", UNKNOWN),
    (".oga", UNKNOWN),
    (".opus", UNKNOWN),
    (".wma", WMA),
    (".wav", WAV),
    (".wv", WAVPACK),
    (".flac", FLAC),
    (".ape", APE),
    (".aif", UNKNOWN),
    (".aiff", UNKNOWN),
    (".aifc", UNKNOWN),
];

/// Whether `.ext` is one of Lidarr's audio extensions, case aside.
pub fn is_audio_extension(extension: &str) -> bool {
    AUDIO_EXTENSIONS
        .iter()
        .any(|(e, _)| e.eq_ignore_ascii_case(extension))
}

/// `MediaFileExtensions.GetQualityForExtension`.
pub fn quality_for_extension(extension: &str) -> i64 {
    AUDIO_EXTENSIONS
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(extension))
        .map(|(_, q)| *q)
        .unwrap_or(UNKNOWN)
}

/// `GetPathExtension`: what follows the last dot of the last component.
fn path_extension(name: &str) -> String {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match file.rfind('.') {
        Some(i) => file[i..].to_string(),
        None => String::new(),
    }
}

/// `QualityParser.ParseQuality(name, desc, fileBitrate, fileSampleSize)`.
pub fn parse_quality(
    name: &str,
    desc: Option<&str>,
    file_bitrate: i64,
    file_sample_size: i64,
) -> ParsedAudioQuality {
    let desc = desc.filter(|d| !d.trim().is_empty());
    if name.trim().is_empty() && desc.is_none() {
        return ParsedAudioQuality::default();
    }
    let normalized = name.replace('_', " ").trim().to_lowercase();
    let mut result = parse_quality_modifiers(name, &normalized);

    if let Some(desc) = desc {
        let codec = parse_codec(desc);
        let quality = find_quality(codec, file_bitrate, file_sample_size);
        if quality != UNKNOWN {
            result.quality.quality_id = quality;
            result.quality_source = DetectionSource::TagLib;
            return result;
        }
    }

    let codec = parse_codec(&normalized);
    let bitrate = parse_bit_rate(&normalized);
    let s24 = SAMPLE_SIZE_RE
        .captures(&normalized)
        .is_some_and(|c| c.success("S24"));

    result.quality.quality_id = match codec {
        Codec::Mp1 | Codec::Mp2 => UNKNOWN,
        Codec::Mp3Vbr => match bitrate {
            BitRate::VbrV0 => MP3_VBR,
            BitRate::VbrV2 => MP3_VBR_V2,
            _ => UNKNOWN,
        },
        Codec::Mp3Cbr => match bitrate {
            BitRate::B096 => MP3_096,
            BitRate::B128 => MP3_128,
            BitRate::B160 => MP3_160,
            BitRate::B192 => MP3_192,
            BitRate::B256 => MP3_256,
            BitRate::B320 => MP3_320,
            _ => UNKNOWN,
        },
        Codec::Flac => {
            if s24 {
                FLAC_24
            } else {
                FLAC
            }
        }
        Codec::Alac => {
            if s24 {
                ALAC_24
            } else {
                ALAC
            }
        }
        Codec::WavPack => WAVPACK,
        Codec::Ape => APE,
        Codec::Wma => WMA,
        Codec::Wav => WAV,
        Codec::Aac => match bitrate {
            BitRate::B192 => AAC_192,
            BitRate::B256 => AAC_256,
            BitRate::B320 => AAC_320,
            _ => AAC_VBR,
        },
        Codec::Ogg | Codec::Opus => match bitrate {
            BitRate::B160 => VORBIS_Q5,
            BitRate::B192 => VORBIS_Q6,
            BitRate::B224 => VORBIS_Q7,
            BitRate::B256 => VORBIS_Q8,
            BitRate::B320 => VORBIS_Q9,
            BitRate::B500 => VORBIS_Q10,
            _ => UNKNOWN,
        },
        Codec::Unknown => match bitrate {
            BitRate::B192 => MP3_192,
            BitRate::B256 => MP3_256,
            BitRate::B320 => MP3_320,
            _ if WEB_RE.is_match(&normalized) => MP3_320,
            _ => UNKNOWN,
        },
    };

    // Based on the extension, when the name has no invalid path character.
    if result.quality.quality_id == UNKNOWN && !contains_invalid_path_chars(name) {
        result.quality.quality_id = quality_for_extension(&path_extension(name));
        result.quality_source = DetectionSource::Extension;
    }
    result
}

/// `Path.GetInvalidPathChars()` on Linux: NUL alone.
fn contains_invalid_path_chars(name: &str) -> bool {
    name.contains('\0')
}

/// `QualityParser.ParseCodec`.
pub fn parse_codec(name: &str) -> Codec {
    if name.trim().is_empty() {
        return Codec::Unknown;
    }
    let Some(caps) = CODEC_RE.captures(name) else {
        return Codec::Unknown;
    };
    [
        ("FLAC", Codec::Flac),
        ("ALAC", Codec::Alac),
        ("WMA", Codec::Wma),
        ("WAV", Codec::Wav),
        ("AAC", Codec::Aac),
        ("OGG", Codec::Ogg),
        ("OPUS", Codec::Opus),
        ("MP1", Codec::Mp1),
        ("MP2", Codec::Mp2),
        ("MP3VBR", Codec::Mp3Vbr),
        ("MP3CBR", Codec::Mp3Cbr),
        ("WAVPACK", Codec::WavPack),
        ("APE", Codec::Ape),
    ]
    .into_iter()
    .find(|(group, _)| caps.success(group))
    .map(|(_, codec)| codec)
    .unwrap_or(Codec::Unknown)
}

fn parse_bit_rate(name: &str) -> BitRate {
    let Some(caps) = BIT_RATE_RE.captures(name) else {
        return BitRate::Unknown;
    };
    [
        ("B096", BitRate::B096),
        ("B128", BitRate::B128),
        ("B160", BitRate::B160),
        ("B192", BitRate::B192),
        ("B224", BitRate::B224),
        ("B256", BitRate::B256),
        ("B320", BitRate::B320),
        ("B500", BitRate::B500),
        ("VBRV0", BitRate::VbrV0),
        ("VBRV2", BitRate::VbrV2),
    ]
    .into_iter()
    .find(|(group, _)| caps.success(group))
    .map(|(_, rate)| rate)
    .unwrap_or(BitRate::Unknown)
}

/// `FindQuality`: a tag's codec with the file's bit rate and sample size.
fn find_quality(codec: Codec, bitrate: i64, sample_size: i64) -> i64 {
    match codec {
        Codec::Mp1 | Codec::Mp2 | Codec::Unknown => UNKNOWN,
        Codec::Mp3Vbr => MP3_VBR,
        Codec::Mp3Cbr => match bitrate {
            8 => MP3_008,
            16 => MP3_016,
            24 => MP3_024,
            32 => MP3_032,
            40 => MP3_040,
            48 => MP3_048,
            56 => MP3_056,
            64 => MP3_064,
            80 => MP3_080,
            96 => MP3_096,
            112 => MP3_112,
            128 => MP3_128,
            160 => MP3_160,
            192 => MP3_192,
            224 => MP3_224,
            256 => MP3_256,
            320 => MP3_320,
            _ => UNKNOWN,
        },
        Codec::Flac => {
            if sample_size == 24 {
                FLAC_24
            } else {
                FLAC
            }
        }
        Codec::Alac => {
            if sample_size == 24 {
                ALAC_24
            } else {
                ALAC
            }
        }
        Codec::WavPack => WAVPACK,
        Codec::Ape => APE,
        Codec::Wma => WMA,
        Codec::Wav => WAV,
        Codec::Aac => match bitrate {
            192 => AAC_192,
            256 => AAC_256,
            320 => AAC_320,
            _ => AAC_VBR,
        },
        Codec::Ogg => match bitrate {
            160 => VORBIS_Q5,
            192 => VORBIS_Q6,
            224 => VORBIS_Q7,
            256 => VORBIS_Q8,
            320 => VORBIS_Q9,
            500 => VORBIS_Q10,
            _ => UNKNOWN,
        },
        Codec::Opus => match bitrate {
            b if b < 130 => UNKNOWN,
            b if b < 180 => VORBIS_Q5,
            b if b < 205 => VORBIS_Q6,
            b if b < 240 => VORBIS_Q7,
            b if b < 290 => VORBIS_Q8,
            b if b < 410 => VORBIS_Q9,
            _ => VORBIS_Q10,
        },
    }
}

/// `ParseQualityModifiers`: proper, repack, version and real.
fn parse_quality_modifiers(name: &str, normalized: &str) -> ParsedAudioQuality {
    let mut result = ParsedAudioQuality::default();
    let version = VERSION_RE
        .captures(normalized)
        .and_then(|c| c.value("version").and_then(|v| v.parse::<i64>().ok()));
    if let Some(v) = version {
        result.quality.version = v;
    }
    if PROPER_RE.is_match(normalized) {
        result.quality.version = version.map(|v| v + 1).unwrap_or(2);
    }
    if REPACK_RE.is_match(normalized) {
        result.quality.version = version.map(|v| v + 1).unwrap_or(2);
        result.quality.is_repack = true;
    }
    let real = REAL_RE.captures_iter(name).len() as i64;
    if real > 0 {
        result.quality.real = real;
    }
    result
}
