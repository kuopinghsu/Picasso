//! Library records shared by the database, the scanner, and the UI.

use std::path::Path;

/// Video extensions Picasso indexes and plays through FFmpeg.
pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "m4v", "mov", "qt", "avi", "mkv", "webm", "wmv", "asf", "flv", "mpg", "mpeg", "m2v",
    "mts", "m2ts", "3gp", "3g2", "vob", "ogv", "dv",
];

const HEIC_EXTS: &[&str] = &["heic", "heif", "hif"];

/// 1826-01-01 UTC, before the oldest surviving photograph. An earlier date
/// taken from a file is a placeholder, not when the photo was taken.
pub const EARLIEST_PHOTO: i64 = -4_544_208_000;

const RAW_EXTS: &[&str] = &[
    "3fr", "ari", "arw", "cr2", "cr3", "crm", "crw", "dcr", "dcs", "dng", "erf", "fff", "iiq",
    "kdc", "mef", "mos", "mrw", "nef", "nrw", "orf", "ori", "pef", "qtk", "raf", "raw", "rw2",
    "rwl", "srw", "x3f",
];

#[derive(Clone, Debug)]
pub struct Folder {
    pub id: i64,
    pub path: String,
    pub count: i64,
}

#[derive(Clone, Debug)]
pub struct Album {
    pub id: i64,
    pub name: String,
    pub count: i64,
}

#[derive(Clone, Debug)]
pub struct Photo {
    pub id: i64,
    pub folder_id: i64,
    pub path: String,
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub taken_at: i64,
    pub modified_at: i64,
    pub starred: bool,
    pub caption: String,
    pub camera: String,
    pub lens: String,
    /// Focal length in millimeters, 35 mm equivalent when known; 0 when unknown.
    pub focal_mm: f32,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    pub pin_lat: Option<f64>,
    pub pin_lon: Option<f64>,
    /// Clockwise turn chosen in Picasso: 0, 90, 180, or 270 degrees. Stored
    /// only in the catalog and applied on screen; the file is never rewritten.
    pub rotation: i32,
    /// Running time in seconds for a video, 0 for a still photo.
    pub duration: f64,
}

/// Seconds a clock is ahead of UTC, from text such as `+01:00` (as EXIF
/// writes it), `UTC-5`, `+8`, `+0530`, or `+01:02:30`. `Z` and `UTC` alone
/// are 0; blank text is no offset.
pub fn parse_utc_offset(text: &str) -> Option<i32> {
    let mut text = text.trim();
    if text.is_empty() {
        return None;
    }
    for prefix in ["UTC", "GMT", "utc", "gmt"] {
        text = text.strip_prefix(prefix).unwrap_or(text).trim_start();
    }
    if text.is_empty() || text == "Z" {
        return Some(0);
    }
    let (sign, rest) = match text.as_bytes()[0] {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => (1, text),
    };
    let parts: Vec<&str> = if rest.contains(':') {
        rest.split(':').collect()
    } else if rest.len() == 4 {
        vec![&rest[..2], &rest[2..]]
    } else {
        vec![rest]
    };
    if parts.is_empty()
        || parts.len() > 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let number = |index: usize| {
        parts
            .get(index)
            .map_or(Some(0), |part| part.parse::<i32>().ok())
    };
    let (hours, minutes, seconds) = (number(0)?, number(1)?, number(2)?);
    (hours <= 23 && minutes < 60 && seconds < 60)
        .then_some(sign * (hours * 3600 + minutes * 60 + seconds))
}

/// `+01:00`, or `+01:02:30` when there are seconds.
pub fn format_utc_offset(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let all = seconds.unsigned_abs();
    let (hours, minutes, rest) = (all / 3600, all / 60 % 60, all % 60);
    if rest == 0 {
        format!("{sign}{hours:02}:{minutes:02}")
    } else {
        format!("{sign}{hours:02}:{minutes:02}:{rest:02}")
    }
}

/// Adds `delta` degrees to a rotation and normalizes it to 0, 90, 180, or 270.
pub fn turn(rotation: i32, delta: i32) -> i32 {
    (rotation + delta).div_euclid(90).rem_euclid(4) * 90
}

