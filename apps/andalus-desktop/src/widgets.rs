//! The desktop's own widgets: what each one is (name, size, choices) and how it is drawn. One
//! table, [`DEFS`], and one `match`: a new widget is an entry and a function, and is then in the
//! gallery, on the page, in the presets (`type = "andalus:<id>"`) and in the tests.
//!
//! The same drawing serves the desktop (desk.rs), the arranging screen (arrange.rs) and pictures.
//! Nothing here reads the computer: all that is shown comes from feed.rs.
use crate::fonts::Own;
use crate::card::{self, Painter, Theme};
use crate::feed::{Data, Need};
use crate::look::{self, Look, Shade, Wall};
use crate::{battery, cities, hijri, i18n, more, procs, sysstat, todo, visual};
use gtk::{gdk, gio, glib, graphene, gsk, pango, prelude::*};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The type of our widgets in layouts and pages.
pub const PREFIX: &str = "andalus:";

/// One widget at its place, in the units of the 2560×1440 design (centre and size).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    /// "andalus:clock", or a type of Noctalia's
    pub kind: String,
    pub cx: f64,
    pub cy: f64,
    pub w: f64,
    pub h: f64,
    pub settings: toml::Table,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Time,
    System,
    Sound,
    Personal,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Time, Group::System, Group::Sound, Group::Personal];
    pub fn name(self) -> &'static str {
        match self {
            Group::Time => i18n::t("Time", "الوقت"),
            Group::System => i18n::t("System", "النظام"),
            Group::Sound => i18n::t("Sound", "الصوت"),
            Group::Personal => i18n::t("Personal", "شخصي"),
        }
    }
}

#[derive(PartialEq)]
pub enum Input {
    /// (value, English, Arabic); the first is the default
    Pick(&'static [(&'static str, &'static str, &'static str)]),
    /// a text (the default in English and Arabic), of several lines or one
    Text(&'static str, &'static str, bool),
    /// YYYY-MM-DD
    Date,
    Picture,
    /// an installed font (fonts.rs), after the looks of the option "style" when `true`
    Font(bool),
    /// one of cities.rs (the default), and whether it can be left out
    City(&'static str, bool),
    /// one of these, or a colour of one's own ("#RRGGBB"); the first is the default
    Color(&'static [(&'static str, &'static str, &'static str)]),
    /// one of look.rs `CARDS` (the default), or a colour of one's own
    Card(&'static str),
    /// from, to, step: a whole number; not there: look.rs `usual`
    Scale(i32, i32, i32),
    /// a folder with pictures
    Folder,
    /// installed apps (their desktop files' names, one on each line)
    Apps,
}

impl Input {
    /// What stands for "as it is by itself".
    pub fn first(&self) -> &'static str {
        match self {
            Input::Pick(l) | Input::Color(l) => l[0].0,
            Input::Card(d) => d,
            _ => "",
        }
    }
}

pub struct Opt {
    pub key: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    pub input: Input,
}

pub struct Def {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
    pub group: Group,
    /// the size it is designed at, and the smallest it can be read at
    pub size: (f64, f64),
    pub min: (f64, f64),
    pub needs: &'static [Need],
    /// what it shows and how …
    pub opts: &'static [Opt],
    /// … and what of the look that all share can be chosen for it
    pub look: &'static [&'static [Opt]],
}

pub const fn pick(key: &'static str, en: &'static str, ar: &'static str, of: &'static [(&'static str, &'static str, &'static str)]) -> Opt {
    Opt { key, en, ar, input: Input::Pick(of) }
}

/// What every widget's look can be: its letters, its colours, its background. Made once here; a widget
/// says which of them it has, and drawing it gets them ready made (look.rs).
const LETTERS: &[Opt] = &[look::FONT, look::WEIGHT, look::SIZE, look::SHADE];
/// (for those that have their own sizes)
const LETTERS_FREE: &[Opt] = &[look::FONT, look::WEIGHT, look::SHADE];
/// (one line that fills its box)
const LINE: &[Opt] = &[look::FONTS, look::WEIGHT, look::FILL, look::SIDE, look::SHADE];
const COLOURS: &[Opt] = &[look::INK, look::ACCENT];
const WORDS: &[Opt] = &[look::TEXT_COLOR];
const ON_GLASS: &[Opt] = &[look::GLASS, look::STRENGTH, look::CORNER, look::EDGE];
const ON_NOTHING: &[Opt] = &[look::BARE, look::STRENGTH, look::CORNER, look::EDGE];
use look::{DIGITS, LANG, LANG_EN};

const HOURS: Opt = pick("hours", "Hours", "الساعات", &[("24", "24 hours", "24 ساعة"), ("12", "12 hours", "12 ساعة")]);
const STYLE: Opt = pick("style", "Style", "الشكل", &[("bold", "Bold", "عريض"), ("thin", "Thin", "رفيع"), ("serif", "Classic", "كلاسيكي"), ("hand", "Hand-written", "بخط اليد")]);
const FORMAT: Opt = pick("format", "Shows", "يعرض", &[("long", "Day and date", "اليوم والتاريخ"), ("day", "The day", "اليوم فقط"), ("short", "Without the year", "بلا السنة"), ("number", "Numbers", "أرقام")]);
const ERA: Opt = pick("era", "Calendar", "التقويم", &[("", "Gregorian", "الميلادي"), ("hijri", "Hijri", "الهجري"), ("both", "Both", "كلاهما")]);
/// (the crescent may be seen a day sooner or later than it is reckoned)
const MOON: Opt = pick("moon", "Hijri day", "اليوم الهجري", &[("", "Umm al-Qura", "أم القرى"), ("-2", "2 days back", "قبله بيومين"), ("-1", "1 day back", "قبله بيوم"), ("1", "1 day on", "بعده بيوم"), ("2", "2 days on", "بعده بيومين")]);
const PLAYS: &[(&str, &str, &str)] = &[("music", "Music only", "الموسيقى فقط"), ("all", "Videos too", "والفيديو أيضًا")];
const EVERY: Opt = pick("every", "Changes", "يتغير", &[("30", "Every 30 minutes", "كل نصف ساعة"), ("10", "Every 10 minutes", "كل 10 دقائق"), ("60", "Every hour", "كل ساعة"), ("1440", "Every day", "كل يوم"), ("0", "Only when asked", "عند الطلب فقط")]);
const TURNS: Opt = pick("every", "Changes", "يتغير", &[("60", "Every hour", "كل ساعة"), ("1", "Every minute", "كل دقيقة"), ("10", "Every 10 minutes", "كل 10 دقائق"), ("30", "Every 30 minutes", "كل نصف ساعة"), ("1440", "Every day", "كل يوم")]);

const fn text(key: &'static str, en: &'static str, ar: &'static str, input: Input) -> Opt {
    Opt { key, en, ar, input }
}

macro_rules! def {
    ($id:literal, $en:literal, $ar:literal, $group:ident, $size:expr, $min:expr, [$($need:ident),*], [$($opt:expr),* $(,)?], [$($look:expr),*]) => {
        Def { id: $id, en: $en, ar: $ar, group: Group::$group, size: $size, min: $min, needs: &[$(Need::$need),*], opts: &[$($opt),*], look: &[$($look),*] }
    };
}

pub const DEFS: &[Def] = &[
    def!("clock", "Clock", "ساعة رقمية", Time, (620.0, 200.0), (140.0, 46.0), [], [STYLE, HOURS, DIGITS], [LINE, WORDS, ON_NOTHING]),
    def!("analog", "Clock with hands", "ساعة بعقارب", Time, (320.0, 320.0), (120.0, 120.0), [],
        [pick("style", "Dial", "الميناء", &[("ticks", "Lines", "خطوط"), ("numbers", "Numbers", "أرقام"), ("plain", "Plain", "بسيط")]), DIGITS], [LETTERS, COLOURS, ON_GLASS]),
    def!("date", "Date", "التاريخ", Time, (620.0, 64.0), (160.0, 26.0), [], [FORMAT, ERA, MOON, STYLE, LANG, DIGITS], [LINE, &[look::TEXT_ACCENT], ON_NOTHING]),
    def!("leaf", "Day of the month", "يوم الشهر", Time, (240.0, 270.0), (120.0, 135.0), [],
        [pick("style", "Style", "الشكل", &[("leaf", "Calendar leaf", "ورقة تقويم"), ("plain", "Plain", "بسيط")]), ERA_ONE, MOON, LANG, DIGITS], [LETTERS, COLOURS, ON_GLASS]),
    def!("hijri", "Hijri date", "التاريخ الهجري", Time, (400.0, 200.0), (200.0, 100.0), [],
        [pick("under", "Under it", "تحته", &[("greg", "The Gregorian date", "التاريخ الميلادي"), ("none", "Nothing", "لا شيء")]), MOON, LANG, DIGITS], [LETTERS, COLOURS, ON_GLASS]),
    def!("prayer", "Prayer times", "مواقيت الصلاة", Time, (400.0, 440.0), (220.0, 242.0), [],
        [
            text("city", "City", "المدينة", Input::City("makkah", false)),
            pick("style", "Style", "الشكل", &[("list", "The whole day", "اليوم كله"), ("next", "The next one", "الصلاة القادمة"), ("row", "In a row", "في صف")]),
            pick("method", "Reckoned as", "طريقة الحساب", &[
                ("makkah", "Umm al-Qura", "أم القرى"), ("mwl", "Muslim World League", "رابطة العالم الإسلامي"), ("egypt", "Egyptian Survey", "الهيئة المصرية للمساحة"), ("karachi", "Karachi University", "جامعة كراتشي"),
                ("isna", "North America (ISNA)", "أمريكا الشمالية (ISNA)"), ("kuwait", "Kuwait", "الكويت"), ("qatar", "Qatar", "قطر"),
            ]),
            pick("asr", "Asr", "العصر", &[("", "Shafi, Maliki, Hanbali", "الشافعي والمالكي والحنبلي"), ("hanafi", "Hanafi", "الحنفي")]),
            HOURS, LANG, DIGITS,
        ], [LETTERS, COLOURS, ON_GLASS]),
    def!("calendar", "Calendar", "تقويم الشهر", Time, (400.0, 350.0), (240.0, 210.0), [],
        [pick("first", "Week starts on", "بداية الأسبوع", &[("7", "Sunday", "الأحد"), ("6", "Saturday", "السبت"), ("1", "Monday", "الاثنين")]), LANG, DIGITS], [LETTERS, COLOURS, ON_GLASS]),
    def!("day", "Day line", "خط اليوم", Time, (1100.0, 170.0), (560.0, 87.0), [], [LANG, DIGITS], [LETTERS, COLOURS, ON_NOTHING]),
    def!("progress", "Time gone by", "ما مضى من الوقت", Time, (420.0, 250.0), (210.0, 125.0), [],
        [
            pick("what", "Shows", "يعرض", &[("all", "Day to year", "من اليوم إلى السنة"), ("day", "The day", "اليوم"), ("week", "The week", "الأسبوع"), ("month", "The month", "الشهر"), ("year", "The year", "السنة")]),
            pick("style", "Style", "الشكل", &[("bars", "Bars", "أشرطة"), ("dots", "Dots", "نقاط")]),
            pick("first", "Week starts on", "بداية الأسبوع", &[("7", "Sunday", "الأحد"), ("6", "Saturday", "السبت"), ("1", "Monday", "الاثنين")]), LANG, DIGITS,
        ], [LETTERS, COLOURS, ON_GLASS]),
    def!("countdown", "Countdown", "عدّاد إلى موعد", Time, (340.0, 220.0), (170.0, 110.0), [],
        [text("text", "What for", "المناسبة", Input::Text("New Year", "رأس السنة", false)), text("date", "Day", "اليوم", Input::Date), LANG, DIGITS], [LETTERS, COLOURS, ON_GLASS]),
    def!("top", "Top apps", "أكثر التطبيقات استخدامًا", System, (760.0, 800.0), (400.0, 260.0), [Stats, Gpu, Apps],
        [
            pick("sort", "Order", "الترتيب", &[("overall", "Overall", "الاستخدام العام"), ("cpu", "Processor", "المعالج"), ("gpu", "Graphics", "الرسوميات"), ("ram", "Memory", "الذاكرة")]),
            pick("show", "Shows", "يعرض", &[("all", "Everything", "كل شيء"), ("list", "The list only", "القائمة فقط")]), look::SIZE, LANG,
        ], [LETTERS_FREE, COLOURS, ON_GLASS]),
    def!("glance", "At a glance", "لمحة سريعة", System, (760.0, 800.0), (400.0, 330.0), [Music, Net, Disks, Sound, Battery],
        [pick("what", "Player", "المشغّل", PLAYS), look::SIZE, LANG], [LETTERS_FREE, COLOURS, ON_GLASS]),
    def!("gauge", "Gauge", "مؤشر دائري", System, (180.0, 200.0), (90.0, 100.0), [Stats, Gpu, Disks],
        [
            pick("stat", "Measures", "يقيس", &[("cpu", "Processor", "المعالج"), ("gpu", "Graphics card", "كرت الشاشة"), ("ram", "Memory", "الذاكرة"), ("vram", "Video memory", "ذاكرة الكرت"), ("cpu_temp", "Processor's heat", "حرارة المعالج"), ("gpu_temp", "Card's heat", "حرارة الكرت"), ("disk", "System drive", "قرص النظام")]),
            pick("style", "Shape", "الشكل", &[("round", "Round", "دائري"), ("pill", "In a line", "شريط")]), LANG_EN,
        ], [LETTERS, COLOURS, ON_GLASS]),
    def!("graph", "Graph", "رسم بياني", System, (510.0, 200.0), (240.0, 110.0), [Stats, Gpu, Net],
        [
            pick("stat", "Measures", "يقيس", &[("cpu_gpu", "Processor and graphics", "المعالج والرسوميات"), ("cpu", "Processor", "المعالج"), ("gpu", "Graphics card", "كرت الشاشة"), ("ram", "Memory", "الذاكرة"), ("net", "Network", "الشبكة")]),
            pick("style", "Style", "الشكل", &[("area", "Line", "خط"), ("bars", "Bars", "أعمدة")]), LANG_EN,
        ], [LETTERS, COLOURS, ON_GLASS]),
    def!("world", "World clock", "الساعة حول العالم", Time, (420.0, 270.0), (210.0, 135.0), [],
        [
            text("c1", "First city", "المدينة الأولى", Input::City("makkah", false)), text("c2", "Second city", "المدينة الثانية", Input::City("london", false)), text("c3", "Third city", "المدينة الثالثة", Input::City("new-york", true)),
            pick("style", "Style", "الشكل", &[("digits", "Digits", "أرقام"), ("hands", "With hands", "بعقارب")]), HOURS, LANG, DIGITS,
        ], [LETTERS, COLOURS, ON_GLASS]),
    def!("system", "System card", "بطاقة النظام", System, (380.0, 340.0), (210.0, 188.0), [Stats, Gpu], [LANG], [LETTERS, COLOURS, ON_GLASS]),
    def!("storage", "Drives and network", "الأقراص والشبكة", System, (380.0, 340.0), (210.0, 188.0), [Disks, Net], [LANG], [LETTERS, COLOURS, ON_GLASS]),
    // (the last of its group: its tile is hidden where there is no battery)
    def!("battery", "Battery", "البطارية", System, (320.0, 150.0), (160.0, 75.0), [Battery], [LANG], [LETTERS, COLOURS, ON_GLASS]),
    def!("music", "Now playing", "الأغنية الحالية", Sound, (380.0, 340.0), (210.0, 188.0), [Music],
        [pick("what", "Shows", "يعرض", PLAYS), pick("style", "Style", "الشكل", &[("card", "Card", "بطاقة"), ("row", "In a line", "شريط")]), LANG], [LETTERS, COLOURS, ON_GLASS]),
    def!("sound", "Sound output", "مخرج الصوت", Sound, (480.0, 300.0), (264.0, 165.0), [Sound], [LANG], [LETTERS, COLOURS, ON_GLASS]),
    def!("wave", "Sound waves", "موجات الصوت", Sound, (1400.0, 340.0), (300.0, 150.0), [],
        [pick("style", "Style", "الشكل", &[("bars", "Bars", "أعمدة"), ("middle", "From the middle", "من الوسط"), ("silk", "Silk lines", "خطوط حريرية")]), pick("glow", "Album's glow", "توهج الألبوم", &[("no", "No", "لا"), ("yes", "Yes", "نعم")])], [&[look::SONG], ON_NOTHING]),
    def!("glass", "Glass clock", "ساعة زجاجية", Time, crate::others::GLASS, (330.0, 132.0), [],
        [HOURS, pick("date", "The date above it", "التاريخ فوقها", &[("yes", "Shown", "ظاهر"), ("no", "Hidden", "مخفي")]), LANG_EN], [&[look::FONT, look::WEIGHT], &[look::SONG, look::SMALL_INK], ON_NOTHING]),
    // (after two of Noctalia's plugins, and in their place: others.rs `twin`)
    def!("spaced", "Spaced weekday", "يوم متباعد الحروف", Time, (1100.0, 300.0), (360.0, 98.0), [], [HOURS, LANG_EN, DIGITS],
        [&[look::FONT, look::WEIGHT, look::FILL, look::SHADE], &[look::TEXT_COLOR, look::SMALL_INK], ON_NOTHING]),
    def!("clear", "Large clear clock", "ساعة كبيرة واضحة", Time, (1200.0, 460.0), (300.0, 115.0), [],
        [HOURS, LANG_EN, DIGITS, text("date_font", "The date's font", "خط التاريخ", Input::Font(false))],
        [&[look::FONT, look::WEIGHT, look::FILL, look::SHADE], &[look::TEXT_COLOR, look::SMALL_INK], ON_NOTHING]),
    def!("verse", "Verse of the Quran", "آية من القرآن", Personal, (1100.0, 500.0), (360.0, 200.0), [],
        [
            pick("under", "Under the verse", "تحت الآية", &[("ar.muyassar", "At-Tafsir Al-Muyassar", "التفسير الميسر"), ("ar.jalalayn", "Tafsir al-Jalalayn", "تفسير الجلالين"), ("en.sahih", "In English", "بالإنجليزية"), ("none", "Nothing", "لا شيء")]),
            EVERY, pick("buttons", "Buttons", "الأزرار", &[("yes", "Shown", "ظاهرة"), ("no", "Hidden", "مخفية")]), look::SIZES,
        ], [LETTERS_FREE, COLOURS, ON_NOTHING]),
    def!("note", "Note", "ملاحظة", Personal, (420.0, 220.0), (120.0, 50.0), [],
        [
            text("text", "Text", "النص", Input::Text("Write something here", "اكتب شيئًا هنا", true)),
            pick("style", "Style", "الشكل", &[("sans", "Simple", "بسيط"), ("serif", "Classic", "كلاسيكي"), ("hand", "Hand-written", "بخط اليد")]), look::SIZES, ALIGN,
        ], [&[look::FONTS, look::WEIGHT, look::SHADE], WORDS, ON_GLASS]),
    def!("words", "Your words, in turn", "كلماتك بالتناوب", Personal, (620.0, 180.0), (160.0, 60.0), [],
        [
            text("text", "One on each line", "واحدة في كل سطر", Input::Text("Write what you like to be reminded of\nOne on each line: they are shown in turn", "اكتب ما تحب أن تتذكره\nواحدة في كل سطر، وتظهر بالتناوب", true)),
            TURNS, pick("style", "Style", "الشكل", &[("serif", "Classic", "كلاسيكي"), ("sans", "Simple", "بسيط"), ("hand", "Hand-written", "بخط اليد")]), look::SIZES,
        ], [&[look::FONTS, look::WEIGHT, look::SHADE], WORDS, ON_NOTHING]),
    def!("todo", "To do", "قائمة المهام", Personal, (420.0, 400.0), (180.0, 130.0), [],
        [
            text("title", "Title", "العنوان", Input::Text("To do", "المهام", false)),
            text("text", "Tasks, one on each line", "المهام، واحدة في كل سطر", Input::Text("Click a task to tick it\nWrite your own here", "اضغط على مهمة لتعليمها\nاكتب مهامك هنا", true)),
            pick("done", "Ticked ones", "المنجزة", &[("stay", "Stay in place", "تبقى مكانها"), ("last", "Go to the end", "تنتقل إلى الآخر")]), look::SIZE, LANG,
        ], [LETTERS_FREE, COLOURS, ON_GLASS]),
    def!("launch", "Your apps", "تطبيقاتك", Personal, (560.0, 150.0), (80.0, 80.0), [],
        [
            text("apps", "Apps", "التطبيقات", Input::Apps),
            pick("names", "Names", "الأسماء", &[("yes", "Shown", "ظاهرة"), ("no", "Hidden", "مخفية")]),
            pick("icons", "Icons", "الأيقونات", &[("m", "Normal", "عادية"), ("s", "Small", "صغيرة"), ("l", "Large", "كبيرة")]),
        ], [LETTERS, WORDS, ON_GLASS]),
    def!("picture", "Picture", "صورة", Personal, (420.0, 300.0), (80.0, 80.0), [], [text("file", "Picture", "الصورة", Input::Picture), SHAPE], [&[look::PAPER], ON_NOTHING]),
    def!("slides", "Pictures in turn", "صور بالتناوب", Personal, (480.0, 320.0), (80.0, 80.0), [], [text("folder", "Folder", "المجلد", Input::Folder), TURNS, SHAPE], [&[look::PAPER], ON_NOTHING]),
];

const ALIGN: Opt = pick("align", "Position", "الموضع", &[("start", "Start", "البداية"), ("center", "Middle", "الوسط"), ("end", "End", "النهاية")]);
const ERA_ONE: Opt = pick("era", "Calendar", "التقويم", &[("", "Gregorian", "الميلادي"), ("hijri", "Hijri", "الهجري")]);
const SHAPE: Opt = pick("shape", "Shape", "الشكل", &[("round", "Rounded", "زوايا ناعمة"), ("circle", "Round", "دائري"), ("paper", "Printed photo", "صورة مطبوعة")]);

pub fn def(kind: &str) -> Option<&'static Def> {
    let id = kind.strip_prefix(PREFIX)?;
    DEFS.iter().find(|d| d.id == id)
}

/// What can be chosen for a widget: ours, or one that a plugin draws.
pub fn opts_of(kind: &str) -> Option<&'static Def> {
    def(kind).or_else(|| crate::others::def(kind))
}