impl Photo {
    /// User pin if one was placed, otherwise the camera GPS coordinate.
    pub fn place(&self) -> Option<(f64, f64)> {
        match (self.pin_lat, self.pin_lon) {
            (Some(lat), Some(lon)) => Some((lat, lon)),
            _ => match (self.gps_lat, self.gps_lon) {
                (Some(lat), Some(lon)) => Some((lat, lon)),
                _ => None,
            },
        }
    }

    pub fn pinned(&self) -> bool {
        self.pin_lat.is_some() && self.pin_lon.is_some()
    }

    pub fn is_video(&self) -> bool {
        is_video_path(Path::new(&self.path))
    }
}

/// A file or folder a scan could not read, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Unreadable {
    pub path: String,
    pub reason: String,
    /// A folder that could not be listed, rather than one file.
    pub folder: bool,
    /// Size and modification time of a file, so an unchanged one isn't read
    /// again on every scan.
    pub bytes: u64,
    pub modified_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    DateNewest,
    DateOldest,
    Name,
    /// Largest file first.
    SizeLargest,
    SizeSmallest,
    /// The file's modification time, newest first.
    ModifiedNewest,
    ModifiedOldest,
    /// By file extension, then by name.
    Type,
}

impl Sort {
    /// Whether the grid goes in days by when the photos were taken, with the
    /// date strip beside it. Any other order is one list of photos with their
    /// file names under them.
    pub fn by_date(self) -> bool {
        matches!(self, Sort::DateNewest | Sort::DateOldest)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nav {
    Library,
    Starred,
    Folder(i64),
    /// A subfolder inside an added folder, with everything below it.
    Dir(String),
    Album(i64),
    /// Every Trip, to find and open one.
    Trips,
    /// The photos of a Trip that are in the library now.
    Trip(i64),
    Places,
    /// When, where, and with what the library's photos were taken.
    Statistics,
    /// The countries and states where geotagged photos were taken.
    TravelMap,
}

#[derive(Clone, Debug)]
pub struct NewPhoto {
    pub folder_id: i64,
    pub path: String,
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub taken_at: i64,
    pub modified_at: i64,
    pub camera: String,
    pub lens: String,
    pub focal_mm: f32,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    pub duration: f64,
}

pub fn is_video_path(path: &Path) -> bool {
    extension_in(path, VIDEO_EXTS)
}

/// Files the library indexes: every photo and video type Picasso knows.
pub fn is_media_path(path: &Path) -> bool {
    FileType::of(path).is_some()
}

/// Whether Settings → File types currently shows this path in the library.
pub fn type_shown(path: &Path, shown: &[FileType]) -> bool {
    FileType::of(path).is_some_and(|kind| shown.contains(&kind))
}

/// Quick filter on the library grid: photos, videos, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaKind {
    #[default]
    All,
    Photos,
    Videos,
}

impl MediaKind {
    pub const ALL: [MediaKind; 3] = [MediaKind::All, MediaKind::Photos, MediaKind::Videos];

    /// English name, translated by the caller.
    pub fn label(self) -> &'static str {
        match self {
            MediaKind::All => "All",
            MediaKind::Photos => "Photos",
            MediaKind::Videos => "Videos",
        }
    }

    pub fn matches(self, photo: &Photo) -> bool {
        match self {
            MediaKind::All => true,
            MediaKind::Photos => !photo.is_video(),
            MediaKind::Videos => photo.is_video(),
        }
    }
}

/// Groups of the extensions Picasso indexes. Settings → File types turns each
/// group on or off to show or hide it in the library; matching is
/// case-insensitive. Scans still index every group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Jpeg,
    Png,
    Gif,
    Webp,
    Bmp,
    Tiff,
    Heic,
    Raw,
    Video,
}

impl FileType {
    pub const ALL: [FileType; 9] = [
        FileType::Jpeg,
        FileType::Png,
        FileType::Gif,
        FileType::Webp,
        FileType::Bmp,
        FileType::Tiff,
        FileType::Heic,
        FileType::Raw,
        FileType::Video,
    ];