impl Def {
    pub fn name(&self) -> &'static str {
        i18n::t(self.en, self.ar)
    }

    /// All that can be chosen for it.
    pub fn all(&self) -> impl Iterator<Item = &'static Opt> + use<> {
        let (opts, look) = (self.opts, self.look);
        opts.iter().chain(look.iter().flat_map(|l| l.iter()))
    }

    /// It uses the room it gets; the others keep their shape.
    pub fn free(&self) -> bool {
        ["top", "glance", "graph", "note", "picture", "clock", "date", "wave", "todo", "verse", "words", "launch", "slides", "spaced", "clear"].contains(&self.id)
    }

    /// A new one of its designed size, centred at a place.
    pub fn item(&self, id: String, cx: f64, cy: f64) -> Item {
        Item { id, kind: format!("{PREFIX}{}", self.id), cx, cy, w: self.size.0, h: self.size.1, settings: toml::Table::new() }
    }
}

impl Item {
    /// A setting's text: what was chosen, or the default.
    pub fn get(&self, key: &str) -> &str {
        if let Some(v) = self.settings.get(key).and_then(|v| v.as_str()) {
            return v;
        }
        match opts_of(&self.kind).and_then(|d| d.all().find(|o| o.key == key)).map(|o| &o.input) {
            Some(i @ (Input::Pick(_) | Input::Color(_) | Input::Card(_))) => i.first(),
            Some(Input::Text(en, ar, _)) => {
                if self.arabic() {
                    ar
                } else {
                    en
                }
            }
            Some(Input::City(id, _)) => id,
            _ => "",
        }
    }

    pub fn arabic(&self) -> bool {
        match self.settings.get("lang").and_then(|v| v.as_str()).unwrap_or("") {
            "ar" => true,
            "en" => false,
            // (some speak English unless they are told otherwise)
            _ => i18n::is_arabic() && !opts_of(&self.kind).is_some_and(|d| d.opts.iter().any(|o| o.key == "lang" && o.input.first() == "en")),
        }
    }

    pub fn ours(&self) -> bool {
        self.kind.starts_with(PREFIX)
    }

    /// It moves with the sound and is drawn by visual.rs; a page has one of it.
    pub fn live(&self) -> bool {
        ["andalus:wave", "andalus:glass"].contains(&self.kind.as_str())
    }

    /// The size it is designed at, in the shape that was chosen for it.
    pub fn shape(&self) -> Option<(f64, f64)> {
        let d = def(&self.kind)?;
        Some(match (d.id, self.settings.get("style").and_then(|v| v.as_str()).unwrap_or("")) {
            ("gauge", "pill") => PILL,
            ("music", "row") => (460.0, 120.0),
            ("prayer", "next") => (400.0, 170.0),
            ("prayer", "row") => (900.0, 130.0),
            _ => d.size,
        })
    }

    /// The smallest it can be read at.
    pub fn min(&self) -> (f64, f64) {
        match def(&self.kind) {
            // (another shape is as small as its height allows)
            Some(d) => match self.shape() {
                Some(s) if s != d.size => (s.0 / 2.0, s.1 / 2.0),
                _ => d.min,
            },
            None => (80.0, 40.0),
        }
    }

    /// As it was made: `made`, or as the gallery has it (`None`: nobody knows it). What the person
    /// wrote or picked for it (a text, a day, a picture, a city) is not lost by that, nor its place.
    pub fn fresh(&self, made: Option<&Item>, presets: &[crate::layouts::Layout]) -> Option<Item> {
        if let Some(m) = made {
            return Some(m.clone());
        }
        let mut n = match def(&self.kind) {
            Some(d) => d.item(self.id.clone(), self.cx, self.cy),
            None => Item { id: self.id.clone(), cx: self.cx, cy: self.cy, ..crate::others::fresh(&self.kind, presets)? },
        };
        for o in opts_of(&self.kind).into_iter().flat_map(|d| d.all()) {
            if let (Input::Text(..) | Input::Date | Input::Picture | Input::City(..) | Input::Folder | Input::Apps, Some(v)) = (&o.input, self.settings.get(o.key)) {
                n.settings.insert(o.key.into(), v.clone());
            }
        }
        Some(n)
    }

    /// What of the computer it shows.
    pub fn needs(&self) -> Vec<Need> {
        let Some(d) = def(&self.kind) else { return vec![] };
        let stat = self.get("stat");
        d.needs
            .iter()
            .copied()
            .filter(|n| match (d.id, n) {
                // (a laptop's card is asked only by one that shows it)
                ("gauge", Need::Gpu) => ["gpu", "vram", "gpu_temp"].contains(&stat),
                ("gauge", Need::Disks) => stat == "disk",
                ("graph", Need::Gpu) => stat == "gpu" || stat == "cpu_gpu",
                ("graph", Need::Net) => stat == "net",
                _ => true,
            })
            .collect()
    }
}

// ───────────────────────────── drawing

/// A place that can be clicked on the desktop.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub rect: [f64; 4],
    pub item: String,
    pub act: Act,
}

/// What a click there does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// another order of "Top apps"
    Sort(procs::Sort),
    /// a task of "To do" is done, or open again
    Tick(String),
    /// what can be done with an app (its key)
    App(String),
    /// said to the player: "PlayPause", "Next", "Previous"
    Player(&'static str),
    /// a drive, in the file manager (where it is mounted)
    Open(String),
    /// the calendar: so many months on (0: back to today), and the day pressed for it (0: an arrow)
    Month(i32, usize),
    /// the calendar's days: the wheel turns its months, a press does nothing
    Days,
    /// the volume: a bar from here (left edge, width), filled from the right in Arabic
    Volume { from: f64, width: f64, rtl: bool },
    /// the sound off, or on again
    Mute,
    /// start an app (its desktop file's name)
    Launch(String),
    /// the verse: "prev", "next", "other", or a page about it: "open", "tafsir"
    Verse(&'static str),
}

impl Act {
    /// Is it lit under the pointer, as something that can be pressed?
    pub fn lights(&self) -> bool {
        !matches!(self, Act::Sort(_) | Act::Tick(_) | Act::Days)
    }

    /// The volume (0..1) a pointer at `x` means.
    pub fn volume_at(&self, x: f64) -> Option<f64> {
        let Act::Volume { from, width, rtl } = self else { return None };
        let v = ((x - from) / width.max(1.0)).clamp(0.0, 1.0);
        Some(((if *rtl { 1.0 - v } else { v }) * 100.0).round() / 100.0)
    }
}

/// What is lit in a widget: under the pointer, or because its panel is open.
pub struct Lit<'a> {
    pub over: Option<&'a Act>,
    pub held: Option<&'a str>,
}

/// A gauge in a line, as it is designed: its name stands under it.
const PILL: (f64, f64) = (200.0, 92.0);

pub type Pictures = Rc<RefCell<HashMap<String, Option<gdk::Texture>>>>;

/// What the drawing keeps between two frames.
#[derive(Default)]
pub struct Scene {
    texts: HashMap<String, pango::Layout>,
    /// text → the size that fills its box
    fits: HashMap<String, (f64, f64)>,
    icons: HashMap<String, Option<gdk::Paintable>>,
    pictures: Pictures,
    pub theme: Option<Theme>,
    /// the page (its id) the widgets are on: whose ticks "To do" shows
    pub page: String,
    /// "Top apps": the rows as they are shown, per widget, and the look they are from
    rows: HashMap<String, (u64, procs::Sort, Vec<String>)>,
    /// an order picked on the desktop, until it goes back to the widget's own
    pub sorts: HashMap<String, (procs::Sort, i64)>,
    /// calendars turned to another month: how far from this one, and when
    pub months: HashMap<String, (i32, i64)>,
    /// "Pictures in turn": what is in their folders
    pub slides: more::Folders,
    /// what the pointer is over
    pub over: Option<(String, Act)>,
    /// the app whose panel is open: its row is lit, and the rows stay where they are
    pub held: Option<String>,
}

/// An order picked with a click lasts this long (µs).
pub const SORT_LASTS: i64 = 5 * 60 * 1_000_000;
/// A calendar left at another month goes back to today after this long (µs).
const MONTH_LASTS: i64 = 10 * 60 * 1_000_000;

const CREAM: [f64; 3] = [0.965, 0.945, 0.92];

pub fn rgba(c: [f64; 3], a: f64) -> gdk::RGBA {
    card::rgba(c, a)
}

/// Three colours that belong to the theme and can be told apart: processor, graphics, memory.
pub fn tones(accent: [f64; 3]) -> [[f64; 3]; 3] {
    let (hue, sat, _) = look::hsl(accent);
    let grey = sat < 1e-6;
    let (hue, sat) = (if grey { 0.58 * 360.0 } else { hue }, if grey { 0.5 } else { sat.clamp(0.5, 0.85) });
    [0.0, 0.40, 0.70].map(|turn| visual::hsl_to_rgb((hue / 360.0 + turn).rem_euclid(1.0) * 360.0, sat, 0.70))
}

/// … as they can be read on this widget.
fn tones_on(th: &Theme) -> [[f64; 3]; 3] {
    tones(th.accent).map(|c| th.tone(c))
}

pub fn point(x: f64, y: f64) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

/// The largest scale the design fits its box at, and the box it takes, in the middle.
pub fn fitted(size: (f64, f64), [x, y, w, h]: [f64; 4]) -> (f64, [f64; 4]) {
    let s = (w / size.0).min(h / size.1);
    let (fw, fh) = (size.0 * s, size.1 * s);
    (s, [x + (w - fw) / 2.0, y + (h - fh) / 2.0, fw, fh])
}

const HOT: [f64; 3] = [0.98, 0.45, 0.40];
const WARM: [f64; 3] = [0.98, 0.74, 0.40];

/// Warm from 80 °C, hot from 90 °C (what current processors and cards run at).
fn heat(th: &Theme, t: f64, usual: [f64; 3]) -> [f64; 3] {
    match t {
        t if t >= 90.0 => th.tone(HOT),
        t if t >= 80.0 => th.tone(WARM),
        _ => usual,
    }
}

pub const DAYS_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
pub const DAYS_AR: [&str; 7] = ["الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت", "الأحد"];
pub const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub const MONTHS_AR: [&str; 12] = ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"];

pub fn date_text(format: &str, arabic: bool, d: &glib::DateTime) -> String {
    let (wd, m) = ((d.day_of_week() - 1) as usize, (d.month() - 1) as usize);
    let (day, month, comma) = if arabic { (DAYS_AR[wd], MONTHS_AR[m], "،") } else { (DAYS_EN[wd], MONTHS_EN[m], ",") };
    match format {
        "day" => day.into(),
        "short" => format!("{day}{comma} {} {month}", d.day_of_month()),
        "number" => format!("{:02}/{:02}/{}", d.day_of_month(), d.month(), d.year()),
        _ => format!("{day}{comma} {} {month} {}", d.day_of_month(), d.year()),
    }
}

/// "3 days", "يومان", "11 يومًا".
pub fn days_text(n: i64, arabic: bool) -> &'static str {
    if !arabic {
        return if n == 1 { "day" } else { "days" };
    }
    match n {
        1 => "يوم",
        2 => "يومان",
        3..=10 => "أيام",
        _ if (3..=10).contains(&(n % 100)) => "أيام",
        _ if n % 100 <= 2 => "يوم",
        _ => "يومًا",
    }
}

/// A day written YYYY-MM-DD.
pub fn parse_day(s: &str) -> Option<glib::Date> {
    let mut f = s.trim().split('-');
    let (y, m, d) = (f.next()?.parse::<u16>().ok()?, f.next()?.parse::<i32>().ok()?, f.next()?.parse::<u8>().ok()?);
    let m = [
        glib::DateMonth::January, glib::DateMonth::February, glib::DateMonth::March, glib::DateMonth::April, glib::DateMonth::May, glib::DateMonth::June,
        glib::DateMonth::July, glib::DateMonth::August, glib::DateMonth::September, glib::DateMonth::October, glib::DateMonth::November, glib::DateMonth::December,
    ]
    .get(usize::try_from(m - 1).ok()?)
    .copied()?;
    (f.next().is_none() && y >= 1900).then_some(())?;
    glib::Date::from_dmy(d, m, y).ok()
}

/// What a frame is drawn from.
pub struct Frame<'a> {
    pub widget: &'a gtk::Widget,
    pub data: &'a Data,
    pub now: &'a glib::DateTime,
    /// pixels per unit of the design on this screen
    pub unit: f64,
    /// the screen, and its wallpaper blurred: what is seen through the glass
    pub screen: [f64; 4],
    pub wall: Option<&'a Wall>,
    /// this is the desktop, not a picture of it: what a widget needs is fetched
    pub real: bool,
}

impl Frame<'_> {
    /// A background, over the wallpaper that is seen through it.
    pub fn back(&self, snap: &gtk::Snapshot, l: &Look, r: [f64; 4], radius: f64, s: f64) {
        if let Some(b) = &l.back {
            b.draw(snap, self.wall.map(|w| &w.tex), self.screen, r, radius, s);
        }
    }
}

impl Scene {
    /// A new one for the same page, with the pictures that are read already.
    pub fn again(&self) -> Scene {
        Scene { page: self.page.clone(), pictures: self.pictures.clone(), slides: self.slides.clone(), ..Default::default() }
    }

    /// Draw a widget into its box (pixels). Returns the places that can be clicked.
    pub fn draw(&mut self, snap: &gtk::Snapshot, f: &Frame, i: &Item, r: [f64; 4]) -> Vec<Hit> {
        let Some(d) = def(&i.kind) else { return vec![] };
        let u = f.unit;
        // how large it is drawn, where, and what lies under it (with which corners)
        let (s, inner, back) = match d.id {
            _ if d.free() => (u, r, r),
            "gauge" if i.get("style") == "pill" => {
                let (s, b) = fitted(PILL, r);
                (s, b, [b[0], b[1], b[2], 64.0 * s])
            }
            // (these have no room of their own at their edges)
            "day" | "glass" if i.get("card") != "none" => {
                let m = (26.0 * u).min(r[3] * 0.12);
                let (s, b) = fitted(d.size, [r[0] + m, r[1] + m, r[2] - 2.0 * m, r[3] - 2.0 * m]);
                (s, b, r)
            }
            "analog" => {
                let (s, b) = fitted(d.size, r);
                let q = b[2] / 2.0 - 4.0 * s;
                (s, b, [b[0] + b[2] / 2.0 - q, b[1] + b[2] / 2.0 - q, 2.0 * q, 2.0 * q])
            }
            _ => {
                let (s, b) = fitted(i.shape().unwrap_or(d.size), r);
                (s, b, b)
            }
        };
        let radius = match d.id {
            "gauge" if i.get("style") == "pill" => 32.0 * s,
            "analog" => back[2] / 2.0,
            _ => (24.0 * s).min(back[3] * 0.35),
        };
        let theme = self.theme.get_or_insert_with(Theme::current);
        let mut l = look::of(i, theme, f.wall.and_then(|w| w.under(back, f.screen)));
        // (a dial is round until its corners are chosen: from a circle to a square)
        if let Some(c) = l.back.as_mut().and_then(|b| b.corner.as_mut()).filter(|_| d.id == "analog") {
            *c *= 156.0 / 60.0;
        }
        if !["picture", "slides"].contains(&d.id) {
            f.back(snap, &l, back, radius, s);
        }
        // one shadow under all that is drawn, not one for each word
        // (a picture has its own, and no words)
        let shade = match l.shade {
            _ if ["picture", "slides"].contains(&d.id) => None,
            Shade::Soft => Some((0.55, 5.0)),
            Shade::Strong => Some((0.95, 7.0)),
            _ => None,
        };
        let ink = if look::is_words(i) { l.color } else { light_if_bare(i, &l.th) };
        if let Some((dark, wide)) = shade {
            snap.push_shadow(&[gsk::Shadow::new(rgba(card::halo(rgba(ink, 1.0)), dark), 0.0, (1.5 * s) as f32, (wide * s).max(1.5) as f32)]);
        }
        let hits = self.inside(snap, f, i, d, &l, s, inner, r);
        if shade.is_some() {
            snap.pop();
        }
        hits
    }

    #[allow(clippy::too_many_arguments)]
    fn inside(&mut self, snap: &gtk::Snapshot, f: &Frame, i: &Item, d: &Def, l: &Look, s: f64, inner: [f64; 4], r: [f64; 4]) -> Vec<Hit> {
        let (u, c) = (f.unit, l.color);
        let th = l.th.clone();
        let mut hits = vec![];
        let Scene { texts, fits, icons, pictures, rows, sorts, months, page, over, held, slides, .. } = self;
        let lit = Lit { over: over.as_ref().filter(|o| o.0 == i.id).map(|o| &o.1), held: held.as_deref() };
        let line = d.look.iter().any(|l| l.iter().any(|o| o.key == "size" && o.input == look::FILL.input));
        let sized = d.look.iter().any(|l| l.iter().any(|o| o.key == "size" && o.input == look::SIZE.input));
        let mut p = Painter {
            w: f.widget,
            snap,
            cache: texts,
            s,
            ar: i.arabic(),
            flip: false,
            own: own_font(d, i),
            grow: match i.get("size") {
                "s" if sized => 0.86,
                "l" if sized => 1.16,
                _ => 1.0,
            },
            shade: l.shade,
            lift: th.lift(),
            east: i.get("digits") == "east",
            part: match i.get("size") {
                "s" if line => 0.75,
                "xs" if line => 0.5,
                _ => 1.0,
            },
            side: match i.get("align") {
                "left" => 0,
                "right" => 2,
                _ => 1,
            },
        };
        match d.id {
            "clock" => fill_text(&mut p, fits, &hour_text(i, f.now, true), face(i.get("style"), false), padded(r, i.get("card"), u), c, true),
            "date" => {
                let t = dates_text(i, f.now);
                fill_text(&mut p, fits, &t, face(i.get("style"), card::is_arabic(&t)), padded(r, i.get("card"), u), c, true);
            }
            "analog" => analog(&mut p, i, &th, c, f.now, inner),
            "leaf" => more::leaf(&mut p, fits, i, &th, c, f.now, inner),
            "hijri" => more::hijri(&mut p, fits, i, &th, c, f.now, inner),
            "prayer" => more::prayer(&mut p, i, &th, c, f.now, inner),
            "progress" => more::progress(&mut p, i, &th, c, f.now, inner),
            "spaced" => more::spaced(&mut p, fits, i, &th, c, f.now, padded(r, i.get("card"), u)),
            "clear" => more::clear(&mut p, fits, i, &th, c, f.now, padded(r, i.get("card"), u)),
            "verse" => hits = crate::ayah::draw(&mut p, page, i, &th, c, f, &lit, padded(r, i.get("card"), u)),
            "words" => {
                let t = more::in_turn(i, f.now, &i.get("text").lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>()).unwrap_or("").to_string();
                note(&mut p, i, &t, c, r, u);
            }
            "launch" => hits = more::launch(&mut p, icons, i, c, &lit, r),
            "calendar" => {
                let now = glib::monotonic_time();
                let turned = months.get(&i.id).filter(|(_, at)| now - at < MONTH_LASTS).map_or(0, |x| x.0);
                hits = calendar(&mut p, i, &th, f.now, turned, &lit, inner);
            }
            "day" => card::day_line(&mut p, f.now, c, th.words(card::DAY_INK), inner),
            "countdown" => countdown(&mut p, fits, i, &th, c, f.now, inner),
            "system" => card::system_calm(&mut p, &f.data.stats, &th, inner),
            "storage" => card::storage_card(&mut p, &f.data.disks, &f.data.net, &th, true, inner),
            "sound" => {
                card::sound_card(&mut p, f.data.sound.as_ref(), &th, true, th.accent, inner);
                if f.data.sound.is_some() {
                    // (its bars rise from left to right in every language)
                    let [x, y, w, _] = inner;
                    let (from, width) = (x + 30.0 * s, w - 60.0 * s);
                    hits.push(Hit { rect: [from - 6.0 * s, y + 130.0 * s, width + 12.0 * s, 92.0 * s], item: i.id.clone(), act: Act::Volume { from, width, rtl: false } });
                    hits.push(Hit { rect: [from, y + 224.0 * s, 110.0 * s, 56.0 * s], item: i.id.clone(), act: Act::Mute });
                }
            }
            "music" => music(&mut p, i, &th, f.data, inner),
            "gauge" => gauge(&mut p, i, &th, c, f.data, inner),
            "graph" => graph(&mut p, i, &th, f.data, r),
            "note" => {
                // (written with the theme's own ink on its glass)
                let c = if i.get("card") == "glass" && i.get("color") == "white" { th.fg } else { c };
                note(&mut p, i, i.get("text"), c, r, u);
            }
            "todo" => hits = to_do(&mut p, page, i, &th, c, r),
            "world" => world(&mut p, i, &th, c, f.now, inner),
            "battery" => battery_card(&mut p, i, &th, c, f.data, inner),
            // (their look on the arranging screen; on the desktop visual.rs draws them)
            "wave" => wave(&mut p, i, c, if i.get("card") == "none" { r } else { look::inset(r, (26.0 * u).min(r[3] * 0.12)) }),
            "glass" => glass(&mut p, fits, i, f, &th, inner),
            "picture" => {
                let file = i.get("file");
                let tex = if file.is_empty() { None } else { picture_file(pictures, file, p.w) };
                picture(&mut p, tex, i, l, f, r);
            }
            "slides" => {
                let tex = more::slide(pictures, slides, i, f.now, p.w);
                picture(&mut p, tex, i, l, f, r);
            }
            "top" => {
                let now = glib::monotonic_time();
                let picked = sorts.get(&i.id).filter(|(_, at)| now - at < SORT_LASTS).map(|x| x.0);
                let sort = picked.unwrap_or(procs::Sort::from_id(i.get("sort")));
                hits = top(&mut p, icons, rows, i, &th, f.data, sort, &lit, r);
            }
            "glance" => hits = glance(&mut p, i, &th, f.data, &lit, r),
            _ => {}
        }
        hits
    }
}

impl Scene {
    /// The picture of a widget that Noctalia draws, for the arranging screen and the gallery.
    pub fn stand_in(&mut self, snap: &gtk::Snapshot, f: &Frame, i: &Item, name: &str, r: [f64; 4]) {
        let th = self.theme.get_or_insert_with(Theme::current).clone();
        let mut p = Painter { own: Own::of(i.get("font"), ""), ..Painter::plain(f.widget, snap, &mut self.texts, f.unit) };
        let fits = &mut self.fits;
        let [x, y, w, h] = r;
        let part = |a: f64, b: f64| [x, y + h * a, w, h * (b - a)];
        let white = [0.97, 0.97, 0.98];
        let (day, date) = (date_text("day", false, f.now), format!("{} {} {}", f.now.day_of_month(), MONTHS_EN[(f.now.month() - 1) as usize], f.now.year()));
        let hour = if i.get("hours") == "12" { (f.now.hour() + 11) % 12 + 1 } else { f.now.hour() };
        let time = format!("{hour:02}:{:02}", f.now.minute());
        let color_or = |i: &Item, key: &str, or: [f64; 3]| match i.get(key) {
            "accent" => th.accent,
            h => visual::hex_rgb(h).unwrap_or(or),
        };
        match i.kind.as_str() {
            "styrish/modernclock:clock" => {
                let small = color_or(i, "small_color", white);
                let spaced: String = day.to_uppercase().chars().flat_map(|c| [c, ' ']).collect();
                fill_text(&mut p, fits, spaced.trim_end(), "Inter Display Light", part(0.12, 0.50), color_or(i, "color", white), true);
                p.own = Own::default();
                fill_text(&mut p, fits, &date.to_uppercase(), "Inter Display", part(0.60, 0.69), small, true);
                fill_text(&mut p, fits, &format!("- {time} -"), "Inter Display", part(0.78, 0.86), small, true);
            }
            "nirusaki/clearclock:desktop" => {
                fill_text(&mut p, fits, &time, "Inter Display Bold", part(0.10, 0.70), color_or(i, "color", white), true);
                p.own = Own::of(i.get("date_font"), "");
                fill_text(&mut p, fits, &date, "Inter Display", part(0.78, 0.86), color_or(i, "small_color", white), true);
            }
            "mezoahmedii/quranwidget:quranwidget" => {
                fill_text(&mut p, fits, "﴿إِنَّ مَعَ الْعُسْرِ يُسْرًا﴾", "Noto Naskh Arabic", part(0.22, 0.52), white, true);
                fill_text(&mut p, fits, "سورة الشرح، الآية 6", "Noto Naskh Arabic", part(0.66, 0.75), th.accent, true);
            }
            kind => {
                let l = look::of(i, &th, f.wall.and_then(|w| w.under(r, f.screen)));
                f.back(snap, &l, r, (24.0 * f.unit).min(h * 0.35), f.unit);
                let weather = kind == "weather";
                let left = if weather { [x + w * 0.08, y + h * 0.2, w * 0.34, h * 0.6] } else { [x, y, 0.0, h] };
                if weather {
                    let q = (h * 0.20).min(w * 0.12);
                    let (cx, cy) = (left[0] + left[2] / 2.0, y + h / 2.0);
                    let sun = rgba([0.98, 0.80, 0.42], 1.0);
                    p.fill(&p.rrect(cx - q, cy - q, 2.0 * q, 2.0 * q, q), sun);
                    for n in 0..8 {
                        snap.save();
                        snap.translate(&point(cx, cy));
                        snap.rotate(n as f32 * 45.0);
                        p.fill(&p.rrect(-q * 0.09, -q * 1.75, q * 0.18, q * 0.42, q * 0.09), sun);
                        snap.restore();
                    }
                }
                let to = left[0] + left[2] + w * 0.04;
                let rest = [to, y + h * 0.30, x + w * 0.94 - to, h * 0.40];
                fill_text(&mut p, fits, if weather { "24°" } else { name }, "Inter Display, Noto Sans Arabic Medium", rest, if i.get("color") == "white" { l.th.fg } else { l.color }, false);
            }
        }
    }
}

/// How high the sound is drawn at a place of its row (0 = the middle, 1 = an end), on pictures.
fn hum(t: f64) -> f64 {
    ((1.0 - t).powf(0.8) * (0.62 + 0.38 * (t * 23.0).sin() * (t * 9.0 + 1.0).cos())).clamp(0.03, 1.0)
}

fn wave(p: &mut Painter, i: &Item, c: [f64; 3], [x, y, w, h]: [f64; 4]) {
    if i.get("glow") == "yes" {
        p.snap.push_blur(h * 0.25);
        p.fill(&p.rrect(x + w * 0.1, y + h * 0.35, w * 0.8, h * 0.5, h * 0.25), rgba(c, 0.30));
        p.snap.pop();
    }
    if i.get("style") == "silk" {
        let u = p.s;
        let amp = (h - 120.0 * u).max(20.0 * u);
        for k in (0..7).rev() {
            let base = y + h - 6.0 * u - k as f64 * 18.0 * u;
            let half = w / 2.0 * (1.0 - 0.03 * k as f64);
            let b = gsk::PathBuilder::new();
            for n in 0..=96 {
                let t = n as f64 / 48.0 - 1.0;
                let v = hum((t.abs() + k as f64 * 0.035).min(1.0)) * (std::f64::consts::FRAC_PI_2 * (1.0 - t.abs())).sin().powf(1.5);
                let (px, py) = ((x + w / 2.0 + t * half) as f32, (base - amp * v) as f32);
                if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
            }
            p.snap.append_stroke(&b.to_path(), &gsk::Stroke::new((1.5 * u).max(1.0) as f32), &rgba(c, 0.75 - 0.09 * k as f64));
        }
        return;
    }
    let amp = h / 1.36;
    let middle = i.get("style") == "middle";
    let pitch = w / 52.0;
    let bw = (pitch * 0.62).max(1.0);
    for n in 0..52 {
        let t = ((n as f64 + 0.5) / 26.0 - 1.0).abs();
        let v = amp * 0.86 * hum(t);
        let bx = x + n as f64 * pitch + (pitch - bw) / 2.0;
        if middle {
            let v = (h * 0.92 * hum(t)).max(bw);
            p.fill(&p.rrect(bx, y + (h - v) / 2.0, bw, v, bw / 2.0), rgba(c, 0.85));
            continue;
        }
        p.fill(&p.rrect(bx, y + amp + 8.0 * p.s - v, bw, v, bw / 2.0), rgba(c, 0.85));
        p.fill(&p.rrect(bx, y + amp + 12.0 * p.s, bw, v * 0.3, bw / 2.0), rgba(c, 0.16));
    }
}

fn glass(p: &mut Painter, fits: &mut HashMap<String, (f64, f64)>, i: &Item, f: &Frame, th: &Theme, [x, y, w, h]: [f64; 4]) {
    let t = hour_text(i, f.now, true);
    p.snap.push_blur(h * 0.12);
    p.fill(&p.rrect(x + w * 0.15, y + h * 0.3, w * 0.7, h * 0.4, h * 0.2), rgba(th.accent, 0.22));
    p.snap.pop();
    let digits = [x + w * 0.08, y + h * 0.20, w * 0.84, h * 0.62];
    fill_text(p, fits, &t, "Inter Display Bold", [digits[0] + h * 0.012, digits[1] + h * 0.016, digits[2], digits[3]], [0.35, 0.36, 0.42], true);
    fill_text(p, fits, &t, "Inter Display Bold", digits, th.accent.map(|c| 0.55 + 0.45 * c), false);
}

/// The time, as a widget's options have it.
pub fn hour_text(i: &Item, d: &glib::DateTime, zero: bool) -> String {
    let (h, m) = (d.hour(), d.minute());
    match i.get("hours") {
        "12" => format!("{}:{m:02}", (h + 11) % 12 + 1),
        _ if zero => format!("{h:02}:{m:02}"),
        _ => format!("{h}:{m:02}"),
    }
}

/// The Hijri day (year, month, day) for a widget, moved as it was chosen.
pub fn hijri_of(i: &Item, d: &glib::DateTime) -> Option<(i32, i32, i32)> {
    hijri::of(hijri::day_number(d) + i.get("moon").parse::<i64>().unwrap_or(0).clamp(-2, 2))
}