    /// Name kept in the settings file.
    pub fn code(self) -> &'static str {
        match self {
            FileType::Jpeg => "jpeg",
            FileType::Png => "png",
            FileType::Gif => "gif",
            FileType::Webp => "webp",
            FileType::Bmp => "bmp",
            FileType::Tiff => "tiff",
            FileType::Heic => "heic",
            FileType::Raw => "raw",
            FileType::Video => "video",
        }
    }

    pub fn from_code(code: &str) -> Option<FileType> {
        FileType::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// English name, translated by the caller.
    pub fn label(self) -> &'static str {
        match self {
            FileType::Jpeg => "JPEG",
            FileType::Png => "PNG",
            FileType::Gif => "GIF",
            FileType::Webp => "WebP",
            FileType::Bmp => "BMP",
            FileType::Tiff => "TIFF",
            FileType::Heic => "HEIC / HEIF",
            FileType::Raw => "Camera RAW",
            FileType::Video => "Videos",
        }
    }

    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            FileType::Jpeg => &["jpg", "jpeg"],
            FileType::Png => &["png"],
            FileType::Gif => &["gif"],
            FileType::Webp => &["webp"],
            FileType::Bmp => &["bmp"],
            FileType::Tiff => &["tif", "tiff"],
            FileType::Heic => HEIC_EXTS,
            FileType::Raw => RAW_EXTS,
            FileType::Video => VIDEO_EXTS,
        }
    }

    pub fn of(path: &Path) -> Option<FileType> {
        FileType::ALL
            .into_iter()
            .find(|kind| extension_in(path, kind.extensions()))
    }
}

/// `m:ss`, or `h:mm:ss` from one hour up.
pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).floor() as u64;
    let (hours, minutes, secs) = (total / 3600, (total / 60) % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

pub fn is_heic_path(path: &Path) -> bool {
    extension_in(path, HEIC_EXTS)
}

pub fn is_raw_path(path: &Path) -> bool {
    extension_in(path, RAW_EXTS)
}

fn extension_in(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            extensions
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
        .unwrap_or(false)
}

pub fn folder_label(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string())
}

/// Pixel size of a photo as displayed: camera orientation first, then the
/// rotation stored in the catalog.
pub fn displayed_size(photo: &Photo) -> (f32, f32) {
    let (w, h) = (photo.width.max(1) as f32, photo.height.max(1) as f32);
    if photo.rotation.rem_euclid(180) == 90 {
        (h, w)
    } else {
        (w, h)
    }
}

/// The text after the last dot of a file name, as `Path::extension` finds
/// it: a name that only starts with a dot, such as `.jpg`, has none. Sort by
/// File type orders by the same text in `db.rs`.
pub fn file_extension(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty()).then_some(extension)
}

pub fn format_bytes(bytes: u64) -> String {
    bytes_in(bytes, crate::i18n::current())
}

fn bytes_in(bytes: u64, lang: crate::i18n::Lang) -> String {
    use crate::i18n::Lang;
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let n = bytes as f64;
    let text = if n < KB {
        format!("{bytes} B")
    } else if n < MB {
        format!("{:.0} KB", n / KB)
    } else if n < GB {
        format!("{:.1} MB", n / MB)
    } else {
        format!("{:.2} GB", n / GB)
    };
    match lang {
        // French counts in octets: o, Ko, Mo, Go.
        Lang::French => text.replace('.', ",").replace('B', "o"),
        Lang::German | Lang::Spanish | Lang::Italian | Lang::Portuguese => text.replace('.', ","),
        _ => text,
    }
}

pub fn format_day(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| long_date(&dt.with_timezone(&chrono::Local), crate::i18n::current()))
        .unwrap_or_else(|| crate::i18n::tr("Unknown date").to_string())
}

/// Local calendar day of `ts`, for grouping photos by the day `format_day`
/// names. `None` where `format_day` says "Unknown date".
pub fn day_key(ts: i64) -> Option<i32> {
    use chrono::Datelike;
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.with_timezone(&chrono::Local).num_days_from_ce())
}

pub fn format_timestamp(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| {
            let dt = dt.with_timezone(&chrono::Local);
            format!(
                "{}  {}",
                long_date(&dt, crate::i18n::current()),
                dt.format("%H:%M")
            )
        })
        .unwrap_or_else(|| crate::i18n::tr("Unknown date").to_string())
}