/// The date of the widget "Date": of one calendar, or of both.
fn dates_text(i: &Item, d: &glib::DateTime) -> String {
    let ar = i.arabic();
    let ours = date_text(i.get("format"), ar, d);
    let Some((y, m, day)) = hijri_of(i, d).filter(|_| !i.get("era").is_empty()) else { return ours };
    let wd = (d.day_of_week() - 1) as usize;
    let (name, month, comma, end) = if ar { (DAYS_AR[wd], hijri::MONTHS_AR[m as usize - 1], "،", " هـ") } else { (DAYS_EN[wd], hijri::MONTHS_EN[m as usize - 1], ",", " AH") };
    let both = i.get("era") == "both";
    let theirs = match i.get("format") {
        "day" if both => format!("{day} {month}"),
        "day" => name.into(),
        "number" => format!("{day:02}/{m:02}/{y}"),
        _ if both => format!("{day} {month} {y}{end}"),
        "short" => format!("{name}{comma} {day} {month}"),
        _ => format!("{name}{comma} {day} {month} {y}{end}"),
    };
    if both { format!("{ours}  ·  {theirs}") } else { theirs }
}

pub fn padded([x, y, w, h]: [f64; 4], card: &str, u: f64) -> [f64; 4] {
    let (px, py) = if card == "none" { (0.0, 0.0) } else { ((22.0 * u).min(w * 0.08), (12.0 * u).min(h * 0.12)) };
    [x + px, y + py, w - 2.0 * px, h - 2.0 * py]
}

/// The font chosen for a widget. "As it is" is the font's own weight: made bold, a font that has
/// one weight only would be thickened by machine.
fn own_font(d: &Def, i: &Item) -> Own {
    let asks = ["clock", "date", "note", "words"].contains(&d.id);
    let weight = i.get("weight");
    Own::of(i.get("font"), if asks && weight.is_empty() && !i.get("font").is_empty() { "normal" } else { weight })
}

pub fn face(style: &str, arabic: bool) -> &'static str {
    match (style, arabic) {
        ("thin", _) => "Inter Display, Noto Sans Arabic ExtraLight",
        ("serif", false) => "Noto Serif Display Light",
        ("serif", true) => "Noto Naskh Arabic, Amiri",
        ("hand", false) => "Smooch",
        ("hand", true) => "Aref Ruqaa, Noto Nastaliq Urdu, Noto Naskh Arabic",
        _ => "Inter Display, Noto Sans Arabic Bold",
    }
}

/// One line as large as its box allows, in its middle. Digits are measured as zeros, so that a
/// clock keeps its size from minute to minute.
pub fn fill_text(p: &mut Painter, fits: &mut HashMap<String, (f64, f64)>, t: &str, font: &str, [x, y, w, h]: [f64; 4], c: [f64; 3], shadow: bool) {
    let turned = p.east.then(|| card::eastern(t));
    let t = turned.as_deref().unwrap_or(t);
    let shape: String = t.chars().map(|c| if c.is_ascii_digit() { '0' } else if ('\u{660}'..='\u{669}').contains(&c) { '\u{668}' } else { c }).collect();
    let own = p.own.clone();
    let make = |t: &str, px: f64| {
        let l = p.w.create_pango_layout(Some(t));
        let mut fd = own.over(font);
        fd.set_absolute_size(px * pango::SCALE as f64);
        l.set_font_description(Some(&fd));
        let a = pango::AttrList::new();
        a.insert(pango::AttrFontFeatures::new("tnum 1"));
        l.set_attributes(Some(&a));
        l
    };
    let part = p.part;
    let key = format!("{}|{font}|{shape}|{w:.0}x{h:.0}|{part}", own.key());
    if fits.len() > 200 {
        fits.clear();
    }
    let (px, mid) = *fits.entry(key).or_insert_with(|| {
        let l = make(&shape, 200.0);
        let (ink, log) = l.pixel_extents();
        let k = (w / log.width().max(1) as f64).min(h / ink.height().max(1) as f64 * 0.92);
        let px = (200.0 * k * part).max(6.0);
        let (ink, _) = make(&shape, px).pixel_extents();
        (px, ink.y() as f64 + ink.height() as f64 / 2.0)
    });
    let id = format!("fill|{}|{font}|{px:.1}|{t}", own.key());
    if !p.cache.contains_key(&id) {
        let l = make(t, px);
        p.cache.insert(id.clone(), l);
    }
    let l = p.cache[&id].clone();
    let (_, log) = l.pixel_extents();
    let (tx, ty) = (x + (w - log.width() as f64) * p.side as f64 / 2.0 - log.x() as f64, y + h / 2.0 - mid);
    let put = |dy: f64, c: gdk::RGBA| {
        p.snap.save();
        p.snap.translate(&point(tx, ty + dy));
        p.snap.append_layout(&l, &c);
        p.snap.restore();
    };
    if shadow && p.shade == Shade::Usual {
        let r = (px * 0.05).clamp(2.0, 14.0);
        let light = c.iter().sum::<f64>() > 0.9;
        p.snap.push_blur(r);
        put(r * 0.35, if light { rgba([0.0; 3], 0.5) } else { rgba([1.0; 3], 0.4) });
        p.snap.pop();
    }
    put(0.0, rgba(c, 0.98));
}

fn analog(p: &mut Painter, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, _]: [f64; 4]) {
    let s = p.s;
    let (cx, cy, r) = (x + w / 2.0, y + w / 2.0, w / 2.0 - 4.0 * s);
    let fg = if i.get("card") == "none" { th.words([0.97, 0.97, 0.98]) } else { th.fg };
    fn turned(p: &Painter, (cx, cy): (f64, f64), angle: f64, from: f64, to: f64, width: f64, c: gdk::RGBA) {
        p.snap.save();
        p.snap.translate(&point(cx, cy));
        p.snap.rotate(angle as f32);
        p.fill(&p.rrect(-width / 2.0, -to, width, to - from, width / 2.0), c);
        p.snap.restore();
    }
    match i.get("style") {
        "numbers" => {
            for n in 1..=12 {
                let a = (n as f64 * 30.0).to_radians();
                let rr = r * 0.80;
                let (tx, ty) = (cx + a.sin() * rr, cy - a.cos() * rr);
                p.text(&n.to_string(), "Inter Display Medium", 24.0, 0.0, tx - 30.0 * s, ty - 15.0 * s, 60.0, 1, rgba(fg, 0.9), true);
            }
        }
        "plain" => {
            for n in 0..4 {
                turned(p, (cx, cy), n as f64 * 90.0, r * 0.84, r * 0.92, 4.0 * s, rgba(fg, 0.75));
            }
        }
        _ => {
            for n in 0..60 {
                let major = n % 5 == 0;
                turned(p, (cx, cy), n as f64 * 6.0, r * if major { 0.83 } else { 0.89 }, r * 0.93, if major { 3.5 } else { 1.6 } * s, rgba(fg, if major { 0.85 } else { 0.35 }));
            }
        }
    }
    let m = now.minute() as f64;
    let h = (now.hour() % 12) as f64 + m / 60.0;
    p.snap.push_blur(6.0 * s);
    turned(p, (cx, cy), h * 30.0, -r * 0.08, r * 0.50, 9.0 * s, rgba([0.0; 3], 0.35));
    turned(p, (cx, cy), m * 6.0, -r * 0.08, r * 0.76, 6.0 * s, rgba([0.0; 3], 0.35));
    p.snap.pop();
    turned(p, (cx, cy), h * 30.0, -r * 0.08, r * 0.50, 9.0 * s, rgba(fg, 0.96));
    turned(p, (cx, cy), m * 6.0, -r * 0.08, r * 0.76, 6.0 * s, rgba(c, 1.0));
    p.fill(&p.rrect(cx - 8.0 * s, cy - 8.0 * s, 16.0 * s, 16.0 * s, 8.0 * s), rgba(c, 1.0));
    p.fill(&p.rrect(cx - 3.0 * s, cy - 3.0 * s, 6.0 * s, 6.0 * s, 3.0 * s), rgba(fg, 1.0));
}

pub fn light_if_bare(i: &Item, th: &Theme) -> [f64; 3] {
    match i.get("card") {
        "none" | "dark" | "black" => th.words(CREAM),
        _ => th.fg,
    }
}

/// The days of a month in rows of seven, 0 = none. `first`: the week's first day (1 = Monday).
/// Six weeks (month, day) that hold a month: always as many rows, so a calendar stands still while
/// its months are turned. `first`: 1 = Monday … 7 = Sunday.
pub fn month_days(year: i32, month: i32, first: i32) -> Vec<(i32, i32)> {
    let Ok(start) = glib::DateTime::from_utc(year, month, 1, 12, 0, 0.0) else { return vec![] };
    let lead = (start.day_of_week() - first).rem_euclid(7);
    (0..42).filter_map(|k| start.add_days(k - lead).ok()).map(|d| (d.month(), d.day_of_month())).collect()
}

/// (year, month) so many months from another.
pub fn months_on(year: i32, month: i32, by: i32) -> (i32, i32) {
    let k = year * 12 + month - 1 + by;
    (k.div_euclid(12), k.rem_euclid(12) + 1)
}

/// A month that can be turned: the arrows and the wheel go through the months, a grey day goes to
/// its own month, and a press on the title comes back to today.
fn calendar(p: &mut Painter, i: &Item, th: &Theme, now: &glib::DateTime, turned: i32, lit: &Lit, [x, y, w, h]: [f64; 4]) -> Vec<Hit> {
    let s = p.s;
    let ar = i.arabic();
    let fg = light_if_bare(i, th);
    let (year, month) = months_on(now.year(), now.month(), turned);
    let mut hits = vec![];
    let mut can = |rect: [f64; 4], act: Act| {
        let on = lit.over == Some(&act);
        hits.push(Hit { rect, item: i.id.clone(), act });
        on
    };
    let pad = 26.0 * s;
    let cw = (w - 2.0 * pad) / 7.0;
    // (Arabic months run from right to left)
    let cx = |c: usize| x + pad + cw * (if ar { 6 - c } else { c }) as f64;
    let q = 34.0 * s;
    let head = y + 16.0 * s;
    for (c, by) in [(0usize, -1), (6, 1)] {
        let bx = cx(c) + (cw - q) / 2.0;
        let on = can([bx, head, q, q], Act::Month(by, 0));
        p.fill(&p.rrect(bx, head, q, q, q / 2.0), rgba(fg, if on { 0.16 } else { 0.06 }));
        // an arrow that points outwards
        let out = if (c == 0) != ar { -1.0 } else { 1.0 };
        let (mx, my, k) = (bx + q / 2.0, head + q / 2.0, 5.0 * s);
        let b = gsk::PathBuilder::new();
        b.move_to((mx - out * k * 0.5) as f32, (my - k) as f32);
        b.line_to((mx + out * k * 0.5) as f32, my as f32);
        b.line_to((mx - out * k * 0.5) as f32, (my + k) as f32);
        let stroke = gsk::Stroke::new((1.9 * s) as f32);
        stroke.set_line_cap(gsk::LineCap::Round);
        stroke.set_line_join(gsk::LineJoin::Round);
        p.snap.append_stroke(&b.to_path(), &stroke, &rgba(fg, if on { 1.0 } else { 0.8 }));
    }
    let tw = w - 2.0 * (pad + cw) - 8.0 * s;
    let tx = x + (w - tw) / 2.0;
    let mut title = format!("{} {year}", if ar { MONTHS_AR[month as usize - 1] } else { MONTHS_EN[month as usize - 1] });
    let mut col = rgba(fg, 0.97);
    if turned != 0 {
        let on = can([tx, head, tw, q], Act::Month(0, 0));
        p.fill(&p.rrect(tx, head, tw, q, q / 2.0), rgba(th.accent, if on { 0.30 } else { 0.16 }));
        if on {
            title = if ar { "العودة إلى اليوم" } else { "Back to today" }.into();
        }
        col = rgba(fg, 1.0);
    }
    p.text(&title, "Inter Display, Noto Sans Arabic SemiBold", 19.0, 0.0, tx, head + 5.0 * s, tw / s, 1, col, false);
    let first: i32 = i.get("first").parse().unwrap_or(7);
    for c in 0..7usize {
        let wd = ((first - 1 + c as i32) % 7) as usize;
        let name = if ar { DAYS_AR[wd].trim_start_matches("ال").to_string() } else { DAYS_EN[wd][..3].to_string() };
        let rest = if ar { wd == 4 || wd == 5 } else { wd >= 5 };
        p.text(&name, "Inter Display, Noto Sans Arabic Medium", if ar { 11.5 } else { 12.5 }, 0.0, cx(c), y + 66.0 * s, cw / s, 1, if rest { rgba(th.accent, 0.95) } else { rgba(fg, 0.62) }, false);
    }
    let top = y + 90.0 * s;
    let step = (h - 90.0 * s - 14.0 * s) / 6.0;
    let dark = th.accent.iter().sum::<f64>() > 1.5;
    for (k, (m, d)) in month_days(year, month, first).into_iter().enumerate() {
        let (c, my) = (k % 7, top + step * ((k / 7) as f64 + 0.5));
        let here = m == month;
        let today = m == now.month() && d == now.day_of_month() && turned.abs() <= 1;
        let q = (15.5 * s).min(step * 0.46);
        let cell = p.rrect(cx(c) + cw / 2.0 - q, my - q, 2.0 * q, 2.0 * q, 9.0 * s);
        let mut on = false;
        if !here {
            on = can([cx(c), my - step / 2.0, cw, step], Act::Month(if k < 7 { -1 } else { 1 }, k + 1));
        }
        if today && here {
            p.fill(&cell, rgba(th.accent, 0.95));
        } else if today {
            p.snap.append_border(&cell, &[(1.5 * s) as f32; 4], &[rgba(th.accent, 0.8); 4]);
        }
        let col = match (here, today) {
            (true, true) => rgba(if dark { [0.07; 3] } else { [1.0; 3] }, 1.0),
            (true, false) => rgba(fg, 0.94),
            _ => rgba(fg, if on { 0.62 } else { 0.36 }),
        };
        p.text(&d.to_string(), if today && here { "Inter Display Bold" } else { "Inter Display Medium" }, 14.5, 0.0, cx(c), my - 9.0 * s, cw / s, 1, col, true);
    }
    hits.push(Hit { rect: [x, y, w, h], item: i.id.clone(), act: Act::Days });
    hits
}

fn countdown(p: &mut Painter, fits: &mut HashMap<String, (f64, f64)>, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, h]: [f64; 4]) {
    let s = p.s;
    let ar = i.arabic();
    let fg = light_if_bare(i, th);
    // (no day chosen yet: the next first of January)
    let day = parse_day(i.get("date")).or_else(|| parse_day(&format!("{}-01-01", now.year() + 1)));
    let today = parse_day(&format!("{}-{}-{}", now.year(), now.month(), now.day_of_month()));
    let left = day.zip(today).map_or(0, |(d, t)| t.days_between(&d) as i64);
    let sans = "Inter Display, Noto Sans Arabic Medium";
    p.text(i.get("text"), sans, 18.0, 0.0, x + 20.0 * s, y + 22.0 * s, w / s - 40.0, 1, rgba(fg, 0.85), false);
    let (big, small) = match left {
        0 => (if ar { "اليوم" } else { "Today" }.to_string(), String::new()),
        n if n > 0 => (if ar && n == 2 { "2".into() } else { n.to_string() }, if ar { format!("{} متبقية", days_text(n, true)) } else { format!("{} left", days_text(n, false)) }),
        n => ((-n).to_string(), if ar { format!("{} مضت", days_text(-n, true)) } else { format!("{} ago", days_text(-n, false)) }),
    };
    fill_text(p, fits, &big, "Inter Display, Noto Sans Arabic Bold", [x + 30.0 * s, y + 62.0 * s, w - 60.0 * s, h - 122.0 * s], c, false);
    p.text(&small, sans, 16.0, 0.0, x + 20.0 * s, y + h - 46.0 * s, w / s - 40.0, 1, rgba(fg, 0.7), false);
}

fn music(p: &mut Painter, i: &Item, th: &Theme, d: &Data, r: [f64; 4]) {
    let np = d.playing.as_ref().filter(|n| !n.title.is_empty() && (n.music || i.get("what") == "all"));
    let Some(np) = np else {
        let ([x, y, w, h], s) = (r, p.s);
        let fg = light_if_bare(i, th);
        if i.get("style") == "row" {
            p.text(p.tr("Nothing is playing", "لا شيء قيد التشغيل"), "Inter Display, Noto Sans Arabic Medium", 18.0, 0.0, x, y + h / 2.0 - 12.0 * s, w / s, 1, rgba(fg, 0.7), false);
            return;
        }
        // a quiet player: a note in a ring
        let q = 34.0 * s;
        p.snap.append_border(&p.rrect(x + w / 2.0 - q, y + h * 0.40 - q, 2.0 * q, 2.0 * q, q), &[(2.0 * s) as f32; 4], &[rgba(fg, 0.35); 4]);
        p.text("♪", "Inter Display, Noto Sans Symbols2", 34.0, 0.0, x, y + h * 0.40 - 22.0 * s, w / s, 1, rgba(fg, 0.6), false);
        p.text(p.tr("Nothing is playing", "لا شيء قيد التشغيل"), "Inter Display, Noto Sans Arabic Medium", 16.0, 0.0, x, y + h * 0.40 + 54.0 * s, w / s, 1, rgba(fg, 0.7), false);
        return;
    };
    let pos = if np.playing && np.position_us > 0 { np.position_us + (glib::monotonic_time() - d.playing_at).max(0) } else { np.position_us };
    let pos = if np.length_us > 0 { pos.min(np.length_us) } else { pos };
    let art = d.art.as_ref().filter(|(k, _)| *k == np.art_url).map(|a| &a.1);
    if i.get("style") == "row" {
        more::song(p, np, pos, art, th, light_if_bare(i, th), r);
        return;
    }
    card::music_calm(p, np, pos, art, th, th.accent, r);
}

/// 0..1, text, colour.
type Reading = (f64, String, [f64; 3]);

/// The name and the reading of what a gauge measures; None: this computer does not tell.
fn measure(stat: &str, ar: bool, d: &Data, th: &Theme, c: [f64; 3]) -> (&'static str, Option<Reading>) {
    let t = |en: &'static str, a: &'static str| if ar { a } else { en };
    let st = &d.stats;
    let part = |v: f64| (v, format!("{:.0}%", v * 100.0), c);
    let hot = |t: f64| ((t / 100.0).clamp(0.0, 1.0), format!("{t:.0}°"), heat(th, t, c));
    match stat {
        "gpu" => (t("GPU", "الرسوميات"), st.gpu.map(part)),
        "ram" => (t("RAM", "الذاكرة"), (st.ram_total_gib > 0.0).then(|| part(st.ram))),
        "vram" => (t("VRAM", "ذاكرة الكرت"), d.vram.filter(|v| v.1 > 0).map(|(u, t)| part(u as f64 / t as f64))),
        "cpu_temp" => (t("CPU °C", "حرارة المعالج"), st.cpu_temp.map(hot)),
        "gpu_temp" => (t("GPU °C", "حرارة الكرت"), st.gpu_temp.map(hot)),
        "disk" => (t("DISK", "القرص"), d.disks.first().filter(|x| x.total > 0).map(|x| {
            let v = x.used as f64 / x.total as f64;
            (v, format!("{:.0}%", v * 100.0), if v > 0.9 { th.tone(HOT) } else { c })
        })),
        _ => (t("CPU", "المعالج"), (d.n > 0).then(|| part(st.cpu))),
    }
}

fn arc(cx: f64, cy: f64, r: f64, from: f64, to: f64) -> gsk::Path {
    let b = gsk::PathBuilder::new();
    let at = |a: f64| (cx + r * a.to_radians().sin(), cy - r * a.to_radians().cos());
    let (x0, y0) = at(from);
    b.move_to(x0 as f32, y0 as f32);
    let n = ((to - from) / 60.0).ceil().max(1.0) as usize;
    for k in 1..=n {
        let (x, y) = at(from + (to - from) * k as f64 / n as f64);
        b.svg_arc_to(r as f32, r as f32, 0.0, false, true, x as f32, y as f32);
    }
    b.to_path()
}

fn gauge(p: &mut Painter, i: &Item, th: &Theme, c: [f64; 3], d: &Data, [x, y, w, h]: [f64; 4]) {
    let s = p.s;
    let fg = light_if_bare(i, th);
    let (name, v) = measure(i.get("stat"), p.ar, d, th, c);
    if i.get("style") == "pill" {
        let (bh, pad) = (64.0 * s, 22.0 * s);
        let (f, t, c) = v.unwrap_or((0.0, "–".into(), c));
        p.text(&t, "Inter Display SemiBold", 20.0, 0.0, x + w - pad - 58.0 * s, y + bh / 2.0 - 13.0 * s, 58.0, 2, rgba(fg, 0.98), true);
        let (bw, by) = (w - 2.0 * pad - 68.0 * s, y + bh / 2.0 - 4.0 * s);
        p.fill(&p.rrect(x + pad, by, bw, 8.0 * s, 4.0 * s), rgba(fg, 0.14));
        p.fill(&p.rrect(x + pad, by, (bw * f.clamp(0.0, 1.0)).max(8.0 * s), 8.0 * s, 4.0 * s), rgba(c, 0.98));
        p.text(name, "Inter Display SemiBold", 15.0, 1.0, x, y + h - 22.0 * s, w / s, 1, rgba(if i.settings.contains_key("ink") { fg } else { th.words_below() }, 0.92), false);
        return;
    }
    let (cx, cy, r) = (x + w / 2.0, y + 86.0 * s, 58.0 * s);
    let stroke = gsk::Stroke::new((11.0 * s) as f32);
    stroke.set_line_cap(gsk::LineCap::Round);
    p.snap.append_stroke(&arc(cx, cy, r, -135.0, 135.0), &stroke, &rgba(fg, 0.14));
    match &v {
        Some((f, t, c)) => {
            p.snap.append_stroke(&arc(cx, cy, r, -135.0, -135.0 + 270.0 * f.clamp(0.004, 1.0)), &stroke, &rgba(*c, 0.98));
            p.text(t, "Inter Display SemiBold", 30.0, 0.0, x, cy - 19.0 * s, w / s, 1, rgba(fg, 0.98), true);
        }
        None => {
            p.text("–", "Inter Display SemiBold", 30.0, 0.0, x, cy - 19.0 * s, w / s, 1, rgba(fg, 0.5), true);
        }
    }
    p.text(name, "Inter Display SemiBold", 15.0, 1.0, x, y + h - 42.0 * s, w / s, 1, rgba(fg, 0.75), false);
}

/// A line through the values (oldest first, newest at the right edge) and the area under it.
fn line(p: &Painter, v: &std::collections::VecDeque<f64>, max: f64, [x, y, w, h]: [f64; 4], c: [f64; 3]) {
    if v.len() < 2 || max <= 0.0 {
        return;
    }
    let step = w / (crate::feed::HISTORY - 1) as f64;
    let x0 = x + w - step * (v.len() - 1) as f64;
    let at = |k: usize| ((x0 + step * k as f64) as f32, (y + h - h * (v[k] / max).clamp(0.0, 1.0)) as f32);
    let (top, area) = (gsk::PathBuilder::new(), gsk::PathBuilder::new());
    area.move_to(x0 as f32, (y + h) as f32);
    for k in 0..v.len() {
        let (a, b) = at(k);
        if k == 0 { top.move_to(a, b) } else { top.line_to(a, b) }
        area.line_to(a, b);
    }
    area.line_to((x + w) as f32, (y + h) as f32);
    area.close();
    let bounds = graphene::Rect::new(x as f32, y as f32, w as f32, h as f32);
    p.snap.push_fill(&area.to_path(), gsk::FillRule::Winding);
    p.snap.append_linear_gradient(&bounds, &point(0.0, y), &point(0.0, y + h), &[gsk::ColorStop::new(0.0, rgba(c, 0.38)), gsk::ColorStop::new(1.0, rgba(c, 0.02))]);
    p.snap.pop();
    let stroke = gsk::Stroke::new((2.4 * p.s) as f32);
    stroke.set_line_join(gsk::LineJoin::Round);
    p.snap.append_stroke(&top.to_path(), &stroke, &rgba(c, 0.98));
}

/// The same as columns; of several side by side.
fn columns(p: &Painter, v: &std::collections::VecDeque<f64>, max: f64, [x, y, w, h]: [f64; 4], c: [f64; 3], (k, of): (usize, usize)) {
    let n = 30usize;
    let each = crate::feed::HISTORY / n;
    let pitch = w / n as f64;
    let bw = (pitch * 0.72 / of as f64).max(1.0);
    for (j, part) in v.iter().rev().collect::<Vec<_>>().chunks(each).take(n).enumerate() {
        let mean = part.iter().copied().sum::<f64>() / part.len() as f64;
        let tall = (h * (mean / max.max(1e-9)).clamp(0.0, 1.0)).max(2.0 * p.s);
        let bx = x + w - pitch * (j + 1) as f64 + pitch * 0.14 + bw * k as f64;
        p.fill(&p.rrect(bx, y + h - tall, bw * 0.92, tall, (bw * 0.3).min(tall / 2.0)), rgba(c, 0.95));
    }
}

fn graph(p: &mut Painter, i: &Item, th: &Theme, d: &Data, [x, y, w, h]: [f64; 4]) {
    // (a small one has small text)
    p.s *= (h / (150.0 * p.s)).min(w / (330.0 * p.s)).clamp(0.6, 1.0);
    let s = p.s;
    let fg = light_if_bare(i, th);
    let [a, b, m] = tones_on(th);
    let pc = |v: f64| format!("{:.0}%", v * 100.0);
    let st = &d.stats;
    let (cpu, card, ram) = if p.ar { ("المعالج", "الرسوميات", "الذاكرة") } else { ("CPU", "GPU", "RAM") };
    let gpu = (card, st.gpu.map_or("–".into(), pc), &d.gpu, b);
    let bars = i.get("style") == "bars";
    let of = match i.get("stat") {
        "cpu" => vec![(cpu, pc(st.cpu), &d.cpu, a)],
        "gpu" => vec![gpu],
        "ram" => vec![(ram, pc(st.ram), &d.ram, m)],
        "net" => vec![("↓", sysstat::rate_text(d.net.down), &d.down, a), ("↑", sysstat::rate_text(d.net.up), &d.up, b)],
        _ => vec![(cpu, pc(st.cpu), &d.cpu, a), gpu],
    };
    let pad = 20.0 * s;
    let col = (w - 2.0 * pad) / of.len() as f64;
    for (k, (name, value, _, c)) in of.iter().enumerate() {
        let lx = x + pad + col * k as f64;
        p.fill(&p.rrect(lx, y + 22.0 * s, 9.0 * s, 9.0 * s, 4.5 * s), rgba(*c, 1.0));
        let (nw, vx) = if p.ar && name.chars().count() > 1 { (74.0, 96.0) } else if name.chars().count() == 1 { (60.0, 38.0) } else { (60.0, 58.0) };
        p.text(name, "Inter Display, Noto Sans Arabic Medium", 14.0, if card::is_arabic(name) { 0.0 } else { 0.5 }, lx + 17.0 * s, y + 17.0 * s, nw, 0, rgba(fg, 0.75), false);
        p.text(value, "Inter Display SemiBold", 16.0, 0.0, lx + vx * s, y + 15.5 * s, col / s - vx - 2.0, 0, rgba(fg, 0.97), true);
    }
    // a share ends at 100 %; a rate at its highest in sight (at least 100 KB/s, or noise fills it)
    let max = if i.get("stat") == "net" { d.down.iter().chain(&d.up).cloned().fold(1e5, f64::max) * 1.1 } else { 1.0 };
    let area = [x + pad, y + 52.0 * s, w - 2.0 * pad, h - 52.0 * s - 18.0 * s];
    for k in 0..3 {
        p.fill(&p.rrect(area[0], area[1] + area[3] * k as f64 / 2.0, area[2], 1.0, 0.0), rgba(fg, 0.10));
    }
    for (n, (_, _, v, c)) in of.iter().enumerate() {
        if bars { columns(p, v, max, area, *c, (n, of.len())) } else { line(p, v, max, area, *c) }
    }
}

fn note(p: &mut Painter, i: &Item, text: &str, c: [f64; 3], [x, y, w, h]: [f64; 4], u: f64) {
    let bare = i.get("card") == "none";
    let px = match i.get("size") {
        "s" => 16.0,
        "l" => 34.0,
        "xl" => 58.0,
        _ => 22.0,
    } * u;
    let pad = if bare { 0.0 } else { 22.0 * u };
    let font = match i.get("style") {
        "serif" => "Noto Serif Display, Noto Naskh Arabic, Amiri",
        "hand" => "Smooch, Aref Ruqaa, Noto Nastaliq Urdu",
        _ => "Inter Display, Noto Sans Arabic Medium",
    };
    let l = p.w.create_pango_layout(Some(text));
    let mut fd = p.own.over(font);
    // (hand-written letters are small for their size)
    let full = px * if i.get("style") == "hand" && p.own.family.is_empty() { 1.35 } else { 1.0 };
    fd.set_absolute_size(full * pango::SCALE as f64);
    l.set_font_description(Some(&fd));
    l.set_width(((w - 2.0 * pad).max(1.0) as i32) * pango::SCALE);
    l.set_height(((h - 2.0 * pad).max(1.0) as i32) * pango::SCALE);
    l.set_wrap(pango::WrapMode::WordChar);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l.set_auto_dir(true);
    // (one line is always whole, also in a box made lower than it)
    let line = l.line_readonly(0).map_or(0, |l| l.pixel_extents().1.height()) as f64;
    let room = h - 2.0 * pad.min(h * 0.12);
    if line > room {
        fd.set_absolute_size(full * room / line * pango::SCALE as f64);
        l.set_font_description(Some(&fd));
    }
    // (they come in turn, long and short: a long one is made smaller before it is cut)
    if i.kind == "andalus:words" {
        for k in [0.9, 0.8, 0.7, 0.6, 0.5] {
            if !l.is_ellipsized() {
                break;
            }
            fd.set_absolute_size(full * k * pango::SCALE as f64);
            l.set_font_description(Some(&fd));
        }
    }
    // ("your words" stand in the middle, one of them at a time)
    let center = i.get("align") == "center" || i.kind == "andalus:words";
    l.set_alignment(if center { pango::Alignment::Center } else if i.get("align") == "end" { pango::Alignment::Right } else { pango::Alignment::Left });
    let (_, log) = l.pixel_extents();
    let ty = if center || line > room { y + (h - log.height() as f64) / 2.0 } else { y + pad };
    let put = |dy: f64, c: gdk::RGBA| {
        p.snap.save();
        p.snap.translate(&point(x + pad, ty + dy));
        p.snap.append_layout(&l, &c);
        p.snap.restore();
    };
    if bare && p.shade == Shade::Usual {
        p.snap.push_blur(px * 0.18);
        put(px * 0.06, rgba(card::halo(rgba(c, 1.0)), 0.55));
        p.snap.pop();
    }
    put(0.0, rgba(c, 0.97));
}

fn to_do(p: &mut Painter, page: &str, i: &Item, th: &Theme, c: [f64; 3], [x, y, w, h]: [f64; 4]) -> Vec<Hit> {
    p.s *= match i.get("size") {
        "s" => 0.84,
        "l" => 1.35,
        _ => 1.0,
    };
    p.s = p.s.min(w / 200.0);
    let (s, ar) = (p.s, i.arabic());
    let fg = light_if_bare(i, th);
    let (sans, semi) = ("Inter Display, Noto Sans Arabic Medium", "Inter Display, Noto Sans Arabic SemiBold");
    let pad = 22.0 * s;
    let iw = w - 2.0 * pad;
    let at = |from: f64, width: f64| if ar { x + w - pad - from - width } else { x + pad + from };
    let (start, end) = if ar { (2u8, 0u8) } else { (0, 2) };
    let mut all: Vec<(String, String, bool)> = todo::tasks(i.get("text")).into_iter().map(|(k, l)| (todo::is_ticked(page, &i.id, &k), k, l)).map(|(d, k, l)| (k, l, d)).collect();
    let done = all.iter().filter(|t| t.2).count();
    if i.get("done") == "last" {
        all.sort_by_key(|t| t.2);
    }
    let mut cy = y + 20.0 * s;
    let title = i.get("title").trim();
    if !title.is_empty() {
        p.text(title, semi, 20.0, 0.0, at(0.0, iw - 60.0 * s), cy, iw / s - 60.0, start, rgba(fg, 0.98), false);
        if !all.is_empty() {
            p.text(&format!("{done}/{}", all.len()), sans, 14.0, 0.0, at(iw - 56.0 * s, 56.0 * s), cy + 5.0 * s, 56.0, end, rgba(fg, 0.62), true);
        }
        cy += 40.0 * s;
    }
    if all.is_empty() {
        p.text(p.tr("Nothing to do", "لا مهام"), sans, 16.0, 0.0, at(0.0, iw), cy, iw / s, start, rgba(fg, 0.62), false);
        return vec![];
    }
    let mut hits = vec![];
    let q = 20.0 * s;
    let tw = iw - q - 12.0 * s;
    let bottom = y + h - 12.0 * s;
    for (n, (key, words, ticked)) in all.iter().enumerate() {
        let l = p.w.create_pango_layout(Some(words));
        let mut fd = p.own.over(sans);
        fd.set_absolute_size((17.0 * s).max(7.0) * pango::SCALE as f64);
        l.set_font_description(Some(&fd));
        l.set_width((tw.max(1.0) as i32) * pango::SCALE);
        // (two lines at most)
        l.set_height(-2);
        l.set_wrap(pango::WrapMode::WordChar);
        l.set_ellipsize(pango::EllipsizeMode::End);
        // beside its box, whichever way it is read
        let rtl = pango::find_base_dir(words) == pango::Direction::Rtl;
        l.set_alignment(if rtl == ar { pango::Alignment::Left } else { pango::Alignment::Right });
        if *ticked {
            let a = pango::AttrList::new();
            a.insert(pango::AttrInt::new_strikethrough(true));
            l.set_attributes(Some(&a));
        }
        let th_ = l.pixel_extents().1.height() as f64;
        let row = th_.max(q) + 12.0 * s;
        let more = all.len() - n;
        // (room for "+ n more" under it, unless it is the last)
        if cy + row + if more > 1 { 24.0 * s } else { 0.0 } > bottom {
            let text = if ar { format!("+{more} أخرى") } else { format!("+{more} more") };
            p.text(&text, sans, 14.0, 0.0, at(0.0, iw), cy + 4.0 * s, iw / s, start, rgba(fg, 0.62), false);
            break;
        }
        let first = th_ / l.line_count().max(1) as f64;
        let (bx, by) = (at(0.0, q), cy + 6.0 * s + ((first - q) / 2.0).max(0.0));
        let b = p.rrect(bx, by, q, q, 6.0 * s);
        if *ticked {
            p.fill(&b, rgba(c, 0.95));
            let k = gsk::PathBuilder::new();
            k.move_to((bx + q * 0.26) as f32, (by + q * 0.53) as f32);
            k.line_to((bx + q * 0.44) as f32, (by + q * 0.70) as f32);
            k.line_to((bx + q * 0.75) as f32, (by + q * 0.32) as f32);
            let stroke = gsk::Stroke::new((2.4 * s) as f32);
            stroke.set_line_cap(gsk::LineCap::Round);
            stroke.set_line_join(gsk::LineJoin::Round);
            p.snap.append_stroke(&k.to_path(), &stroke, &if c.iter().sum::<f64>() > 1.5 { rgba([0.07; 3], 1.0) } else { rgba([1.0; 3], 1.0) });
        } else {
            p.snap.append_border(&b, &[(1.8 * s).max(1.0) as f32; 4], &[rgba(fg, 0.5); 4]);
        }
        p.snap.save();
        p.snap.translate(&point(at(q + 12.0 * s, tw), cy + 6.0 * s));
        p.snap.append_layout(&l, &rgba(fg, if *ticked { 0.5 } else { 0.96 }));
        p.snap.restore();
        hits.push(Hit { rect: [x, cy, w, row], item: i.id.clone(), act: Act::Tick(key.clone()) });
        cy += row;
    }
    hits
}