/// Date of `ts` without the weekday, for narrow places.
pub fn format_date(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| plain_date(&dt.with_timezone(&chrono::Local), crate::i18n::current()))
        .unwrap_or_else(|| crate::i18n::tr("Unknown date").to_string())
}

/// Date and time of `ts` on two lines, the month shortened, for the narrow
/// value column of photo details.
pub fn format_date_time_lines(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| {
            let dt = dt.with_timezone(&chrono::Local);
            format!(
                "{}\n{}",
                medium_date(&dt, crate::i18n::current()),
                dt.format("%H:%M")
            )
        })
        .unwrap_or_else(|| crate::i18n::tr("Unknown date").to_string())
}

/// Date with the month shortened, as "Dec 16, 2026" or "16.12.2026".
fn medium_date<Tz: chrono::TimeZone>(dt: &chrono::DateTime<Tz>, lang: crate::i18n::Lang) -> String
where
    Tz::Offset: std::fmt::Display,
{
    use crate::i18n::Lang;
    use chrono::Datelike;
    let (year, month, day) = (dt.year(), dt.month(), dt.day());
    let short = short_month_in(lang, month);
    match lang {
        Lang::English => format!("{short} {day}, {year}"),
        Lang::German => format!("{day:02}.{month:02}.{year}"),
        Lang::French | Lang::Spanish | Lang::Italian | Lang::Portuguese => {
            format!("{day} {short} {year}")
        }
        Lang::TraditionalChinese | Lang::SimplifiedChinese | Lang::Japanese | Lang::Korean => {
            plain_date(dt, lang)
        }
    }
}

/// Date without the weekday, written the way the language writes dates.
fn plain_date<Tz: chrono::TimeZone>(dt: &chrono::DateTime<Tz>, lang: crate::i18n::Lang) -> String
where
    Tz::Offset: std::fmt::Display,
{
    use crate::i18n::Lang;
    use chrono::Datelike;
    let (year, month, day) = (dt.year(), dt.month(), dt.day());
    let name = month_name(lang, month);
    match lang {
        Lang::English => format!("{name} {day}, {year}"),
        Lang::TraditionalChinese | Lang::SimplifiedChinese | Lang::Japanese => {
            format!("{year}年{month}月{day}日")
        }
        Lang::Korean => format!("{year}년 {month}월 {day}일"),
        Lang::German => format!("{day}. {name} {year}"),
        Lang::Spanish | Lang::Portuguese => format!("{day} de {name} de {year}"),
        Lang::French => {
            let day = if day == 1 {
                "1er".to_string()
            } else {
                day.to_string()
            };
            format!("{day} {name} {year}")
        }
        Lang::Italian => format!("{day} {name} {year}"),
    }
}

/// Weekday and date, written the way the language writes dates.
fn long_date<Tz: chrono::TimeZone>(dt: &chrono::DateTime<Tz>, lang: crate::i18n::Lang) -> String
where
    Tz::Offset: std::fmt::Display,
{
    use crate::i18n::Lang;
    use chrono::Datelike;
    let weekday = dt.weekday().num_days_from_sunday() as usize;
    let (year, month, day) = (dt.year(), dt.month(), dt.day());
    match lang {
        Lang::English => dt.format("%A, %B %-d, %Y").to_string(),
        Lang::TraditionalChinese | Lang::SimplifiedChinese => {
            const DAYS: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];
            format!("{year}年{month}月{day}日 星期{}", DAYS[weekday])
        }
        Lang::Japanese => {
            const DAYS: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];
            format!("{year}年{month}月{day}日（{}）", DAYS[weekday])
        }
        Lang::Korean => {
            const DAYS: [&str; 7] = ["일", "월", "화", "수", "목", "금", "토"];
            format!("{year}년 {month}월 {day}일 {}요일", DAYS[weekday])
        }
        Lang::German => {
            const DAYS: [&str; 7] = [
                "Sonntag",
                "Montag",
                "Dienstag",
                "Mittwoch",
                "Donnerstag",
                "Freitag",
                "Samstag",
            ];
            format!(
                "{}, {day}. {} {year}",
                DAYS[weekday],
                month_name(lang, month)
            )
        }
        Lang::Spanish => {
            const DAYS: [&str; 7] = [
                "domingo",
                "lunes",
                "martes",
                "miércoles",
                "jueves",
                "viernes",
                "sábado",
            ];
            format!(
                "{}, {day} de {} de {year}",
                DAYS[weekday],
                month_name(lang, month)
            )
        }
        Lang::French => {
            const DAYS: [&str; 7] = [
                "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
            ];
            let day = if day == 1 {
                "1er".to_string()
            } else {
                day.to_string()
            };
            format!("{} {day} {} {year}", DAYS[weekday], month_name(lang, month))
        }
        Lang::Italian => {
            const DAYS: [&str; 7] = [
                "domenica",
                "lunedì",
                "martedì",
                "mercoledì",
                "giovedì",
                "venerdì",
                "sabato",
            ];
            format!("{} {day} {} {year}", DAYS[weekday], month_name(lang, month))
        }
        Lang::Portuguese => {
            const DAYS: [&str; 7] = [
                "domingo",
                "segunda-feira",
                "terça-feira",
                "quarta-feira",
                "quinta-feira",
                "sexta-feira",
                "sábado",
            ];
            format!(
                "{}, {day} de {} de {year}",
                DAYS[weekday],
                month_name(lang, month)
            )
        }
    }
}

/// Month and year, written the way the language writes them, as the date
/// strip names the part of the library under the pointer.
pub fn format_month(year: i32, month: u32) -> String {
    month_year(year, month, crate::i18n::current())
}

fn month_year(year: i32, month: u32, lang: crate::i18n::Lang) -> String {
    use crate::i18n::Lang;
    match lang {
        Lang::TraditionalChinese | Lang::SimplifiedChinese | Lang::Japanese => {
            format!("{year}年{month}月")
        }
        Lang::Korean => format!("{year}년 {month}월"),
        Lang::Spanish | Lang::Portuguese => format!("{} de {year}", month_name(lang, month)),
        Lang::English | Lang::German | Lang::French | Lang::Italian => {
            format!("{} {year}", month_name(lang, month))
        }
    }
}

/// Short name of `month` (1 to 12) for a chart axis.
pub fn short_month(month: u32) -> String {
    short_month_in(crate::i18n::current(), month)
}

fn short_month_in(lang: crate::i18n::Lang, month: u32) -> String {
    use crate::i18n::Lang;
    match lang {
        Lang::TraditionalChinese | Lang::SimplifiedChinese | Lang::Japanese => format!("{month}月"),
        Lang::Korean => format!("{month}월"),
        Lang::French => {
            const FRENCH: [&str; 12] = [
                "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.",
                "nov.", "déc.",
            ];
            FRENCH[(month.clamp(1, 12) - 1) as usize].to_string()
        }
        _ => month_name(lang, month).chars().take(3).collect(),
    }
}

/// Short name of a weekday for a chart axis, counting from Monday at 0.
pub fn short_weekday(day: usize) -> &'static str {
    use crate::i18n::Lang;
    let names: [&str; 7] = match crate::i18n::current() {
        Lang::English => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        Lang::TraditionalChinese => ["週一", "週二", "週三", "週四", "週五", "週六", "週日"],
        Lang::SimplifiedChinese => ["周一", "周二", "周三", "周四", "周五", "周六", "周日"],
        Lang::Japanese => ["月", "火", "水", "木", "金", "土", "日"],
        Lang::Korean => ["월", "화", "수", "목", "금", "토", "일"],
        Lang::German => ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
        Lang::Spanish => ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
        Lang::French => ["lun", "mar", "mer", "jeu", "ven", "sam", "dim"],
        Lang::Italian => ["lun", "mar", "mer", "gio", "ven", "sab", "dom"],
        Lang::Portuguese => ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"],
    };
    names[day.min(6)]
}