/// "+3 h", "-5:30 h", "same time".
pub fn apart_text(minutes: i64, arabic: bool) -> String {
    if minutes == 0 {
        return if arabic { "التوقيت نفسه" } else { "same time" }.into();
    }
    let (h, m) = (minutes.abs() / 60, minutes.abs() % 60);
    let n = format!("{}{h}{}", if minutes < 0 { "−" } else { "+" }, if m == 0 { String::new() } else { format!(":{m:02}") });
    // (the sign stays before the number in a line read from the right)
    if arabic { format!("\u{200e}{n} س") } else { format!("{n} h") }
}

fn world(p: &mut Painter, i: &Item, th: &Theme, c: [f64; 3], now: &glib::DateTime, [x, y, w, h]: [f64; 4]) {
    let (s, ar) = (p.s, i.arabic());
    let fg = light_if_bare(i, th);
    let of: Vec<&cities::City> = ["c1", "c2", "c3"].iter().filter_map(|k| cities::find(i.get(k))).collect();
    let pad = 26.0 * s;
    let iw = w - 2.0 * pad;
    let at = |from: f64, width: f64| if ar { x + w - pad - from - width } else { x + pad + from };
    let (start, end) = if ar { (2u8, 0u8) } else { (0, 2) };
    let row = (h - 24.0 * s) / of.len().max(1) as f64;
    for (n, city) in of.iter().enumerate() {
        let my = y + 12.0 * s + row * (n as f64 + 0.5);
        if n > 0 {
            p.fill(&p.rrect(x + pad, my - row / 2.0, iw, 1.0, 0.0), rgba(fg, 0.12));
        }
        let there = cities::time_in(city, now);
        p.text(if ar { city.3 } else { city.2 }, "Inter Display, Noto Sans Arabic SemiBold", 19.0, 0.0, at(0.0, iw * 0.56), my - 24.0 * s, iw * 0.56 / s, start, rgba(fg, 0.97), false);
        let (time, half, below) = match &there {
            Some(t) => {
                let (days, minutes) = cities::apart(now, t);
                let day = match days {
                    1 => p.tr("Tomorrow", "غدًا"),
                    -1 => p.tr("Yesterday", "أمس"),
                    _ => p.tr("Today", "اليوم"),
                };
                let (time, half) = if i.get("hours") == "12" {
                    (format!("{}:{:02}", (t.hour() + 11) % 12 + 1, t.minute()), if t.hour() < 12 { p.tr("AM", "ص") } else { p.tr("PM", "م") })
                } else {
                    (format!("{:02}:{:02}", t.hour(), t.minute()), "")
                };
                (time, half, format!("{day}{} {}", p.tr(",", "،"), apart_text(minutes, ar)))
            }
            None => ("–".into(), "", String::new()),
        };
        p.text(&below, "Inter Display, Noto Sans Arabic Medium", 13.5, 0.0, at(0.0, iw * 0.56), my + 3.0 * s, iw * 0.56 / s, start, rgba(fg, 0.62), true);
        if i.get("style") == "hands" {
            let q = (row * 0.40).min(34.0 * s);
            if let Some(t) = &there {
                more::dial(p, t, at(iw - 2.0 * q, 2.0 * q) + q, my, q, fg, c);
            }
            continue;
        }
        let aside = if half.is_empty() { 0.0 } else { 32.0 * s };
        p.text(&time, "Inter Display SemiBold", 36.0, 0.0, at(iw * 0.52, iw * 0.48 - aside), my - 23.0 * s, (iw * 0.48 - aside) / s, end, rgba(c, 0.98), true);
        p.text(half, "Inter Display, Noto Sans Arabic SemiBold", 14.0, 0.0, at(iw - aside, aside), my - 3.0 * s, aside / s, end, rgba(fg, 0.7), false);
    }
}

/// "3 h 10 min", in steps of five minutes: it is a guess, and should not jump about.
fn hours_text(seconds: u64, arabic: bool) -> String {
    let m = ((seconds + 150) / 300 * 5).max(5);
    let (h, m) = (m / 60, m % 60);
    let (a, b) = if arabic { ("س", "د") } else { ("h", "min") };
    match (h, m) {
        (0, m) => format!("{m} {b}"),
        (h, 0) => format!("{h} {a}"),
        (h, m) => format!("{h} {a} {m} {b}"),
    }
}

fn battery_card(p: &mut Painter, i: &Item, th: &Theme, c: [f64; 3], d: &Data, [x, y, w, h]: [f64; 4]) {
    use battery::State;
    let (s, ar) = (p.s, i.arabic());
    let fg = light_if_bare(i, th);
    let (sans, semi) = ("Inter Display, Noto Sans Arabic Medium", "Inter Display, Noto Sans Arabic SemiBold");
    let pad = 26.0 * s;
    let iw = w - 2.0 * pad;
    let at = |from: f64, width: f64| if ar { x + w - pad - from - width } else { x + pad + from };
    let start = if ar { 2u8 } else { 0 };
    // the battery: its body, its pole at the end it is read to, how full
    let (gw, gh, gy) = (84.0 * s, 42.0 * s, y + 30.0 * s);
    let gx = at(0.0, gw);
    p.snap.append_border(&p.rrect(gx, gy, gw, gh, 11.0 * s), &[(2.6 * s) as f32; 4], &[rgba(fg, 0.55); 4]);
    p.fill(&p.rrect(if ar { gx - 7.0 * s } else { gx + gw + 2.5 * s }, gy + gh / 2.0 - 7.0 * s, 4.5 * s, 14.0 * s, 2.0 * s), rgba(fg, 0.55));
    let Some(b) = d.battery else {
        let t = if d.n > 0 { p.tr("No battery", "لا توجد بطارية") } else { "" };
        p.text(t, sans, 16.0, 0.0, at(0.0, iw), y + h - 50.0 * s, iw / s, start, rgba(fg, 0.7), false);
        return;
    };
    let on_mains = b.state != State::Discharging;
    let tone = match b.level {
        l if l <= 0.15 && !on_mains => th.tone(HOT),
        l if l <= 0.30 && !on_mains => th.tone(WARM),
        _ => c,
    };
    let room = gw - 11.0 * s;
    let fw = (room * b.level.clamp(0.0, 1.0)).max(5.0 * s);
    p.fill(&p.rrect(if ar { gx + gw - 5.5 * s - fw } else { gx + 5.5 * s }, gy + 5.5 * s, fw, gh - 11.0 * s, 6.5 * s), rgba(tone, 0.98));
    if b.state == State::Charging {
        // a bolt
        let k = gsk::PathBuilder::new();
        for (n, (a, b)) in [(0.12, -0.42), (-0.22, 0.08), (-0.02, 0.08), (-0.12, 0.42), (0.22, -0.08), (0.02, -0.08)].iter().enumerate() {
            let (a, b) = ((gx + gw / 2.0 + a * gh) as f32, (gy + gh / 2.0 + b * gh * 0.86) as f32);
            if n == 0 { k.move_to(a, b) } else { k.line_to(a, b) }
        }
        k.close();
        let k = k.to_path();
        p.snap.append_stroke(&k, &gsk::Stroke::new((3.0 * s) as f32), &rgba([0.07; 3], 0.55));
        p.snap.append_fill(&k, gsk::FillRule::Winding, &rgba([1.0; 3], 1.0));
    }
    p.text(&format!("{:.0}%", b.level * 100.0), semi, 40.0, 0.0, at(gw + 24.0 * s, iw - gw - 24.0 * s), gy - 4.5 * s, (iw - gw) / s - 24.0, start, rgba(fg, 0.98), true);
    let words = match (b.state, b.left) {
        (State::Discharging, Some(t)) => if ar { format!("بقي نحو {}", hours_text(t, true)) } else { format!("About {} left", hours_text(t, false)) },
        (State::Discharging, None) => p.tr("On battery", "على البطارية").into(),
        (State::Charging, Some(t)) => if ar { format!("تمتلئ خلال {}", hours_text(t, true)) } else { format!("Full in about {}", hours_text(t, false)) },
        (State::Charging, None) => p.tr("Charging", "قيد الشحن").into(),
        (State::Full, _) => p.tr("Full", "ممتلئة").into(),
        (State::Plugged, _) => p.tr("Plugged in, not charging", "موصولة بالكهرباء ولا تُشحن").into(),
    };
    p.text(&words, sans, 16.0, 0.0, at(0.0, iw), y + h - 50.0 * s, iw / s, start, rgba(fg, 0.75), true);
}

/// A picture file, made once off the UI thread, at most 1600 px on its long side.
pub fn picture_file(all: &Pictures, file: &str, w: &gtk::Widget) -> Option<gdk::Texture> {
    if let Some(t) = all.borrow().get(file) {
        return t.clone();
    }
    all.borrow_mut().insert(file.into(), None);
    let (all, key, path, w) = (Rc::downgrade(all), file.to_string(), std::path::PathBuf::from(file), w.downgrade());
    glib::spawn_future_local(async move {
        let read = gio::spawn_blocking(move || {
            let i = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
            let i = if i.width().max(i.height()) > 1600 { i.thumbnail(1600, 1600) } else { i };
            let i = i.to_rgba8();
            Some((i.width(), i.height(), i.into_raw()))
        });
        let Ok(Some((iw, ih, px))) = read.await else { return };
        let t: gdk::Texture = gdk::MemoryTexture::new(iw as i32, ih as i32, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from_owned(px), iw as usize * 4).upcast();
        if let Some(all) = all.upgrade() {
            all.borrow_mut().insert(key, Some(t));
        }
        if let Some(w) = w.upgrade() {
            w.queue_draw();
        }
    });
    None
}

/// `tex` filling a box, its middle kept.
pub fn cover(snap: &gtk::Snapshot, tex: &gdk::Paintable, [x, y, w, h]: [f64; 4]) {
    let (tw, th) = (tex.intrinsic_width().max(1) as f64, tex.intrinsic_height().max(1) as f64);
    let k = (w / tw).max(h / th);
    let (dw, dh) = (tw * k, th * k);
    snap.save();
    snap.translate(&point(x + (w - dw) / 2.0, y + (h - dh) / 2.0));
    tex.snapshot(snap, dw, dh);
    snap.restore();
}

/// A picture in its shape; on a background it has a mat around it.
fn picture(p: &mut Painter, tex: Option<gdk::Texture>, i: &Item, l: &Look, f: &Frame, [x, y, w, h]: [f64; 4]) {
    let (th, u) = (&l.th, f.unit);
    let shape = i.get("shape");
    let paper = shape == "paper";
    let (mut r, mut radius) = match shape {
        "circle" => {
            let q = w.min(h);
            ([x + (w - q) / 2.0, y + (h - q) / 2.0, q, q], q / 2.0)
        }
        "paper" => ([x, y, w, h], 4.0 * u),
        _ => ([x, y, w, h], look::number(i, "corner").filter(|_| l.back.is_none()).map_or((24.0 * u).min(h * 0.2), |c| (c * u).min(w.min(h) / 2.0))),
    };
    if l.back.is_some() {
        // (a round one stays round: its corners are not chosen)
        let mut l = l.clone();
        if let Some(b) = l.back.as_mut().filter(|_| shape == "circle") {
            b.corner = None;
        }
        f.back(p.snap, &l, r, radius, u);
        let m = (r[2].min(r[3]) * 0.07).min(26.0 * u);
        let round = l.back.as_ref().and_then(|b| b.corner).map_or(radius, |c| c * u);
        r = look::inset(r, m);
        radius = (round - m).max(if shape == "circle" { 0.0 } else { 4.0 * u });
    }
    let [x, y, w, h] = r;
    let b = p.rrect(r[0], r[1], r[2], r[3], radius);
    // (without a background the corners and the edge are the picture's own)
    let edge = i.get("edge");
    if l.back.is_none() && edge != "no" {
        let (blur, down, dark) = if edge == "deep" { (30.0, 12.0, 0.6) } else { (16.0, 6.0, 0.35) };
        p.snap.push_blur(blur * u);
        p.fill(&p.rrect(r[0], r[1] + down * u, r[2], r[3], radius), rgba([0.0; 3], dark));
        p.snap.pop();
    }
    let m = if paper { w.min(h) * 0.045 } else { 0.0 };
    let (inner, ir) = if paper {
        p.fill(&b, rgba(visual::hex_rgb(i.get("paper")).unwrap_or([0.96, 0.95, 0.92]), 1.0));
        ([x + m, y + m, w - 2.0 * m, h - 2.0 * m - m * 2.4], 2.0 * u)
    } else {
        (r, radius)
    };
    let clip = p.rrect(inner[0], inner[1], inner[2], inner[3], ir);
    p.snap.push_rounded_clip(&clip);
    match tex {
        Some(t) => cover(p.snap, t.upcast_ref(), inner),
        None => {
            // no picture yet: a quiet hill and sun
            let [a, b, _] = tones_on(th);
            p.snap.append_linear_gradient(clip.bounds(), &point(0.0, inner[1]), &point(0.0, inner[1] + inner[3]), &[gsk::ColorStop::new(0.0, rgba(a, 0.55)), gsk::ColorStop::new(1.0, rgba(b, 0.45))]);
            let q = inner[3] * 0.13;
            p.fill(&p.rrect(inner[0] + inner[2] * 0.68, inner[1] + inner[3] * 0.2, 2.0 * q, 2.0 * q, q), rgba([1.0; 3], 0.8));
            for (dx, up, al) in [(0.0, 0.52, 0.35), (0.38, 0.38, 0.5)] {
                let hill = gsk::PathBuilder::new();
                let (bx, by) = (inner[0] + inner[2] * dx, inner[1] + inner[3]);
                hill.move_to(bx as f32 - (inner[2] * 0.2) as f32, by as f32);
                hill.line_to((bx + inner[2] * 0.25) as f32, (by - inner[3] * up) as f32);
                hill.line_to((bx + inner[2] * 0.75) as f32, by as f32);
                hill.close();
                p.snap.append_fill(&hill.to_path(), gsk::FillRule::Winding, &rgba([1.0; 3], al));
            }
        }
    }
    p.snap.pop();
    if l.back.is_none() && edge == "line" {
        p.snap.append_border(&b, &[(2.0 * u).max(1.0) as f32; 4], &[rgba(th.accent, 0.95); 4]);
    }
}

// ───────────────────────────── the busiest apps

pub fn icon(icons: &mut HashMap<String, Option<gdk::Paintable>>, w: &gtk::Widget, name: &str, px: i32) -> Option<gdk::Paintable> {
    icons
        .entry(name.to_string())
        .or_insert_with(|| {
            if name.starts_with('/') {
                // (small files: a game's own icon, or the picture its owner chose)
                return gdk::Texture::from_filename(name).ok().map(|t| t.upcast());
            }
            let theme = gtk::IconTheme::for_display(&w.display());
            if name.is_empty() || !theme.has_icon(name) {
                return None;
            }
            Some(theme.lookup_icon(name, &[], px, w.scale_factor(), gtk::TextDirection::Ltr, gtk::IconLookupFlags::empty()).upcast())
        })
        .clone()
}

pub fn memory_text(b: u64) -> String {
    let g = b as f64 / (1u64 << 30) as f64;
    if g >= 0.995 {
        format!("{g:.1} GB")
    } else {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    }
}

fn share_text(v: f64) -> String {
    if v > 0.0 && v < 10.0 {
        format!("{v:.1}%")
    } else {
        format!("{v:.0}%")
    }
}

#[allow(clippy::too_many_arguments)]
fn top(p: &mut Painter, icons: &mut HashMap<String, Option<gdk::Paintable>>, shown: &mut HashMap<String, (u64, procs::Sort, Vec<String>)>, i: &Item, th: &Theme, d: &Data, sort: procs::Sort, lit: &Lit, [x, y, w, h]: [f64; 4]) -> Vec<Hit> {
    p.s *= match i.get("size") {
        "s" => 0.82,
        "l" => 1.25,
        _ => 1.0,
    };
    // (never larger than the narrow box can hold)
    p.s = p.s.min(w / 470.0);
    let s = p.s;
    let ar = i.arabic();
    let t = |en: &'static str, a: &'static str| if ar { a } else { en };
    let fg = light_if_bare(i, th);
    let [ccpu, cgpu, cram] = tones_on(th);
    let sans = "Inter Display, Noto Sans Arabic Medium";
    let semi = "Inter Display, Noto Sans Arabic SemiBold";
    let pad = 28.0 * s;
    let iw = w - 2.0 * pad;
    // places are counted from the reading side: Arabic runs from the right
    let at = |from: f64, width: f64| if ar { x + w - pad - from - width } else { x + pad + from };
    let (start, end) = if ar { (2u8, 0u8) } else { (0, 2) };
    let mut hits = vec![];
    let Some(list) = d.top.as_ref() else {
        p.text(t("Counting…", "جارٍ القياس…"), sans, 17.0, 0.0, x, y + h / 2.0 - 12.0 * s, w / s, 1, rgba(fg, 0.7), false);
        return hits;
    };
    let mut cy = y + 24.0 * s;
    p.text(t("Top apps", "أكثر التطبيقات استخدامًا"), semi, 21.0, 0.0, at(0.0, iw), cy, iw / s, start, rgba(fg, 0.98), false);
    let up = d.stats.uptime_s;
    let up = if ar { card::uptime_ar(up) } else { format!("up {}", sysstat::uptime_text(up)) };
    p.text(&up, sans, 13.5, 0.0, at(0.0, iw), cy + 6.0 * s, iw / s, end, rgba(fg, 0.62), true);
    cy += 48.0 * s;
    let st = &d.stats;
    let gpu_known = list.apps.iter().any(|a| a.gpu.is_some());
    if i.get("show") != "list" && h > 420.0 * s {
        // three meters …
        let vram = d.vram.map(|(u, a)| format!("VRAM {} / {:.0} GB", memory_text(u), a as f64 / (1u64 << 30) as f64)).unwrap_or_default();
        let ram = format!("{} \u{2066}{:.0} GB\u{2069}", t("of", "من"), st.ram_total_gib);
        let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
        let threads = if ar { format!("{cores} خيطًا") } else { format!("{cores} threads") };
        let mut m = vec![(t("Processor", "المعالج"), Some(st.cpu), share_text((st.cpu * 100.0).round()), st.cpu_temp, threads, ccpu)];
        if st.gpu.is_some() {
            m.push((t("Graphics", "الرسوميات"), st.gpu, share_text((st.gpu.unwrap_or(0.0) * 100.0).round()), st.gpu_temp, vram, cgpu));
        }
        m.push((t("Memory", "الذاكرة"), Some(st.ram), format!("{:.1} GB", st.ram_used_gib), None, ram, cram));
        let gap = 24.0 * s;
        let mw = (iw - gap * (m.len() - 1) as f64) / m.len() as f64;
        for (k, (name, v, value, temp, below, c)) in m.iter().enumerate() {
            let mx = at((mw + gap) * k as f64, mw);
            p.text(name, sans, 14.0, 0.0, mx, cy, mw / s, start, rgba(fg, 0.72), false);
            if let Some(t) = temp {
                p.text(&format!("{t:.0}°C"), semi, 14.0, 0.0, mx, cy, mw / s, end, rgba(heat(th, *t, fg), 0.9), true);
            }
            p.text(value, semi, 27.0, 0.0, mx, cy + 20.0 * s, mw / s, start, rgba(*c, 1.0), true);
            let by = cy + 60.0 * s;
            p.fill(&p.rrect(mx, by, mw, 6.0 * s, 3.0 * s), rgba(fg, 0.13));
            let fw = (mw * v.unwrap_or(0.0).clamp(0.0, 1.0)).max(6.0 * s);
            p.fill(&p.rrect(if ar { mx + mw - fw } else { mx }, by, fw, 6.0 * s, 3.0 * s), rgba(*c, 0.98));
            p.text(below, sans, 12.5, 0.0, mx, by + 13.0 * s, mw / s, start, rgba(fg, 0.62), true);
        }
        cy += 104.0 * s;
        // … and the last two minutes of the first two, in their colours
        if h > 620.0 * s {
            let area = [x + pad, cy, iw, 64.0 * s];
            for k in [0.0, 1.0] {
                p.fill(&p.rrect(area[0], area[1] + area[3] * k, area[2], 1.0, 0.0), rgba(fg, 0.10));
            }
            line(p, &d.cpu, 1.0, area, ccpu);
            if st.gpu.is_some() {
                line(p, &d.gpu, 1.0, area, cgpu);
            }
            cy += 82.0 * s;
        }
    }
    // the list: its columns can be clicked to order by them
    let cols: Vec<(procs::Sort, &str, [f64; 3])> = [(procs::Sort::Cpu, t("Processor", "المعالج"), ccpu), (procs::Sort::Gpu, t("Graphics", "الرسوميات"), cgpu), (procs::Sort::Memory, t("Memory", "الذاكرة"), cram)]
        .into_iter()
        .filter(|c| c.0 != procs::Sort::Gpu || gpu_known)
        .collect();
    let (cw, cg) = (92.0 * s, 14.0 * s);
    let names = iw - (cw + cg) * cols.len() as f64;
    let head = |p: &mut Painter, from: f64, width: f64, name: &str, on: bool, align: u8| {
        let label = if on { format!("{name} ↓") } else { name.to_string() };
        p.text(&label, if on { semi } else { sans }, 13.0, 0.0, at(from, width), cy, width / s, align, rgba(fg, if on { 0.98 } else { 0.62 }), false);
    };
    head(p, 0.0, names, t("App", "التطبيق"), sort == procs::Sort::Overall, start);
    hits.push(Hit { rect: [at(0.0, names), cy - 8.0 * s, names, 32.0 * s], item: i.id.clone(), act: Act::Sort(procs::Sort::Overall) });
    for (k, c) in cols.iter().enumerate() {
        let from = names + cg + (cw + cg) * k as f64;
        head(p, from, cw, c.1, sort == c.0, end);
        // (with the gap before it: no dead strip between two columns)
        hits.push(Hit { rect: [at(from - cg, cw + cg), cy - 8.0 * s, cw + cg, 32.0 * s], item: i.id.clone(), act: Act::Sort(c.0) });
    }
    cy += 28.0 * s;
    p.fill(&p.rrect(x + pad, cy, iw, 1.0, 0.0), rgba(fg, 0.12));
    cy += 6.0 * s;
    // (as many rows as fit, the rest of the room shared out among them)
    let room = (y + h - 14.0 * s - cy).max(0.0);
    let n = ((room / (44.0 * s)).floor() as usize).min(40);
    let row = (room / n.max(1) as f64).min(52.0 * s);
    let down = (row - 44.0 * s) / 2.0;
    let total = (st.ram_total_gib * (1u64 << 30) as f64) as u64;
    let e = shown.entry(i.id.clone()).or_default();
    if (e.0 != d.n && lit.held.is_none()) || e.1 != sort || e.2.is_empty() {
        // (another order starts afresh)
        let before = if e.1 == sort { std::mem::take(&mut e.2) } else { vec![] };
        *e = (d.n, sort, procs::order(&list.apps, &before, sort, total).into_iter().map(|a| a.key).collect());
    }
    let by_key: HashMap<&str, &procs::App> = list.apps.iter().map(|a| (a.key.as_str(), a)).collect();
    for (k, a) in e.2.iter().filter_map(|k| by_key.get(k.as_str())).take(n).enumerate() {
        let ry = cy + row * k as f64;
        if !a.procs.is_empty() {
            let act = Act::App(a.key.clone());
            let on = lit.held == Some(a.key.as_str());
            if on || lit.over == Some(&act) {
                p.fill(&p.rrect(x + pad - 10.0 * s, ry + 1.0 * s, iw + 20.0 * s, row - 2.0 * s, 12.0 * s), rgba(fg, if on { 0.13 } else { 0.07 }));
            }
            hits.push(Hit { rect: [x + pad - 10.0 * s, ry, iw + 20.0 * s, row], item: i.id.clone(), act });
        }
        let q = 28.0 * s;
        let ix = at(0.0, q);
        let iy = ry + (row - q) / 2.0;
        match icon(icons, p.w, &a.icon, 32) {
            Some(t) => {
                p.snap.push_rounded_clip(&p.rrect(ix, iy, q, q, 6.0 * s));
                cover(p.snap, &t, [ix, iy, q, q]);
                p.snap.pop();
            }
            None => {
                // no icon of its own: its first letter, always in the same colour
                let hue = a.name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) as f64 / u32::MAX as f64;
                p.fill(&p.rrect(ix, iy, q, q, 8.0 * s), rgba(visual::hsl_to_rgb(hue * 360.0, 0.35, 0.42), 1.0));
                let first: String = a.name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
                p.text(&first, semi, 15.0, 0.0, ix, iy + 4.5 * s, q / s, 1, rgba([1.0; 3], 0.95), false);
            }
        }
        let name = if a.key == procs::SYSTEM { t("Desktop and system", "سطح المكتب والنظام") } else { a.name.as_str() };
        let nw = names - q - 14.0 * s;
        let ry = ry + down;
        let state = if a.paused { t("Paused", "متوقف مؤقتًا") } else if crate::appmenu::closing(&a.key) { t("Closing…", "جارٍ الإغلاق…") } else { "" };
        let up = if state.is_empty() { 11.5 } else { 4.0 };
        p.text(name, sans, 16.0, 0.0, at(q + 14.0 * s, nw), ry + up * s, nw / s, start, rgba(fg, if a.paused { 0.62 } else { 0.96 }), false);
        p.text(state, sans, 12.5, 0.0, at(q + 14.0 * s, nw), ry + 25.0 * s, nw / s, start, rgba(fg, 0.62), false);
        for (j, (which, _, c)) in cols.iter().enumerate() {
            let vx = at(names + cg + (cw + cg) * j as f64, cw);
            let (text, part) = match which {
                procs::Sort::Gpu => (a.gpu.map_or("–".into(), share_text), a.gpu.unwrap_or(0.0) / 100.0),
                procs::Sort::Memory => (memory_text(a.mem), if total > 0 { a.mem as f64 / total as f64 } else { 0.0 }),
                _ => (share_text(a.cpu), a.cpu / 100.0),
            };
            let quiet = part < 0.0005;
            p.text(&text, semi, 14.0, 0.0, vx, ry + 8.0 * s, cw / s, end, rgba(fg, if quiet { 0.5 } else { 0.95 }), true);
            let by = ry + 30.0 * s;
            p.fill(&p.rrect(vx, by, cw, 3.0 * s, 1.5 * s), rgba(fg, 0.10));
            let fw = cw * part.clamp(0.0, 1.0);
            if fw >= 1.0 {
                let fw = fw.max(3.0 * s);
                p.fill(&p.rrect(if ar { vx + cw - fw } else { vx }, by, fw, 3.0 * s, 1.5 * s), rgba(*c, 0.98));
            }
        }
    }
    hits
}

/// The signs on the player's buttons, in a box of side `q` around (cx, cy).
fn sign(p: &Painter, what: &str, playing: bool, cx: f64, cy: f64, q: f64, c: gdk::RGBA) {
    let part = |pts: &[(f64, f64)]| {
        let b = gsk::PathBuilder::new();
        for (n, (a, d)) in pts.iter().enumerate() {
            let (a, d) = ((cx + a * q) as f32, (cy + d * q) as f32);
            if n == 0 { b.move_to(a, d) } else { b.line_to(a, d) }
        }
        b.close();
        p.snap.append_fill(&b.to_path(), gsk::FillRule::Winding, &c);
    };
    let bar = |x: f64, w: f64| p.fill(&p.rrect(cx + x * q, cy - 0.5 * q, w * q, q, 0.08 * q), c);
    match what {
        "Next" => {
            part(&[(-0.5, -0.5), (0.26, 0.0), (-0.5, 0.5)]);
            bar(0.32, 0.18);
        }
        "Previous" => {
            part(&[(0.5, -0.5), (-0.26, 0.0), (0.5, 0.5)]);
            bar(-0.5, 0.18);
        }
        _ if playing => {
            bar(-0.42, 0.28);
            bar(0.14, 0.28);
        }
        _ => part(&[(-0.36, -0.54), (0.54, 0.0), (-0.36, 0.54)]),
    }
}

/// A loudspeaker with as many waves as it is loud (none and a stroke: off), `q` high.
fn speaker(p: &Painter, v: f64, cx: f64, cy: f64, q: f64, c: gdk::RGBA) {
    let at = |a: f64, b: f64| ((cx + a * q) as f32, (cy + b * q) as f32);
    let body = gsk::PathBuilder::new();
    for (n, (a, b)) in [(-0.52, -0.17), (-0.30, -0.17), (-0.02, -0.42), (-0.02, 0.42), (-0.30, 0.17), (-0.52, 0.17)].into_iter().enumerate() {
        let (a, b) = at(a, b);
        if n == 0 { body.move_to(a, b) } else { body.line_to(a, b) }
    }
    body.close();
    let body = body.to_path();
    let stroke = gsk::Stroke::new((0.09 * q) as f32);
    stroke.set_line_cap(gsk::LineCap::Round);
    stroke.set_line_join(gsk::LineJoin::Round);
    p.snap.append_fill(&body, gsk::FillRule::Winding, &c);
    p.snap.append_stroke(&body, &stroke, &c);
    let more = gsk::PathBuilder::new();
    if v <= 0.0 {
        for (a, b) in [((0.20, -0.17), (0.54, 0.17)), ((0.54, -0.17), (0.20, 0.17))] {
            let (a, b) = (at(a.0, a.1), at(b.0, b.1));
            more.move_to(a.0, a.1);
            more.line_to(b.0, b.1);
        }
    } else {
        for (k, r) in [0.20, 0.40].into_iter().enumerate().filter(|(k, _)| *k == 0 || v > 0.5) {
            let (a, m, b) = (at(0.17 + 0.03 * k as f64, -r), at(0.17 + r * 0.95, 0.0), at(0.17 + 0.03 * k as f64, r));
            more.move_to(a.0, a.1);
            more.quad_to(m.0, m.1, b.0, b.1);
        }
    }
    p.snap.append_stroke(&more.to_path(), &stroke, &c);
}