/// Full name of `month` (1 to 12) in a language that spells months out.
/// The others number them.
fn month_name(lang: crate::i18n::Lang, month: u32) -> &'static str {
    use crate::i18n::Lang;
    const ENGLISH: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const GERMAN: [&str; 12] = [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    const SPANISH: [&str; 12] = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    const FRENCH: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    const ITALIAN: [&str; 12] = [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ];
    const PORTUGUESE: [&str; 12] = [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ];
    let names = match lang {
        Lang::German => &GERMAN,
        Lang::Spanish => &SPANISH,
        Lang::French => &FRENCH,
        Lang::Italian => &ITALIAN,
        Lang::Portuguese => &PORTUGUESE,
        _ => &ENGLISH,
    };
    names[(month.clamp(1, 12) - 1) as usize]
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_utc_offsets() {
        assert_eq!(parse_utc_offset("+01:00"), Some(3600));
        assert_eq!(parse_utc_offset(" -05:30 "), Some(-19_800));
        assert_eq!(parse_utc_offset("UTC+8"), Some(28_800));
        assert_eq!(parse_utc_offset("GMT -3"), Some(-10_800));
        assert_eq!(parse_utc_offset("+0545"), Some(20_700));
        assert_eq!(parse_utc_offset("+01:02:30"), Some(3750));
        assert_eq!(parse_utc_offset("Z"), Some(0));
        assert_eq!(parse_utc_offset("UTC"), Some(0));
        for bad in [
            "",
            "   ",
            "+1:60",
            "+24:00",
            "1h",
            "+01:00:00:00",
            "--1",
            "+:30",
            "港口",
        ] {
            assert_eq!(parse_utc_offset(bad), None, "{bad}");
        }
        assert_eq!(format_utc_offset(3600), "+01:00");
        assert_eq!(format_utc_offset(-19_800), "-05:30");
        assert_eq!(format_utc_offset(3750), "+01:02:30");
        assert_eq!(format_utc_offset(0), "+00:00");
    }

    #[test]
    fn recognizes_heic_and_camera_raw() {
        assert_eq!(
            FileType::of(Path::new("IMG_0001.HEIC")),
            Some(FileType::Heic)
        );
        assert!(is_heic_path(Path::new("photo.heif")));
        assert_eq!(FileType::of(Path::new("DSC_0001.NEF")), Some(FileType::Raw));
        assert_eq!(FileType::of(Path::new("B0001234.3fr")), Some(FileType::Raw));
        assert!(is_raw_path(Path::new("capture.FFF")));
        assert!(is_raw_path(Path::new("compact.NRW")));
        assert!(!is_raw_path(Path::new("picture.jpg")));
        assert!(!is_heic_path(Path::new("picture.jpg")));
        assert!(is_video_path(Path::new("clip.MOV")));
        assert!(is_media_path(Path::new("clip.mp4")));
        assert_eq!(FileType::of(Path::new("clip.mp4")), Some(FileType::Video));
    }

    #[test]
    fn file_types_filter_the_library_without_stopping_scans() {
        let shown = [FileType::Jpeg];
        assert!(is_media_path(Path::new("clip.mp4")));
        assert!(is_media_path(Path::new("shot.NEF")));
        assert!(type_shown(Path::new("a.jpg"), &shown));
        assert!(!type_shown(Path::new("clip.mp4"), &shown));
        assert!(!type_shown(Path::new("shot.NEF"), &shown));
        assert!(type_shown(Path::new("clip.mp4"), &FileType::ALL));
        assert!(type_shown(Path::new("shot.NEF"), &FileType::ALL));
    }

    #[test]
    fn file_extensions_match_paths() {
        for name in [
            "a.jpg", "b.tar.gz", "README", ".jpg", "..jpg", "a.", ".a.PNG", ".",
        ] {
            assert_eq!(
                file_extension(name),
                Path::new(name).extension().and_then(|ext| ext.to_str()),
                "{name}"
            );
        }
    }

    #[test]
    fn only_date_sorts_go_in_days() {
        assert!(Sort::DateNewest.by_date());
        assert!(Sort::DateOldest.by_date());
        for sort in [
            Sort::Name,
            Sort::SizeLargest,
            Sort::SizeSmallest,
            Sort::ModifiedNewest,
            Sort::ModifiedOldest,
            Sort::Type,
        ] {
            assert!(!sort.by_date(), "{sort:?}");
        }
    }

    #[test]
    fn every_extension_has_one_file_type() {
        let all: Vec<&str> = FileType::ALL
            .iter()
            .flat_map(|kind| kind.extensions().iter().copied())
            .collect();
        for ext in &all {
            assert_eq!(all.iter().filter(|other| *other == ext).count(), 1, "{ext}");
            assert_eq!(*ext, ext.to_ascii_lowercase());
        }
        assert_eq!(FileType::of(Path::new("B0000008.3FR")), Some(FileType::Raw));
        assert_eq!(FileType::of(Path::new("a.JPEG")), Some(FileType::Jpeg));
        assert_eq!(FileType::of(Path::new("notes.txt")), None);
        for kind in FileType::ALL {
            assert_eq!(FileType::from_code(kind.code()), Some(kind));
        }
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(0.4), "0:00");
        assert_eq!(format_duration(75.9), "1:15");
        assert_eq!(format_duration(3725.0), "1:02:05");
    }

    #[test]
    fn writes_dates_per_language() {
        use crate::i18n::Lang;
        let dt = chrono::DateTime::from_timestamp(1_785_888_000, 0).unwrap();
        assert_eq!(long_date(&dt, Lang::English), "Wednesday, August 5, 2026");
        assert_eq!(
            long_date(&dt, Lang::TraditionalChinese),
            "2026年8月5日 星期三"
        );
        assert_eq!(long_date(&dt, Lang::Japanese), "2026年8月5日（水）");
        assert_eq!(long_date(&dt, Lang::Korean), "2026년 8월 5일 수요일");
        assert_eq!(long_date(&dt, Lang::German), "Mittwoch, 5. August 2026");
        assert_eq!(
            long_date(&dt, Lang::Spanish),
            "miércoles, 5 de agosto de 2026"
        );
        assert_eq!(long_date(&dt, Lang::French), "mercredi 5 août 2026");
        assert_eq!(long_date(&dt, Lang::Italian), "mercoledì 5 agosto 2026");
        assert_eq!(
            long_date(&dt, Lang::Portuguese),
            "quarta-feira, 5 de agosto de 2026"
        );

        assert_eq!(plain_date(&dt, Lang::English), "August 5, 2026");
        assert_eq!(plain_date(&dt, Lang::Japanese), "2026年8月5日");
        assert_eq!(plain_date(&dt, Lang::Korean), "2026년 8월 5일");
        assert_eq!(plain_date(&dt, Lang::German), "5. August 2026");
        assert_eq!(plain_date(&dt, Lang::Spanish), "5 de agosto de 2026");
        assert_eq!(plain_date(&dt, Lang::French), "5 août 2026");
        assert_eq!(medium_date(&dt, Lang::English), "Aug 5, 2026");
        assert_eq!(medium_date(&dt, Lang::German), "05.08.2026");
        assert_eq!(medium_date(&dt, Lang::Spanish), "5 ago 2026");
        assert_eq!(medium_date(&dt, Lang::French), "5 août 2026");
        assert_eq!(medium_date(&dt, Lang::Korean), "2026년 8월 5일");

        assert_eq!(month_year(2026, 8, Lang::English), "August 2026");
        assert_eq!(month_year(2026, 8, Lang::TraditionalChinese), "2026年8月");
        assert_eq!(month_year(2026, 8, Lang::Korean), "2026년 8월");
        assert_eq!(month_year(2026, 3, Lang::German), "März 2026");
        assert_eq!(month_year(2026, 8, Lang::Spanish), "agosto de 2026");
        assert_eq!(month_year(2026, 8, Lang::French), "août 2026");
    }

    #[test]
    fn sizes_use_the_decimal_mark_of_the_language() {
        use crate::i18n::Lang;
        assert_eq!(bytes_in(512, Lang::German), "512 B");
        assert_eq!(bytes_in(1_572_864, Lang::English), "1.5 MB");
        assert_eq!(bytes_in(1_572_864, Lang::TraditionalChinese), "1.5 MB");
        assert_eq!(bytes_in(1_572_864, Lang::German), "1,5 MB");
        assert_eq!(
            bytes_in(3 * 1024 * 1024 * 1024 / 2, Lang::French),
            "1,50 Go"
        );
        assert_eq!(bytes_in(512, Lang::French), "512 o");
        assert_eq!(bytes_in(2048, Lang::French), "2 Ko");
    }

    #[test]
    fn rotation_wraps_in_quarter_turns() {
        assert_eq!(turn(0, 90), 90);
        assert_eq!(turn(270, 90), 0);
        assert_eq!(turn(0, -90), 270);
        assert_eq!(turn(180, -450), 90);
    }
}