/// What "Top apps" does not show, on a card of its size: what plays (and its buttons), the network,
/// the drives (a press opens one), where the sound goes, and a laptop's battery.
fn glance(p: &mut Painter, i: &Item, th: &Theme, d: &Data, lit: &Lit, [x, y, w, h]: [f64; 4]) -> Vec<Hit> {
    use battery::State;
    p.s *= match i.get("size") {
        "s" => 0.82,
        "l" => 1.25,
        _ => 1.0,
    };
    p.s = p.s.min(w / 470.0).min(h / 330.0);
    let s = p.s;
    let ar = i.arabic();
    let t = |en: &'static str, a: &'static str| if ar { a } else { en };
    let fg = light_if_bare(i, th);
    let [down, up, third] = tones_on(th);
    let sans = "Inter Display, Noto Sans Arabic Medium";
    let semi = "Inter Display, Noto Sans Arabic SemiBold";
    let pad = 28.0 * s;
    let iw = w - 2.0 * pad;
    let at = |from: f64, width: f64| if ar { x + w - pad - from - width } else { x + pad + from };
    let (start, end) = if ar { (2u8, 0u8) } else { (0, 2) };
    let mut hits = vec![];
    // a bar filled from the reading side
    let meter = |p: &Painter, from: f64, y: f64, width: f64, v: f64, c: [f64; 3]| {
        let tall = 6.0 * s;
        p.fill(&p.rrect(at(from, width), y, width, tall, tall / 2.0), rgba(fg, 0.13));
        let fw = (width * v.clamp(0.0, 1.0)).max(tall);
        p.fill(&p.rrect(at(from, fw), y, fw, tall, tall / 2.0), rgba(c, 0.98));
    };
    p.text(t("At a glance", "لمحة سريعة"), semi, 21.0, 0.0, at(0.0, iw), y + 24.0 * s, iw / s, start, rgba(fg, 0.98), false);
    let mut cy = y + 72.0 * s;
    let bottom = y + h - 20.0 * s;
    let (line_h, row_h) = (26.0 * s, 52.0 * s);
    // the parts under the player, as many as there is room for; the network's graph takes the rest
    let battery = d.battery;
    let player_h = 92.0 * s;
    let fixed = player_h + line_h + 72.0 * s + line_h;
    let mut rows = d.disks.len();
    let mut others = 1 + usize::from(battery.is_some());
    let need = |rows: usize, others: usize| fixed + rows as f64 * row_h + if others > 0 { line_h } else { 0.0 } + others as f64 * row_h;
    while cy + need(rows, others) > bottom && others > 0 {
        others -= 1;
    }
    while cy + need(rows, others) > bottom && rows > 1 {
        rows -= 1;
    }
    let graph_h = (bottom - cy - need(rows, others)).min(340.0 * s);
    let part = |p: &Painter, cy: &mut f64| {
        p.fill(&p.rrect(x + pad, *cy + line_h / 2.0 - 1.0, iw, 1.0, 0.0), rgba(fg, 0.12));
        *cy += line_h;
    };

    // ── what plays
    let art = 76.0 * s;
    let now = d.playing.as_ref().filter(|n| !n.title.is_empty() && (n.music || i.get("what") == "all"));
    let ax = at(0.0, art);
    match now {
        None => {
            p.fill(&p.rrect(ax, cy, art, art, 16.0 * s), rgba(fg, 0.07));
            p.text("♪", "Inter Display, Noto Sans Symbols2", 30.0, 0.0, ax, cy + art / 2.0 - 20.0 * s, art / s, 1, rgba(fg, 0.55), false);
            p.text(t("Nothing is playing", "لا شيء قيد التشغيل"), sans, 16.0, 0.0, at(art + 18.0 * s, iw - art - 18.0 * s), cy + art / 2.0 - 11.0 * s, (iw - art) / s - 18.0, start, rgba(fg, 0.66), false);
        }
        Some(n) => {
            let pic = d.art.as_ref().filter(|(k, _)| *k == n.art_url).map(|a| &a.1);
            p.art(pic, ax, cy, art, 16.0 * s, th.accent);
            let q = 40.0 * s;
            let buttons = 3.0 * q + 16.0 * s;
            let from = art + 18.0 * s;
            let tw = iw - from - buttons - 16.0 * s;
            p.text(&n.title, semi, 18.0, 0.0, at(from, tw), cy + 4.0 * s, tw / s, start, rgba(fg, 0.98), false);
            p.text(&n.artist, sans, 14.0, 0.0, at(from, tw), cy + 30.0 * s, tw / s, start, rgba(fg, 0.68), false);
            // (a player's signs point the same way in every language)
            let bx = if ar { x + pad } else { x + w - pad - buttons };
            for (k, what) in ["Previous", "PlayPause", "Next"].into_iter().enumerate() {
                let (qx, qy) = (bx + (q + 8.0 * s) * k as f64, cy + 2.0 * s);
                let act = Act::Player(what);
                let main = what == "PlayPause";
                let a = if main { 0.92 } else { 0.08 } + if lit.over == Some(&act) { 0.08 } else { 0.0 };
                p.fill(&p.rrect(qx, qy, q, q, q / 2.0), rgba(if main { th.accent } else { fg }, a));
                let dark = th.accent.iter().sum::<f64>() > 1.5;
                let c = if !main { rgba(fg, 0.92) } else if dark { rgba([0.07; 3], 1.0) } else { rgba([1.0; 3], 1.0) };
                sign(p, what, n.playing, qx + q / 2.0, qy + q / 2.0, 13.0 * s, c);
                hits.push(Hit { rect: [qx, qy, q, q], item: i.id.clone(), act });
            }
            if n.length_us > 0 {
                let pos = if n.playing && n.position_us > 0 { n.position_us + (glib::monotonic_time() - d.playing_at).max(0) } else { n.position_us }.min(n.length_us);
                let tw = 48.0 * s;
                let by = cy + art - 10.0 * s;
                meter(p, from + tw, by, iw - from - 2.0 * tw, pos as f64 / n.length_us as f64, th.accent);
                p.text(&card::mmss(pos), sans, 12.5, 0.0, at(from, tw), by - 5.5 * s, tw / s, start, rgba(fg, 0.66), true);
                p.text(&card::mmss(n.length_us), sans, 12.5, 0.0, at(iw - tw, tw), by - 5.5 * s, tw / s, end, rgba(fg, 0.66), true);
            }
        }
    }
    cy += player_h;
    part(p, &mut cy);

    // ── the network
    let kind = match d.net.kind.as_str() {
        "" => t("Offline", "غير متصل"),
        "Ethernet" => t("Ethernet", "سلكي"),
        _ => "Wi-Fi",
    };
    p.text(t("Network", "الشبكة"), sans, 14.0, 0.0, at(0.0, iw), cy, iw / s, start, rgba(fg, 0.72), false);
    p.text(if d.n > 0 { kind } else { "" }, sans, 14.0, 0.0, at(0.0, iw), cy, iw / s, end, rgba(fg, 0.72), false);
    let half = (iw - 24.0 * s) / 2.0;
    for (k, (name, v, c)) in [(t("Download", "تنزيل"), d.net.down, down), (t("Upload", "رفع"), d.net.up, up)].into_iter().enumerate() {
        let from = (half + 24.0 * s) * k as f64;
        let value = 128.0 * s;
        p.text(&sysstat::rate_text(v), semi, 24.0, 0.0, at(from, value), cy + 24.0 * s, value / s, start, rgba(c, 1.0), true);
        p.text(name, sans, 13.0, 0.0, at(from + value, half - value), cy + 33.0 * s, (half - value) / s, start, rgba(fg, 0.62), false);
    }
    cy += 66.0 * s;
    if graph_h > 34.0 * s {
        let area = [x + pad, cy, iw, graph_h - 6.0 * s];
        for k in [0.0, 1.0] {
            p.fill(&p.rrect(area[0], area[1] + area[3] * k, area[2], 1.0, 0.0), rgba(fg, 0.10));
        }
        // (at least 100 KB/s high, or noise fills it)
        let max = d.down.iter().chain(&d.up).cloned().fold(1e5, f64::max) * 1.1;
        line(p, &d.down, max, area, down);
        line(p, &d.up, max, area, up);
    }
    cy += graph_h.max(0.0) + 6.0 * s;
    part(p, &mut cy);

    // ── the drives
    for x_ in d.disks.iter().take(rows) {
        let act = Act::Open(x_.path.clone());
        let r = [x + pad - 10.0 * s, cy, iw + 20.0 * s, row_h];
        if lit.over == Some(&act) {
            p.fill(&p.rrect(r[0], r[1], r[2], r[3], 12.0 * s), rgba(fg, 0.07));
        }
        hits.push(Hit { rect: r, item: i.id.clone(), act });
        let name = match x_.name.as_str() {
            "System" => t("System", "النظام"),
            "Home" => t("Home", "المنزل"),
            n => n,
        };
        let v = if x_.total > 0 { x_.used as f64 / x_.total as f64 } else { 0.0 };
        let free = sysstat::size_text(x_.total.saturating_sub(x_.used));
        let all = sysstat::size_text(x_.total);
        let free = if ar { format!("المتاح \u{2066}{free}\u{2069} من \u{2066}{all}\u{2069}") } else { format!("{free} free of {all}") };
        p.text(name, sans, 16.0, 0.0, at(0.0, iw * 0.45), cy + 8.0 * s, iw * 0.45 / s, start, rgba(fg, 0.96), false);
        p.text(&free, sans, 14.0, 0.0, at(iw * 0.45, iw * 0.55), cy + 10.0 * s, iw * 0.55 / s, end, rgba(fg, 0.72), true);
        meter(p, 0.0, cy + 36.0 * s, iw, v, if v > 0.9 { th.tone(HOT) } else { third });
        cy += row_h;
    }
    if others == 0 {
        return hits;
    }
    part(p, &mut cy);

    // ── the sound, and the battery
    let (name, value, v) = match &d.sound {
        Some(o) => {
            let link = match o.link.as_str() {
                "Built-in" => t("Built-in", "مدمج"),
                l => l,
            };
            let name = if link.is_empty() { o.name.clone() } else { format!("{}  ·  {link}", o.name) };
            (name, if o.muted { t("Muted", "مكتوم").to_string() } else { format!("{:.0}%", o.volume * 100.0) }, if o.muted { 0.0 } else { o.volume })
        }
        None => (t("No sound output", "لا يوجد مخرج صوت").to_string(), String::new(), 0.0),
    };
    let row = |p: &mut Painter, cy: f64, name: &str, value: &str, v: f64, c: [f64; 3]| {
        p.text(name, sans, 16.0, 0.0, at(0.0, iw * 0.6), cy + 8.0 * s, iw * 0.6 / s, start, rgba(fg, 0.96), false);
        p.text(value, sans, 14.0, 0.0, at(iw * 0.6, iw * 0.4), cy + 10.0 * s, iw * 0.4 / s, end, rgba(fg, 0.72), true);
        meter(p, 0.0, cy + 36.0 * s, iw, v, c);
    };
    if let Some(o) = &d.sound {
        // the loudspeaker turns it off and on; the bar is pressed, dragged, or turned with the wheel
        let q = 38.0 * s;
        let (qx, qy) = (at(0.0, q), cy + 8.0 * s);
        let on = lit.over == Some(&Act::Mute);
        p.fill(&p.rrect(qx, qy, q, q, q / 2.0), rgba(fg, if on { 0.18 } else { 0.08 }));
        speaker(p, if o.muted { 0.0 } else { o.volume }, qx + q / 2.0, qy + q / 2.0, 17.0 * s, rgba(fg, if o.muted { 0.62 } else { 0.92 }));
        hits.push(Hit { rect: [qx, qy, q, q], item: i.id.clone(), act: Act::Mute });
        let from = q + 16.0 * s;
        let bw = iw - from;
        p.text(&name, sans, 16.0, 0.0, at(from, bw - 80.0 * s), cy + 6.0 * s, bw / s - 80.0, start, rgba(fg, 0.96), false);
        p.text(&value, sans, 14.0, 0.0, at(iw - 76.0 * s, 76.0 * s), cy + 8.0 * s, 76.0, end, rgba(fg, 0.80), true);
        let act = Act::Volume { from: at(from, bw), width: bw, rtl: ar };
        let on = lit.over == Some(&act);
        let by = cy + 36.0 * s;
        meter(p, from, by, bw, v, th.accent);
        // (a knob says that it can be moved)
        let k = if on { 9.0 } else { 7.0 } * s;
        let far = (bw * v.clamp(0.0, 1.0)).clamp(k, (bw - k).max(k));
        let kx = at(from + far - k, 2.0 * k);
        p.fill(&p.rrect(kx, by + 3.0 * s - k, 2.0 * k, 2.0 * k, k), rgba(if o.muted { fg } else { th.accent }, 1.0));
        hits.push(Hit { rect: [at(from, bw) - 8.0 * s, cy + 24.0 * s, bw + 16.0 * s, 30.0 * s], item: i.id.clone(), act });
    } else {
        row(p, cy, &name, &value, v, th.accent);
    }
    cy += row_h;
    if let Some(b) = battery.filter(|_| others > 1) {
        let words = match (b.state, b.left) {
            (State::Discharging, Some(l)) => if ar { format!("بقي نحو {}", hours_text(l, true)) } else { format!("about {} left", hours_text(l, false)) },
            (State::Charging, _) => t("charging", "قيد الشحن").into(),
            (State::Discharging, None) => String::new(),
            _ => t("plugged in", "موصولة بالكهرباء").into(),
        };
        let value = if words.is_empty() { format!("{:.0}%", b.level * 100.0) } else { format!("{:.0}%  ·  {words}", b.level * 100.0) };
        let c = if b.level <= 0.15 && b.state == State::Discharging { th.tone(HOT) } else { up };
        row(p, cy, t("Battery", "البطارية"), &value, b.level, c);
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every widget on every background, in both themes and languages, at its size and at its smallest,
    /// in every way it can be shown: it draws something, and all of it in its box.
    #[test]
    #[ignore = "needs a display that is not one's own desktop"]
    fn everything_stays_in_its_box() {
        std::env::set_var("ANDALUS_VISUAL_DEMO", "1");
        gtk::init().unwrap();
        let w = gtk::Label::new(None);
        let (data, now) = (crate::feed::demo(), glib::DateTime::from_utc(2026, 9, 30, 20, 48, 0.0).unwrap());
        let f = Frame { widget: w.upcast_ref(), data: &data, now: &now, unit: 1.0, screen: [0.0, 0.0, 2560.0, 1440.0], wall: None, real: false };
        let themes = [([0.11, 0.125, 0.13], [0.95; 3]), ([0.945, 0.957, 0.961], [0.12; 3])].map(|(surface, fg)| Theme { surface, fg, accent: [0.4, 0.6, 0.6], ink: None, ground: None });
        let (mut drawn, mut out) = (0, vec![]);
        for th in themes {
            let mut scene = Scene { theme: Some(th), ..Scene::default() };
            for d in DEFS.iter().filter(|d| !["wave", "glass"].contains(&d.id)) {
                let mut ways: Vec<(&str, &str)> = vec![("", "")];
                for o in d.all().filter(|o| ["style", "what", "show", "era", "size", "weight", "digits", "shape", "names", "icons"].contains(&o.key)) {
                    if let Input::Pick(of) = o.input {
                        ways.extend(of.iter().skip(1).map(|v| (o.key, v.0)));
                    }
                }
                for (key, v) in ways {
                    for lang in ["en", "ar"] {
                        for card in crate::look::CARDS.iter().map(|c| c.0).chain(["#7FD0E0"]) {
                            for small in [false, true] {
                                let mut i = d.item("w".into(), 1280.0, 720.0);
                                // (no shadow of the card, the picture or the words: those may lie outside)
                                for (k, v) in [("card", card), ("lang", lang), ("edge", "no"), ("shade", "no"), (key, v)] {
                                    if d.all().any(|o| o.key == k) {
                                        i.settings.insert(k.into(), v.into());
                                    }
                                }
                                let (mw, mh) = i.shape().unwrap_or(d.size);
                                let k = if small { (d.min.0 / mw).max(d.min.1 / mh) } else { 1.0 };
                                (i.w, i.h) = if small && i.shape().is_none() { d.min } else { (mw * k, mh * k) };
                                let r = [100.0, 100.0, i.w, i.h];
                                let snap = gtk::Snapshot::new();
                                scene.draw(&snap, &f, &i, r);
                                let what = format!("{} {key}={v} {lang} {card} {}", d.id, if small { "small" } else { "usual" });
                                let n = snap.to_node().unwrap_or_else(|| panic!("{what}: nothing is drawn"));
                                drawn += 1;
                                let b = n.bounds();
                                let over = (100.0 - b.x()).max(100.0 - b.y()).max(b.x() + b.width() - 100.0 - i.w as f32).max(b.y() + b.height() - 100.0 - i.h as f32);
                                // (the blank rim that a font has around its letters)
                                // (… and a flourish of the written ones)
                                let rim = if v == "hand" || d.id == "music" { 0.09 } else { 0.05 };
                                if over > 3.0 + i.h.min(i.w) as f32 * rim {
                                    out.push(format!("{what}: {over:.0} of {:.0}x{:.0}", i.w, i.h));
                                }
                            }
                        }
                    }
                }
            }
        }
        eprintln!("{drawn} drawn, {} over their edge", out.len());
        out.dedup_by_key(|o| o.split(' ').take(3).collect::<Vec<_>>().join(" "));
        assert!(out.is_empty(), "{}", out.join("\n"));
    }

    #[test]
    fn the_table_is_whole() {
        let mut ids: Vec<&str> = DEFS.iter().map(|d| d.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), DEFS.len());
        for d in DEFS {
            assert!(d.min.0 <= d.size.0 && d.min.1 <= d.size.1, "{}", d.id);
            let arabic = |s: &str| s.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c));
            assert!(arabic(d.ar), "{}", d.id);
            for o in d.opts {
                assert!(arabic(o.ar), "{} {}", d.id, o.key);
                if let Input::Pick(l) = o.input {
                    assert!(l.len() > 1 && l.iter().all(|c| !c.1.is_empty() && !c.2.is_empty()), "{} {}", d.id, o.key);
                }
            }
            for o in d.opts {
                if let Input::City(id, _) = o.input {
                    assert!(cities::find(id).is_some());
                }
            }
            let i = d.item("x".into(), 0.0, 0.0);
            assert_eq!(def(&i.kind).unwrap().id, d.id);
            for o in d.opts {
                if let Input::Pick(l) = o.input {
                    assert_eq!(i.get(o.key), l[0].0);
                }
            }
        }
        assert!(def("clock").is_none(), "Noctalia's own clock is not ours");
    }

    #[test]
    fn only_what_is_shown_is_asked_for() {
        let mut i = def("andalus:gauge").unwrap().item("g".into(), 0.0, 0.0);
        assert_eq!(i.needs(), [Need::Stats]);
        i.settings.insert("stat".into(), "vram".into());
        assert_eq!(i.needs(), [Need::Stats, Need::Gpu]);
        i.settings.insert("stat".into(), "disk".into());
        assert_eq!(i.needs(), [Need::Stats, Need::Disks]);
    }

    #[test]
    fn dates() {
        let d = glib::DateTime::from_local(2026, 12, 27, 9, 5, 0.0).unwrap();
        assert_eq!(date_text("long", false, &d), "Sunday, 27 December 2026");
        assert_eq!(date_text("short", true, &d), "الأحد، 27 ديسمبر");
        assert_eq!(date_text("number", true, &d), "27/12/2026");
        assert_eq!([days_text(1, true), days_text(2, true), days_text(5, true), days_text(11, true), days_text(100, true), days_text(105, true)], ["يوم", "يومان", "أيام", "يومًا", "يوم", "أيام"]);
        assert!(parse_day("2027-02-29").is_none() && parse_day("2028-02-29").is_some() && parse_day("x").is_none() && parse_day("2027-13-01").is_none());
        // December 2026 starts on a Tuesday; six weeks in every month
        let g = month_days(2026, 12, 7);
        assert_eq!((g.len(), g[0], g[2], g[41]), (42, (11, 29), (12, 1), (1, 9)));
        assert_eq!(month_days(2026, 12, 1)[1], (12, 1));
        assert_eq!(month_days(2027, 2, 1).iter().filter(|d| d.0 == 2).count(), 28);
        assert_eq!([months_on(2026, 12, 1), months_on(2026, 1, -1), months_on(2026, 12, -24), months_on(2026, 5, 0)], [(2027, 1), (2025, 12), (2024, 12), (2026, 5)]);
    }

    #[test]
    fn a_place_on_the_bar_is_a_volume() {
        let bar = |rtl| Act::Volume { from: 100.0, width: 200.0, rtl };
        assert_eq!([bar(false).volume_at(150.0), bar(true).volume_at(150.0), bar(false).volume_at(0.0), bar(false).volume_at(900.0)], [Some(0.25), Some(0.75), Some(0.0), Some(1.0)]);
        assert_eq!(Act::Mute.volume_at(1.0), None);
    }

    #[test]
    fn hours() {
        assert_eq!([apart_text(0, false), apart_text(330, false), apart_text(-480, false)], ["same time", "+5:30 h", "−8 h"]);
        assert_eq!([hours_text(30, false), hours_text(11_400, false), hours_text(7190, true)], ["5 min", "3 h 10 min", "2 س"]);
    }

    #[test]
    fn colours_can_be_told_apart() {
        for accent in [[0.7, 0.6, 0.58], [0.2, 0.5, 0.9], [0.5, 0.5, 0.5], [0.95, 0.8, 0.1]] {
            let t = tones(accent);
            for (a, b) in [(0, 1), (1, 2), (0, 2)] {
                let far: f64 = (0..3).map(|k| (t[a][k] - t[b][k]).powi(2)).sum::<f64>().sqrt();
                assert!(far > 0.25, "{accent:?}: {far}");
            }
        }
    }
}
