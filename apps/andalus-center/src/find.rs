//! Search over everything (Ctrl+K): pages, settings, tweaks, looks, fixes, tests and apps. It is
//! typed in Arabic or in English, whatever the window's language is; what is found is always shown in
//! the window's own, under the name of the place it is in. A result says what it does: it opens its
//! place, or KDE's settings; a setting that works at once has its switch right here. With nothing
//! typed: the other parts of the open place, and what was opened last.
use crate::glyph::Glyph;
use crate::kdepages;
use crate::i18n::{lang, pair, tr, trf, try_tr};
use crate::pages::{machine, trouble, ttests, tweaks};
use crate::rail;
use crate::studio::Studio;
use crate::widgets;
use adw::prelude::*;
use andalus_core::l10n::Lang;
use andalus_core::shape::Part;
use andalus_core::symptom::{Matcher, Symptoms};
use andalus_core::trouble::Manifest;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

/// So many of one place, when several places have something; and when it is one or two.
const EACH: usize = 6;
const ALONE: usize = 16;
/// The pictures' square.
const PIC: i32 = 24;

/// Words for the same thing: who types one of them also means the others.
const SAME: &[&str] = &[
    "screen display monitor شاشة شاشات عرض سكرين مونيتور",
    "sound audio volume speaker speakers صوت سماعة سماعات ساوند سبيكر",
    "microphone mic ميكروفون لاقط مايك",
    "network internet wifi connection شبكة إنترنت نت واي فاي وايفاي اتصال نتورك",
    "bluetooth بلوتوث",
    "keyboard keys layout كيبورد لوحة مفاتيح",
    "shortcut shortcuts hotkey اختصار اختصارات شورتكت",
    "mouse pointer cursor ماوس فأرة مؤشر كيرسر",
    "scroll scrolling wheel تمرير سكرول سكرولنج عجلة بكرة",
    "reverse reversed invert inverted natural عكس معكوس قلب مقلوب",
    "controller gamepad joystick يدة يدات ذراع كنترولر",
    "font fonts text خط خطوط فونت",
    "icon icons أيقونة أيقونات ايكون",
    "color colour colors colours palette لون ألوان",
    "theme style look appearance ثيم سمة نمط مظهر ستايل",
    "wallpaper background خلفية ولبيبر",
    "dark night داكن ليلي غامق",
    "light day فاتح نهاري",
    "transparency translucency opacity blur glass شفافية تمويه زجاج بلور",
    "animation effect effects حركة تأثير تأثيرات انيميشن",
    "window windows نافذة نوافذ",
    "button buttons زر أزرار",
    "taskbar panel dock شريط لوحة",
    "terminal console shell طرفية",
    "remote ريموت بعيد",
    "desktop ديسكتوب",
    "login lock password signin دخول قفل كلمة",
    "boot startup start grub إقلاع بدء تشغيل بوت",
    "sleep suspend wake hibernate سكون نوم استيقاظ إسبات",
    "update updates upgrade تحديث تحديثات ابديت احدث يحدث",
    "remove delete uninstall حذف احذف امسح مسح ازيل ازالة",
    "install add تثبيت اثبت تنصيب انصب تنزيل انزل",
    "close kill end quit frozen hang اغلق اقفل اسكر اغلاق معلق يعلق تجمد",
    "change switch غير اغير تغيير ابدل تبديل",
    "connect pair اوصل وصل توصيل اشبك ربط اربط",
    "package packages حزمة حزم",
    "app apps program software تطبيق تطبيقات برنامج برامج",
    "browser web متصفح ويب براوزر",
    "game games gaming لعبة ألعاب جيمز قيمز جيمنج",
    "performance speed fast slow أداء سرعة بطء بطيء بيرفورمانس",
    "power energy battery طاقة بطارية شحن باور",
    "temperature heat hot cooling حرارة سخونة تبريد",
    "fan fans مروحة مراوح فان",
    "processor cpu معالج",
    "graphics gpu card رسوميات كرت بطاقة",
    "memory ram swap ذاكرة رام",
    "temporary temp tmp junk leftover leftovers مؤقتة مؤقت تيمب قمامة بقايا",
    "clean cleanup leftovers تنظيف بقايا",
    "disk storage drive ssd space قرص تخزين مساحة",
    "driver drivers تعريف تعريفات درايفر درايفرات",
    "printer print طابعة طباعة",
    "camera webcam كاميرا",
    "file files folder ملف ملفات مجلد",
    "backup snapshot restore نسخة لقطة استعادة احتياطي",
    "undo history revert تراجع سجل",
    "security firewall privacy أمان حماية جدار خصوصية",
    "language arabic english لغة عربية إنجليزية",
    "clock time date ساعة وقت تاريخ",
    "video movie player فيديو أفلام مشغل",
    "music موسيقى أغاني",
    "photo picture image صورة صور",
    "problem fix repair error مشكلة خلل عطل إصلاح أعطال",
    "test check اختبار فحص",
    "settings preferences options إعدادات خيارات ضبط سيتنجز",
    "tweak tweaks optimize improve تحسين تحسينات",
    "hdr",
    "refresh hertz hz fps تردد إطارات",
    "stutter lag latency تقطيع تأخير تعليق استجابة",
];

/// Words of a question that say nothing of what is looked for ("how do I", "وين").
const ASKED: &str = "how do does did i can could where is are was the a an my me to in on of for what which why when it its this that there please want need find get \
    كيف كيفية اين وين فين ازاي شلون شو ايش وش هل ما ماذا ليش ليه لماذا متى من في على الى إلى عن هذا هذه انا يا لو سمحت ممكن اريد ابي ابيها ابيه ابغى ابغاها ابغاه بدي عايز عاوز اقدر استطيع يمكن عندي لي هناك القى الاقي اجد اشوف ارى مكان اعرف مثل كان";
/// What one wants to do with it: it helps the order, and is never a reason to find nothing.
const DOING: &str = "remove delete uninstall install add close kill end quit change switch connect open start run turn set make use enable disable stop show see update work works working \
    حذف احذف امسح مسح ازيل اثبت انصب انزل اغلق اقفل اسكر غير اغير ابدل اوصل وصل اشبك اربط افتح فتح يفتح تفتح اسمح سماح allow permit اشغل شغل يشتغل تشتغل يعمل تعمل اعمل اسوي سوي اضبط اخلي خلي اوقف وقف امنع احدث يحدث ارجع رجع اظهر استخدم استعمل ادخل اروح لا مش مو ما";

/// Verbs people say in their own way, by their stem: the word that stands for them in the lists above.
const STEMS: &[(&str, &str)] = &[
    ("احذف", "حذف مسح شيل شال زيل زال نحي حيد محي محا"),
    ("اثبت", "ثبت نصب"),
    ("انزل", "نزل حمل"),
    ("اغلق", "غلق قفل سكر"),
    ("اغير", "غير بدل"),
    ("اوصل", "وصل شبك ربط"),
    ("افتح", "فتح حل"),
    ("اشغل", "شغل"),
    ("اوقف", "وقف طفي طفا"),
    ("اسمح", "سمح"),
    ("عكس", "عكس قلب"),
];
const BEFORE: [&str; 13] = ["", "ا", "ن", "ت", "ي", "ب", "با", "بن", "بت", "بي", "كن", "كي", "كت"];
const BEHIND: [&str; 8] = ["", "ه", "ها", "هم", "و", "وا", "ي", "ت"];

/// "نشيلها", "بيمسح", "انحي" → the word the lists know.
fn verb(w: &str) -> Option<&'static str> {
    BEFORE.iter().filter_map(|b| w.strip_prefix(b)).find_map(|r| {
        STEMS.iter().find(|(_, l)| l.split_whitespace().any(|s| r.strip_prefix(s).is_some_and(|e| BEHIND.contains(&e)))).map(|(v, _)| *v)
    })
}

/// The PC itself: "update the device" is about updating.
const THE_PC: &str = "pc computer laptop device machine system windows جهاز جهازي كمبيوتر كمبيوتري لابتوب لابتوبي حاسوب حاسوبي حاسب بيسي نظام";
/// What stands behind these is what it is about: "it is loud because of the fan".
const BECAUSE: &[&str] = &["because of", "due to", "thanks to", "بسبب"];
/// Words that together mean something else than each alone (a word of each list): what is looked for
/// then. The order of the words does not matter.
const TOGETHER: &[(&str, &str, &str)] = &[
    // (it is about sleep, not about the picture)
    ("screen display monitor شاشه شاشتي سكرين", "off timeout dark black تطفي تنطفي ينطفي يطفي تطفا انطفاء اطفاء تقفل تسكر تسود", "sleep"),
    // (where they come from, not what is there already)
    ("get download obtain انزل تنزيل تحميل اجيب نجيب جيب تجيب يجيب احصل", "app apps program programs software تطبيق تطبيقات برنامج برامج", "store"),
    ("eye eyes عين عيني عيون عيوني", "screen night light dark hurt hurts hurting tired strain شاشه ليل ضوء اضاءه تعب تتعب توجع توجعني تعور تعورني تولمني", "night eye"),
];
/// What a program opens: with a verb of opening and a program (or "another") it is about which one does.
const OPENS: &str = "open opens opened opening افتح فتح يفتح تفتح ينفتح تنفتح";
const KINDS: &str = "video videos movie movies photo photos picture pictures image images pdf pdfs link links music song songs mp3 mp4 mkv \
    فيديو فيديوهات فيديوات صور صوره موسيقي اغاني روابط رابط لينك لينكات افلام فلم فيلم بيدياف";
/// Where a file comes from is not what is looked for.
const FROM: &str = "from من";
const SITE: &str = "web webpage website websites site page internet online net browser google موقع مواقع صفحه نت انترنت ويب متصفح جوجل";

/// The small picture at a result's side.
#[derive(Debug, Clone)]
enum Sign {
    /// the place's own
    Place,
    Glyph(&'static str),
    Icon(String),
    /// an app's icon, by its id
    App(String),
}

#[derive(Debug, Clone)]
struct Hit {
    sign: Sign,
    /// shown, in the window's language
    title: String,
    /// its names in both languages
    names: String,
    /// more about where it is, shown behind the title
    kind: String,
    /// further words it is found by (descriptions, what it belongs to), in both languages
    words: String,
    page: String,
    /// where on that page
    at: Option<String>,
}

impl Hit {
    /// The place in the rail it is shown under.
    fn place(&self) -> &str {
        let at = self.at.as_deref().map(|a| a.split_once(ROW).map_or(a, |(p, _)| p)).filter(|a| !a.is_empty());
        crate::order::find(&self.page, at, None).map_or_else(|| rail::place_of(&self.page), |(p, _)| p.id)
    }
}

/// Lower case; Arabic letters that people type either way made one; no vowel marks.
pub fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => Some('ا'),
            'ى' => Some('ي'),
            'ة' => Some('ه'),
            'ؤ' => Some('و'),
            'ئ' => Some('ي'),
            '\u{064B}'..='\u{0652}' | '\u{0640}' | '\u{0670}' => None,
            '\u{200E}' | '\u{200F}' | '\u{2066}'..='\u{2069}' => None,
            c => Some(c),
        })
        .collect()
}

/// A word without the article.
fn bare(w: &str) -> &str {
    w.strip_prefix("ال").filter(|r| r.chars().count() > 2).unwrap_or(w)
}

/// What a word can be without what Arabic writes together with it: بالجدار, للطابعة, وشاشة, كالصوت.
/// Only a guess (بالون, وقت): it counts beside the word itself.
fn without(w: &str) -> impl Iterator<Item = &str> {
    let long = |r: &&str| r.chars().count() > 1;
    let more = ["وبال", "ولل", "فلل", "وال", "فال", "بال", "كال", "عال", "لل"].iter().find_map(|p| w.strip_prefix(p).filter(long));
    more.into_iter().chain(["و", "ف", "ب", "ل", "ك"].iter().find_map(|p| w.strip_prefix(p).filter(long)).map(bare))
}

/// "scrolling", "videos" → what the word is without its ending.
fn ending(w: &str) -> Option<&str> {
    ["ing", "es", "s", "ed"].iter().filter(|_| w.is_ascii()).find_map(|e| w.strip_suffix(e).filter(|r| r.len() > 3))
}

/// What a guess costs: it has to be there as a whole word.
const WHOLE: u32 = 2;

/// A typed word and what else it can mean, each with what that costs.
fn meant(x: &str) -> Vec<(String, u32)> {
    let x = bare(x.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '#')));
    let mut v = vec![(x.to_string(), 0)];
    let long = x.chars().count();
    // شاشه also finds شاشات
    if let Some(stem) = x.strip_suffix('ه').filter(|_| long > 3) {
        v.push((stem.to_string(), 1));
    }
    let other: Vec<&str> = without(x).chain(ending(x)).collect();
    v.extend(other.iter().map(|o| (o.to_string(), WHOLE)));
    for l in SAME {
        let words: Vec<String> = plain(l).split_whitespace().map(|w| bare(w).to_string()).collect();
        if words.iter().any(|w| *w == x || long > 2 && w.starts_with(x) || other.contains(&w.as_str())) {
            v.extend(words.into_iter().filter(|w| w != x).map(|w| (w, 3)));
        }
    }
    v
}

/// The typed text, ready to be compared. The same for every field of the app.
pub struct Query {
    text: String,
    /// what is looked for, and how much is missing without it
    words: Vec<(usize, Vec<(String, u32)>)>,
    /// what is to be done with it
    doing: Vec<Vec<(String, u32)>>,
}

/// How well something fits: the words that were not found, then a cost (both: less is better).
pub type Fit = (usize, u32);

impl Query {
    pub fn new(q: &str) -> Query {
        let text = plain(q).trim().to_string();
        let one = |l: &str, w: &str| plain(l).split_whitespace().any(|x| x == bare(w) || x == w || x.chars().count() > 2 && without(w).any(|o| o == x));
        let clean = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
        let known = |w: &str| [ASKED, DOING, THE_PC].iter().any(|l| one(l, w)) || SAME.iter().any(|l| one(l, w)) || TOGETHER.iter().any(|(a, b, _)| one(a, w) || one(b, w));
        let text: String = text.split_whitespace().map(|w| { let c = clean(w); verb(&c).filter(|_| !known(&c)).unwrap_or(w) }).collect::<Vec<_>>().join(" ");
        let split = |t| -> Vec<&str> { str::split_whitespace(t).filter(|w| w.chars().any(char::is_alphanumeric)).collect() };
        // (before "because of": only what one notices of it)
        let (seen, text_now) = BECAUSE.iter().filter_map(|b| text.split_once(&format!("{} ", plain(b)))).find(|(_, r)| !split(r).is_empty()).unwrap_or(("", &text));
        let mut all = split(text_now);
        let mut means: Vec<(usize, &str)> = vec![];
        if let Some(i) = (0..all.len()).find(|i| one(FROM, &clean(all[*i])) && all[i + 1..].iter().take(3).any(|w| one(SITE, &clean(w))) && *i > 0) {
            let n = all[i + 1..].iter().take(4).rposition(|w| one(SITE, &clean(w))).map_or(0, |n| n + 1);
            // (alone it is about the page itself)
            if all[..i].iter().chain(&all[i + 1 + n..]).any(|w| !one(ASKED, &clean(w))) {
                all.drain(i..=i + n);
                means.push((1, "download"));
            }
        }
        for (a, b, m) in TOGETHER {
            // (one gets rid of what is there)
            let rid = *m == "store" && all.iter().any(|w| clean(w) == "rid");
            if !rid && all.iter().any(|w| one(a, &clean(w))) && all.iter().any(|w| one(b, &clean(w))) {
                all.retain(|w| !one(a, &clean(w)) && !one(b, &clean(w)));
                // (that is what it is about, whatever else was said)
                means.extend(m.split_whitespace().map(|m| (2, m)));
            }
        }
        let says = |l: &str, all: &[&str]| all.iter().any(|w| one(l, &clean(w)));
        let named = all.iter().filter(|w| ![ASKED, DOING, THE_PC, OPENS, KINDS].iter().any(|l| one(l, &clean(w)))).count();
        let opens = named > 0 && says(OPENS, &all) && says(KINDS, &all);
        if opens {
            all.retain(|w| !one(KINDS, &clean(w)));
        }
        let (asked, rest): (Vec<&str>, Vec<&str>) = all.into_iter().partition(|w| one(ASKED, &clean(w)));
        let (it, rest): (Vec<&str>, Vec<&str>) = rest.into_iter().partition(|w| one(THE_PC, &clean(w)));
        let (mut doing, mut words): (Vec<&str>, Vec<&str>) = rest.into_iter().partition(|w| one(DOING, &clean(w)));
        // (nothing else was typed: then that is what is looked for)
        if words.is_empty() && means.is_empty() {
            words = std::mem::take(&mut doing);
        }
        if words.is_empty() && means.is_empty() {
            words = it;
        } else {
            doing.extend(it);
        }
        if words.is_empty() && means.is_empty() {
            words = asked;
        }
        let meant = |v: Vec<&str>| v.into_iter().map(meant).collect::<Vec<_>>();
        // (what stands before "because of" counts when the rest is nowhere)
        let seen: Vec<&str> = split(seen).into_iter().filter(|w| ![ASKED, DOING, THE_PC].iter().any(|l| one(l, &clean(w)))).collect();
        let much = if seen.is_empty() { 1 } else { 2 };
        let default = opens.then(|| (much * 2, vec![("default".to_string(), 0)]));
        let means = means.into_iter().map(|(n, m)| {
            let mut v = meant(vec![m]).remove(0);
            // (this app's own shop, by its name)
            if m == "store" {
                v.push(("get apps".into(), 0));
            }
            (much * n, v)
        });
        let words = meant(words).into_iter().map(|w| (much, w)).chain(default).chain(means).chain(meant(seen).into_iter().map(|w| (1, w))).collect();
        Query { words, doing: meant(doing), text }
    }

    /// How well something with these names and further words fits; None = nothing of what is looked
    /// for is there.
    pub fn score(&self, names: &str, words: &str) -> Option<Fit> {
        if self.words.is_empty() {
            return None;
        }
        let (names, w) = (plain(names), plain(words));
        let q = &self.text;
        let starts = |hay: &str, x: &str| hay.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(x) || p.strip_prefix("ال").is_some_and(|p| p.starts_with(x)));
        let whole = |hay: &str, x: &str| hay.split(|c: char| !c.is_alphanumeric()).any(|p| p == x || p.strip_prefix("ال") == Some(x));
        let one = |x: &str, cost: u32| {
            let meant = cost > 1;
            if cost == WHOLE {
                return if whole(&names, x) { Some(0) } else { whole(&w, x).then_some(8) };
            }
            // (a short word that was not typed itself has to be there whole: "fast", not "fastfetch")
            if meant && x.is_ascii() && x.len() < 5 {
                return if whole(&names, x) { Some(0) } else if whole(&w, x) { Some(8) } else { None };
            }
            let long = x.chars().count() > 2;
            if starts(&names, x) {
                Some(0)
            } else if long && names.contains(x) {
                Some(4)
            } else if whole(&w, x) {
                Some(7)
            } else if starts(&w, x) {
                Some(8)
            } else if long && w.contains(x) {
                Some(16)
            } else {
                None
            }
        };
        let mut sum = names.lines().map(|t| if t.trim() == q { 0 } else if t.trim().starts_with(q.as_str()) { 1 } else { 2 }).min().unwrap_or(2);
        let cost = |x: &[(String, u32)]| x.iter().filter_map(|(x, cost)| one(x, *cost).map(|s| s + cost)).min();
        let mut missing = 0;
        for (much, x) in &self.words {
            match cost(x) {
                Some(c) => sum += c,
                None => missing += much,
            }
        }
        if missing == self.words.iter().map(|w| w.0).sum::<usize>() {
            return None;
        }
        sum += self.doing.iter().map(|x| cost(x).unwrap_or(12)).sum::<u32>();
        Some((missing, sum))
    }
}

/// Of what fits, only what has the most of the typed words: "font size" is not everything with a size.
fn closest<T>(mut v: Vec<(Fit, T)>) -> Vec<(Fit, T)> {
    let least = v.iter().map(|(f, _)| f.0).min().unwrap_or(0);
    v.retain(|(f, _)| f.0 == least);
    v
}

/// The places in the list of what fits, the best first. For the pages' own fields: (names, words).
pub fn fitting(q: &str, all: &[(String, String)]) -> Vec<usize> {
    let q = Query::new(q);
    let mut v = closest(all.iter().enumerate().filter_map(|(i, (n, w))| q.score(n, w).map(|f| (f, i))).collect());
    v.sort();
    v.into_iter().map(|(_, i)| i).collect()
}

/// A place as the rail names it.
fn place_name(place: &str) -> &'static str {
    crate::order::place(place).map_or_else(|| crate::studio::page_title(place), |p| tr(p.name))
}

/// What fits, the place with the best of them first and each place's own together.
fn best<'a>(q: &str, all: &'a [Hit]) -> Vec<&'a Hit> {
    let q = Query::new(q);
    // a place of this app found by one of its own words ("gpu") comes before programs with the
    // word in their name (only the very name typed comes before that)
    let own = |h: &Hit| h.page != "center-apps" && h.at.is_none() && plain(&h.words).split_whitespace().any(|w| w == q.text);
    let mut v: Vec<(Fit, (usize, &Hit))> = closest(all.iter().enumerate().filter_map(|(i, h)| q.score(&h.names, &h.words).map(|s| (if own(h) { (s.0, s.1.min(1)) } else { s }, (i, h)))).collect());
    v.sort_by_key(|(s, (i, _))| (*s, *i));
    let mut places: Vec<(&str, Vec<&Hit>)> = vec![];
    for (_, (_, h)) in v {
        match places.iter_mut().find(|(p, _)| *p == h.place()) {
            Some((_, l)) => l.push(h),
            None => places.push((h.place(), vec![h])),
        }
    }
    // KDE's own pages last, and not under a long list of ours
    places.sort_by_key(|(p, _)| *p == kdepages::PLACE);
    let most = if places.len() > 2 || places.last().is_some_and(|(p, _)| *p == kdepages::PLACE) { EACH } else { ALONE };
    places.into_iter().flat_map(|(_, l)| l.into_iter().take(most)).collect()
}

/// The names of this PC's games (Steam's and Heroic's). Reads files.
pub fn games() -> Vec<String> {
    let home = andalus_core::data::home();
    let steam = andalus_core::steamlib::read_home(&home).games.into_iter().map(|g| g.name);
    steam.chain(andalus_core::heroic::read(&home).games.into_iter().map(|g| g.name)).filter(|n| !n.is_empty()).collect()
}

/// What a sentence says is wrong ("the sound is gone"), found by its meaning. Three at most.
struct Faults {
    matcher: Matcher,
    /// those that this PC can have
    hits: Vec<(String, Hit)>,
}

impl Faults {
    /// Reads files and this PC's library of games.
    fn load(m: &Manifest, fits: &[bool]) -> Option<Faults> {
        let s = Symptoms::load().ok()?;
        let matcher = Matcher::load(&s).ok()?.with_games(games().iter().map(String::as_str));
        let here = |t: &str| m.tool.iter().zip(fits).any(|(x, f)| *f && x.id == t);
        let hits = s
            .symptom
            .iter()
            .filter(|x| x.looks().any(|(t, _)| here(t)))
            .map(|x| (x.id.clone(), Hit { title: x.name.get(lang()).into(), names: both(|l| x.name.get(l).into()), kind: String::new(), words: String::new(), page: "troubleshoot".into(), at: Some(x.id.clone()), sign: Sign::Place }))
            .collect();
        Some(Faults { matcher, hits })
    }

    /// Before everything else, when a fault is said; what else Help has comes right behind.
    fn before(&self, q: &str, rest: Vec<Hit>) -> Vec<Hit> {
        let mut v: Vec<Hit> = self.matcher.rank(q, true).into_iter().filter_map(|id| self.hits.iter().find(|(x, _)| x == id).map(|(_, h)| h.clone())).take(3).collect();
        if v.is_empty() {
            return rest;
        }
        let (help, others): (Vec<Hit>, Vec<Hit>) = rest.into_iter().partition(|h| h.place() == "troubleshoot");
        let help: Vec<Hit> = help.into_iter().filter(|h| !v.iter().any(|x| x.title == h.title)).take(EACH - v.len()).collect();
        v.extend(help);
        v.extend(others);
        v
    }
}

/// Both languages of something that has a name in each.
fn both(name: impl Fn(Lang) -> String) -> String {
    format!("{}\n{}", name(Lang::En), name(Lang::Ar))
}

fn hits(st: &Rc<Studio>) -> Vec<Hit> {
    let mut v = vec![];
    for (page, words) in [
        ("dashboard", "home dashboard power mode quiet balanced لوحة وضع هادئ متوازن"),
        ("status", "status health checks failed services حالة صحة خدمات"),
        ("updates", "update updates upgrade pacman aur flatpak news restart reboot pacnew pacsave kernel driver تحديث تحديثات ترقية أخبار إعادة تشغيل نواة"),
        ("safety", "safety net شبكة الأمان backup backups snapshot snapshots restore timeshift snapper kup pika vorta deja dup ludusavi saves files copy نسخ احتياطي نسخة لقطات لقطة استعادة حفظ"),
        ("center-apps", "install remove store shop تثبيت حذف متجر"),
        ("perf", "performance الأداء أداء parts processor graphics memory disk أجزاء المعالج كرت الشاشة الذاكرة القرص"),
        ("sensors", "sensors rpm سخونة"),
        ("startup", "autostart startup login apps programs background slow boot برامج بدء تشغيل تلقائي إقلاع الدخول خلفية"),
        ("space", "disk usage largest folders big files full storage games downloads cache أكبر مجلدات ملفات كبيرة ممتلئ امتلأ حجم مساحة قرص تخزين"),
        ("troubleshoot", "problem repair fixes troubleshoot help مساعدة استكشاف إصلاح مشكلة خلل أعطال"),
        ("report", "report help support forum log logs friend share bug diagnose system information msinfo dxdiag مساعدة صديق منتدى دعم سجل معلومات النظام مواصفات"),
        ("map", "tweaks optimise places where تحسين التحسينات أماكن أين خريطة"),
        ("center-look", "theme icons wallpaper cursor ثيم أيقونات خلفية مؤشر شريط"),
        ("games", "gaming steam proton ستيم"),
        ("devices", "devices hardware monitor keyboard mouse headset controller أجهزة شاشة لوحة المفاتيح فأرة سماعة"),
        ("eac", "easy anti-cheat eac battleye multiplayer online مكافحة الغش جماعي"),
        ("windows", "switch programs instead replace bitlocker files بدائل برامج بديل قرص ملفات وندوز"),
        ("phone", "phone mobile smartphone android iphone ios connect link pair airdrop nearby quick share localsend kde connect clipboard notifications هاتف جوال موبايل اندرويد ايفون ربط اقتران مشاركة إشعارات حافظة"),
        ("profiles", "profiles الملفات export import pack packs community share friends ملف شخصي تصدير استيراد حزمة حزم المجتمع مشاركة أصدقاء"),
        ("history", "history السجل undo changes تراجع التغييرات"),
        ("settings", "preferences إعدادات"),
    ] {
        let key = crate::studio::page_key(page);
        v.push(Hit { title: crate::studio::page_title(page).into(), names: pair(key), kind: tr("find.page").into(), words: words.into(), page: page.into(), at: None, sign: Sign::Place });
    }
    for (at, key, sign, words) in [
        ("colors", "set.colors", "sun", "theme colours dark light لون ثيم داكن فاتح"),
        ("language", "menu.language", "globe", "language arabic english لغة عربي انجليزي"),
        ("pc-language", "fs.l_find", "globe", "language system windows kde desktop computer arabic english لغة النظام لغة الجهاز لغة الكمبيوتر عربي انجليزي"),
        ("shape", "set.shape", "shape", "shape tower laptop mini handheld شكل لابتوب برج"),
        ("suggestions", "set.sug", "home", "suggestions offers tips recommendations home put away اقتراحات عروض نصائح الرئيسية"),
        ("safety", "fs.safe", "shield", "safe undo password review أمان تراجع كلمة المرور مراجعة"),
        ("about", "set.about", "help", "about version إصدار"),
    ] {
        v.push(Hit { title: try_tr(key).unwrap_or(key).into(), names: pair(key), kind: String::new(), words: words.into(), page: "settings".into(), at: Some(at.into()), sign: Sign::Glyph(sign) });
    }
    v.extend(rows());
    v.extend(crate::pages::keyboard::PLACES.iter().map(|(at, key, words)| Hit { title: tr(key).into(), names: pair(key), kind: tr("tgrp.input").into(), words: (*words).into(), page: "devices".into(), at: Some(format!("keyboard-{at}")), sign: Sign::Icon("studio-input-keyboard-symbolic".into()) }));
    v.push(Hit { title: tr("su.add_at").into(), names: pair("su.add_at"), kind: String::new(), words: "autostart startup add program launch automatically login إضافة برنامج يفتح تلقائيا بدء التشغيل".into(), page: "startup".into(), at: Some("add".into()), sign: Sign::Glyph("plus") });
    v.push(Hit { title: tr("pk.dialog").into(), names: pair("pk.dialog"), kind: String::new(), words: "pack share give friends community apps look حزمة مشاركة إعطاء أصدقاء المجتمع تطبيقات مظهر".into(), page: "profiles".into(), at: Some("pack".into()), sign: Sign::Glyph("plus") });
    v.extend(crate::pages::phone::PLACES.iter().map(|(at, key, words)| Hit { title: tr(key).into(), names: pair(key), kind: tr("ph.kind").into(), words: (*words).into(), page: "phone".into(), at: Some((*at).into()), sign: Sign::Glyph("phone") }));
    v.extend(crate::pages::net::PLACES.iter().map(|(at, key, words)| Hit { title: tr(key).into(), names: pair(key), kind: tr("or.net").into(), words: (*words).into(), page: crate::order::THING.into(), at: Some((*at).into()), sign: Sign::Glyph("net") }));
    for (key, page, at, sign, words) in [
        ("or.play", "games", None, "game", "game run work proton protondb library steam heroic epic gog تعمل لعبة مكتبة"),
        ("g7.l_start", "games", Some("does-not-start"), "tool", "game crash black screen freeze will not start launch لعبة لا تعمل تتجمد شاشة سوداء تنهار"),
        ("g7.l_shops", "games", Some("shops"), "plus", "heroic lutris epic gog amazon battle.net ubisoft ea bottles faugus متجر متاجر"),
        ("or.gaming", "games", Some("while"), "perf", "launch options mangohud fps frame limit hdr gamescope overlay fsr dlss خيارات التشغيل إطارات عداد"),
        ("eac.title", "eac", Some("guide"), "shield", "fortnite easy anti-cheat eac secure boot فورتنايت مكافحة الغش"),
    ] {
        v.push(Hit { title: tr(key).into(), names: pair(key), kind: tr("page.games").into(), words: words.into(), page: page.into(), at: at.map(String::from), sign: Sign::Glyph(sign) });
    }
    // (whoever has not turned it on does not hear of it)
    if st.settings.borrow().lab.on {
        v.push(Hit { title: tr("lab.title").into(), names: pair("lab.title"), kind: String::new(), words: "cheat engine memory table ct reverse engineering ghidra copies saves مختبر تشيت انجن جدول ذاكرة هندسة عكسية نسخ حفظ".into(), page: "games".into(), at: Some("lab".into()), sign: Sign::Glyph("game") });
    }
    // the tabs of Devices, and what people look for on the Screens one
    for (at, key, sign, words) in [
        ("screens", "dev.screens", "dev", "screen monitor display arrange extend mirror tv projector شاشة ترتيب تمديد تكرار تلفاز"),
        ("keyboard", "dev.keyboard", "dev", "keyboard keys typing لوحة المفاتيح أزرار كيبورد كتابة"),
        ("mine", "dev.mine", "dev", "connected plugged usb mouse keyboard headset headphones controller gamepad tablet receiver piper solaar openrgb rgb متصل موصول فأرة ماوس كيبورد سماعة يد تحكم ذراع لوح رسم"),
        ("mine", "gr.find_battery", "bat", "battery charge wireless mouse headset controller percent level شحن بطارية لاسلكي ماوس فأرة سماعة يد"),
        ("screens-bright", "in.bright", "dev", "brightness bright dim dark screen light سطوع الشاشة إضاءة خافت ساطع"),
        ("screens-speed", "in.rate", "dev", "refresh rate hertz hz fps 144 تردد هرتز سرعة الشاشة"),
        ("screens-size", "scr.size", "dev", "resolution blurry دقة أبعاد ضبابية"),
        ("screens-scale", "in.size_all", "dev", "scale scaling zoom small large text bigger dpi تحجيم مقياس تكبير تصغير حجم الخط"),
        ("screens-turn", "scr.turn", "dev", "rotate rotation portrait landscape تدوير طولي عرضي"),
        ("screens-vrr", "scr.vrr", "dev", "vrr freesync g-sync adaptive sync variable refresh tearing فري سينك مزامنة"),
        ("screens-hdr", "scr.hdr", "dev", "hdr high dynamic range colours ألوان"),
    ] {
        v.push(Hit { title: try_tr(key).unwrap_or(key).into(), names: pair(key), kind: String::new(), words: words.into(), page: "devices".into(), at: Some(at.into()), sign: Sign::Glyph(sign) });
    }
    for (at, key, words) in crate::pages::pointer::PLACES.iter().chain(crate::pages::night::PLACES).chain(crate::pages::sleep::PLACES) {
        v.push(Hit { title: tr(key).into(), names: pair(key), kind: String::new(), words: (*words).into(), page: "devices".into(), at: Some((*at).into()), sign: Sign::Glyph("dev") });
    }
    // the parts that are made of what belongs to them (sound, the network, the default apps)
    for (_, p) in crate::order::all().filter(|(_, p)| p.page == crate::order::THING || p.page == "tweaks") {
        let words: Vec<String> = kdepages::PAGES.iter().filter(|k| p.kde.contains(&k.id)).map(|k| k.words("")).collect();
        v.push(Hit { title: tr(p.name).into(), names: pair(p.name), kind: String::new(), words: format!("{} {}", p.said(), words.join(" ")), page: p.page.into(), at: Some(p.at.into()), sign: Sign::Place });
    }
    // the parts' own pages (a battery only where there is one)
    for (p, sign, words) in [
        (Part::Cpu, "cpu", "cpu processor load clock mode معالج حمل تردد وضع"),
        (Part::Gpu, "gpu", "gpu graphics card driver fan vram كرت الشاشة رسوميات تعريف"),
        (Part::Ram, "ram", "ram memory swap zram ذاكرة رام"),
        (Part::Disk, "ssd", "disk ssd drive space storage trim قرص مساحة تخزين"),
        (Part::Fans, "fan", "fans rpm speed noise مراوح مروحة سرعة صوت"),
        (Part::Battery, "bat", "battery charge limit health بطارية شحن"),
    ] {
        if p != Part::Battery || machine::found().battery {
            let title = machine::part_name(p).to_string();
            v.push(Hit { names: title.clone(), title, kind: String::new(), words: words.into(), page: format!("part-{}", p.id()), at: None, sign: Sign::Glyph(sign) });
        }
    }
    let ctx = st.ctx.borrow().clone();
    let Some(ctx) = ctx else { return v };
    let plasma = andalus_core::tweaks::plasma6();
    let groups: Vec<_> = ctx.look.choices.iter().filter(|c| andalus_core::look::shown(&c.desktops, plasma)).collect();
    // the look: its sections, its groups, its options
    for s in ctx.look.sections.iter().filter(|s| groups.iter().any(|c| c.section == s.id)) {
        v.push(Hit {
            title: s.name_in(lang()).into(),
            names: both(|l| s.name_in(l).into()),
            kind: String::new(),
            words: both(|l| s.description_in(l).into()),
            page: "center-look".into(),
            at: Some(s.id.clone()),
            sign: Sign::Place,
        });
    }
    for c in &groups {
        // (a section's only group has the section's name)
        if groups.iter().filter(|x| x.section == c.section).count() > 1 {
            v.push(Hit {
                title: c.name_in(lang()).into(),
                names: both(|l| c.name_in(l).into()),
                kind: ctx.look.sections.iter().find(|s| s.id == c.section).map(|s| s.name_in(lang()).to_string()).unwrap_or_default(),
                words: both(|l| c.description_in(l).into()),
                page: "center-look".into(),
                at: Some(c.id.clone()),
                sign: Sign::Place,
            });
        }
    }
    for t in ctx.tweaks.iter() {
        let look = crate::engine::Ctx::is_look(t);
        let group = t.choice.as_ref().and_then(|g| groups.iter().find(|c| c.id == *g));
        // (LACT's service: no page of ours shows it)
        if look && group.is_none() || t.id == "gpu-control-lact" {
            continue;
        }
        let of = |l: Lang| group.map(|c| c.name_in(l).to_string()).unwrap_or_default();
        v.push(Hit {
            title: t.name_in(lang()).to_string(),
            names: both(|l| t.name_in(l).to_string()),
            kind: if look { of(lang()) } else { tweaks::group_name(tweaks::group_of(t)) },
            words: both(|l| format!("{} {}", t.description_in(l), if look { of(l) } else { String::new() })) + &if look { String::new() } else { pair(&format!("tgrp.{}", tweaks::group_of(t))) },
            page: if look { "center-look" } else if tweaks::is_input(&t.id) { "keyboard" } else { "tweaks" }.into(),
            at: Some(t.id.clone()),
            sign: if look { Sign::Place } else { Sign::Icon(crate::visual::icon_of(t).into()) },
        });
    }
    for a in &ctx.cat.apps {
        let cat = ctx.cat.categories.iter().find(|c| c.id == a.category);
        let of = |l: Lang| cat.map(|c| c.name_in(l).to_string()).unwrap_or_default();
        v.push(Hit {
            title: crate::i18n::app_name(a),
            names: both(|l| a.name_in(l).to_string()),
            kind: if ctx.installed.contains_key(&a.id) { tr("find.here").to_string() } else { of(lang()) },
            words: both(|l| format!("{} {}", a.description_in(l), of(l))) + " " + &a.tags.join(" "),
            page: "center-apps".into(),
            at: Some(a.name.clone()),
            sign: Sign::App(a.id.clone()),
        });
    }
    // the launchers of Windows, by their names
    for l in &ctx.cat.launchers {
        let Some(a) = ctx.cat.app(&l.through) else { continue };
        v.push(Hit {
            title: crate::i18n::app_name(&l.face()),
            names: l.name.clone(),
            kind: tr("sh.through").replace("{}", &crate::i18n::app_name(a)),
            words: both(|g| l.description_in(g).to_string()) + " " + &l.tags.join(" "),
            page: "center-apps".into(),
            at: Some(l.id.clone()),
            sign: Sign::App(l.id.clone()),
        });
    }
    v
}

/// Rows and groups the pages made themselves, by the text that names them: (part, name, further
/// words). They need no address: the row is looked for by its name once the part is open.
const ROWS: &[(&str, &str, &str)] = &[
    ("colors", "lk7.lightdark", "theme dark mode night ثيم وضع ليلي داكن فاتح"),
    ("colors", "lk7.whole", "complete look theme all مظهر كامل كله"),
    ("taskbar", "lk7.menus", "start menu launcher قائمة ابدأ البدء"),
    ("windows-look", "lk7.w_kde", "titlebar close minimise order أزرار إغلاق ترتيب"),
    ("fonts", "lk7.size", "letters bigger larger small تكبير الخط حجم"),
    ("access", "lk7.a_zoom", "magnifier zoom enlarge تكبير مكبر عدسة"),
    ("access", "lk7.a_more", "orca narrator blind voice قارئ الشاشة كفيف"),
    ("screens", "in.bright", "brighter darker dim backlight إضاءة خافت سطوع"),
    ("screens", "in.size_all", "scale zoom dpi bigger larger تكبير حجم"),
    ("screens", "in.text_only", "font dpi letters خط حروف"),
    ("screens", "in.films", "hdr vrr video أفلام فيديو"),
    ("screens", "in.eyes", "eyes strain tired عين إجهاد"),
    ("screens", "scr.setups", "profiles arrangements layouts ترتيبات جاهزة"),
    ("night", "in.when", "schedule sunset time blue light وقت غروب جدول"),
    ("night", "ev.warm", "blue light temperature kelvin colour ضوء أزرق حرارة"),
    ("sound", "so.h_pc", "pipewire sound again صوت"),
    ("sound", "so.h_steps", "no sound broken troubleshoot لا صوت مشكلة"),
    ("sound", "so.effects", "easyeffects equalizer bass noise mic معادل ضوضاء"),
    ("keyboard", "kb.switch", "alt shift layout language تبديل اللغة"),
    ("keyboard", "in.letters", "layout drawing letters أماكن الحروف"),
    ("bluetooth", "bl.phone", "phone files clipboard هاتف ملفات"),
    ("printers", "pt.w_net", "wifi ipp airprint cups شبكة"),
    ("printers", "pt.w_usb", "cable cups كيبل"),
    ("printers", "pt.w_pdf", "export بي دي اف"),
    ("printers", "pt.scan", "scanner sane skanlite ماسح"),
    ("mine", "gr.batteries", "battery charge mouse headset شحن"),
    ("mine", "gr.pair", "pair new device اقتران جهاز"),
    ("net", "nw.a_home", "ssh samba share remote devices مشاركة"),
    ("net", "nw.a_any", "vpn tailscale remote desktop عن بعد"),
    ("net", "nw.w_speed", "speed test bandwidth download اختبار سرعة"),
    ("phone", "ph.more", "notifications remote sms إشعارات تحكم"),
    ("firewall", "fw.tail", "tailscale vpn"),
    ("firewall", "fw.all", "open ports listening services منافذ مفتوحة"),
    ("play", "g7.first", "begin start new بداية"),
    ("gaming", "g7.fps", "fps counter mangohud overlay عداد إطارات"),
    ("gaming", "g7.proton", "fsr dlss upscaling أوضح"),
    ("gaming", "g7.more", "mods modding مودات تعديلات"),
    ("gaming", "g7.hud_own", "mangohud keys shortcut شكل العداد"),
    ("gaming", "g7.l_pad", "gamepad xbox playstation يد تحكم"),
    ("heat", "sn.all", "temperature voltage fan rpm حرارة جهد مراوح"),
    ("heat", "ht.two_min", "chart graph history رسم بياني"),
    ("space", "sp.f_temporary", "cache temp مؤقتة كاش"),
    ("space", "sp.f_apps", "programs data size برامج بيانات"),
    ("space", "sp.f_media", "photos videos music صور فيديو موسيقى"),
    ("space", "sp.f_files", "documents downloads home مستندات تنزيلات"),
    ("space", "sp.safe", "clean free up delete junk تنظيف تفريغ"),
    ("speed", "sd.now", "task manager processes cpu memory مدير المهام عمليات"),
    ("speed", "sd.also", "slow lag بطيء"),
    ("drivers", "dr.versions", "version kernel mesa nvidia إصدار"),
    ("drivers", "dr.check", "vulkan opengl test فحص"),
    ("new", "ut.u_before", "careful before update قبل"),
    ("new", "ut.u_wrong", "broken rollback go back تراجع عطل"),
    ("new", "upd.last", "when date history متى آخر"),
    ("new", "upd.news", "arch news announcements أخبار"),
    ("copies", "net.files", "backup documents drive نسخ ملفات"),
    ("copies", "net.system", "snapshot restore btrfs لقطة استعادة"),
    ("copies", "net.games", "save games ludusavi حفظ الألعاب"),
    ("copies", "ut.b_lost", "deleted recover undelete lost محذوف استرجاع"),
    ("copies", "ut.b_before", "rollback snapshot go back update رجوع تحديث"),
    ("setups", "ut.s_ready", "preset profile جاهز"),
    ("setups", "ut.s_backup", "backup نسخ احتياطي"),
    ("setups", "prof.last", "previous last السابق"),
    ("symptom", "hp.to_tests", "test speaker microphone keyboard screen اختبار"),
    ("colors", "lk7.colors", "colour scheme accent ألوان نظام الألوان"),
    ("colors", "lk7.more_colors", "colour scheme nord klassy darkly ألوان"),
    ("windows-look", "lk7.w_scope", "alt tab desktops windows سطوح المكتب"),
    ("windows-look", "lk7.w_min", "minimise animation genie تصغير حركة"),
    ("fonts", "lk7.t_all", "scale zoom small تكبير صغير"),
    ("login", "lk7.l_in", "splash loading screen password شاشة تحميل كلمة المرور"),
    ("screens", "in.second", "monitor hdmi projector external شاشة خارجية"),
    ("keyboard", "kb.test", "broken key tester زر معطل"),
    ("firewall", "fw.switch", "firewall on off block جدار حماية تشغيل"),
    ("gaming", "g7.hud", "mangohud overlay fps عداد"),
    ("gaming", "g7.limit", "fps cap limit حد إطارات"),
    ("play", "g7.first_3", "download game تنزيل لعبة"),
    ("play", "g7.get_steam", "steam install ستيم"),
    ("copies", "ut.b_back", "restore recover get back استعادة"),
    ("copies", "ut.b_drive", "usb external disk قرص خارجي"),
    ("copies", "ut.b_choose", "folders schedule daily مجلدات جدول"),
    ("setups", "ut.s_andalus", "everything full كل شيء"),
    ("setups", "ut.s_gamer", "gaming gamer ألعاب"),
    ("setups", "ut.s_minimal", "minimal light بسيط"),
    ("report", "rep.out", "privacy private personal خصوصية"),
];

fn rows() -> impl Iterator<Item = Hit> {
    ROWS.iter().filter_map(|(part, key, words)| {
        let (_, p) = crate::order::by_id(part)?;
        Some(Hit { title: tr(key).into(), names: pair(key), kind: tr(p.name).into(), words: (*words).into(), page: p.page.into(), at: Some(format!("{}{ROW}{key}", p.at)), sign: Sign::Place })
    })
}

/// Stands between a part's address and the name of a row in it.
const ROW: char = '=';

/// Open the page of a result, and show the row.
fn go(st: &Rc<Studio>, page: &str, at: Option<&str>) {
    // (a part without an address of its own is the first of its page: asked for by name it is not
    // "where one was")
    let to = |at: Option<&str>| match (at.filter(|a| !a.is_empty()), crate::order::all().find(|(_, p)| p.page == page && p.at.is_empty())) {
        (None, Some((_, p))) => st.go_to(p),
        (at, _) => st.go_at(page, at.map(String::from)),
    };
    match at.and_then(|a| a.split_once(ROW)) {
        Some((part, key)) => {
            to(Some(part));
            if let Some(name) = ROWS.iter().find(|r| r.1 == key).map(|r| tr(r.1)) {
                st.look_for_row(name);
            }
        }
        None => to(at),
    }
}

/// All there is to find, with what the window adds a moment later.
async fn everything(st: &Rc<Studio>) -> Vec<Hit> {
    let mut v = hits(st);
    if let (Ok(g), Some(ctx)) = (crate::engine::bg(andalus_core::guide::Guide::load).await, st.ctx.borrow().clone()) {
        v.extend(crate::pages::windows::entries(&g, &ctx).into_iter().map(|(id, title, names, words)| Hit { title, names, kind: tr("wn.kind").into(), words, page: "windows".into(), at: Some(id), sign: Sign::Glyph("window") }));
    }
    let more = crate::engine::bg(|| Manifest::load().map(|m| { let fits = trouble::detect(&m); fixes(&m, &fits, &ttests::fitting()) })).await;
    v.extend(more.unwrap_or_default());
    v.extend(crate::engine::bg(|| Manifest::load().ok().and_then(|m| Faults::load(&m, &trouble::detect(&m)))).await.map(|f| f.hits.into_iter().map(|h| h.1)).into_iter().flatten());
    v
}

/// `ANDALUS_CENTER_SHOT_CHECK=find`: is every row and every group of every part found by its name, and
/// does every result arrive? (`names` or `places` in ANDALUS_CENTER_FIND does one of them; `1/3` a
/// third of the places; `tabs`: a tab that is only pressed must not ring anything.)
pub async fn audit(st: &Rc<Studio>) {
    let how = std::env::var("ANDALUS_CENTER_FIND").unwrap_or_default();
    if let Some((page, at)) = how.split_once(':') {
        // one place, and its picture
        go(st, page, Some(at));
        glib::timeout_future(std::time::Duration::from_millis(3500)).await;
        eprintln!("find: {at}: {}", if crate::kit::has_arrived(&st.win) { "marked" } else { "nothing marked" });
        return;
    }
    let wait = |ms| glib::timeout_future(std::time::Duration::from_millis(ms));
    if how == "tabs" {
        let mut n = 0;
        for (_, p) in crate::order::all() {
            st.go("dashboard");
            wait(100).await;
            st.go_to(p);
            let mut rang = false;
            for _ in 0..14 {
                wait(250).await;
                rang |= crate::kit::has_arrived(&st.win);
            }
            n += 1;
            if rang {
                eprintln!("find: tab: {} rings a row of itself", p.id);
            }
        }
        eprintln!("find: {n} tabs pressed");
        return;
    }
    let all = everything(st).await;
    let part_of = |page: &str, at: Option<&str>| {
        let at = at.map(|a| a.split_once(ROW).map_or(a, |(p, _)| p)).filter(|a| !a.is_empty());
        let (p, a) = crate::order::lead(page, at.map(String::from));
        crate::order::find(&p, a.as_deref(), st.ctx.borrow().as_deref()).map_or(p, |(_, x)| x.id.to_string())
    };
    if how.is_empty() || how == "names" {
        // (rows of these are programs, files and devices)
        for (_, p) in crate::order::all().filter(|(_, p)| !["here", "get", "windows", "map", "changed"].contains(&p.id)) {
            st.go_at(p.page, Some(p.at.to_string()).filter(|a| !a.is_empty()));
            wait(1500).await;
            let mut names = vec![tr(p.name).to_string()];
            said(st.win.upcast_ref(), &mut names);
            names.dedup();
            for n in names {
                let r = best(&n, &all);
                if !r.iter().take(8).any(|h| part_of(&h.page, h.at.as_deref()) == p.id) {
                    eprintln!("find: name: {}: \"{n}\" leads to {:?}", p.id, r.iter().take(3).map(|h| format!("{} ({})", h.title, part_of(&h.page, h.at.as_deref()))).collect::<Vec<_>>());
                }
            }
        }
    }
    let (i, n) = how.split_once('/').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?))).unwrap_or((0, 1));
    if how != "names" {
        let mut seen = 0;
        for h in all.iter().filter(|h| !matches!(h.sign, Sign::App(_)) && h.page != "windows").enumerate().filter(|(k, _)| k % n == i).map(|(_, h)| h) {
            st.go("dashboard");
            wait(60).await;
            go(st, &h.page, h.at.as_deref());
            let whole = h.at.as_deref().is_none_or(|a| crate::order::all().any(|(_, p)| p.at == a || p.id == a));
            // (some pages read for a while first)
            let (mut found, mut dialog) = (false, None);
            for _ in 0..16 {
                wait(250).await;
                // (the help opens the visit itself: the sentence of its front page is gone then)
                let mut there = vec![];
                texts(st.win.upcast_ref(), &mut there);
                found = crate::kit::has_arrived(&st.win) || h.page == "troubleshoot" && !there.iter().any(|t| t == tr("hp.ask_d"));
                dialog = open_dialog(st.win.upcast_ref());
                if whole || found || dialog.is_some() {
                    break;
                }
            }
            seen += 1;
            let (page, part) = (st.page.borrow().clone(), st.part.get().map_or("-", |p| p.id));
            let to = part_of(&h.page, h.at.as_deref());
            if part != to && page != to || !whole && !found && dialog.is_none() {
                eprintln!("find: place: \"{}\" ({} {:?}) opens {page}/{part}, wanted {to}, {}", h.title, h.page, h.at, if found { "marked" } else { "nothing marked" });
            }
            if let Some(d) = dialog {
                d.force_close();
            }
        }
        eprintln!("find: {seen} places opened");
    }
    eprintln!("find: done");
}

/// The names of the rows and groups of what is open.
fn said(w: &gtk::Widget, out: &mut Vec<String>) {
    if !w.is_visible() {
        return;
    }
    if let Some(r) = w.downcast_ref::<crate::kit::Row>() {
        out.push(r.name());
    } else if let Some(l) = w.downcast_ref::<gtk::Label>().filter(|l| l.has_css_class("k-h") || l.has_css_class("room-h")) {
        out.push(l.text().into());
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        c = x.next_sibling();
        said(&x, out);
    }
}

fn open_dialog(w: &gtk::Widget) -> Option<adw::Dialog> {
    if let Some(d) = w.downcast_ref::<adw::Dialog>() {
        return Some(d.clone());
    }
    std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| open_dialog(&c))
}

fn texts(w: &gtk::Widget, out: &mut Vec<String>) {
    if !w.is_mapped() {
        return;
    }
    out.extend(w.downcast_ref::<gtk::Label>().map(|l| l.text().to_string()));
    std::iter::successors(w.first_child(), |c| c.next_sibling()).for_each(|c| texts(&c, out));
}

/// What the Fixes page has for this PC: its areas, their tools and tests (their list is a file of
/// its own).
fn fixes(m: &Manifest, fits: &[bool], tests: &std::collections::BTreeSet<&'static str>) -> Vec<Hit> {
    let l = lang();
    let area = |id: &str| m.group.iter().find(|g| g.id == id);
    let here = |id: &str| m.tool.iter().zip(fits).any(|(t, f)| *f && t.group == id);
    let mut v: Vec<Hit> = m
        .group
        .iter()
        .filter(|g| here(&g.id))
        .map(|g| Hit { title: g.name.get(l).into(), names: both(|l| g.name.get(l).into()), kind: String::new(), words: both(|l| g.desc.get(l).into()), page: "troubleshoot".into(), at: Some(g.id.clone()), sign: Sign::Icon(g.icon.clone()) })
        .collect();
    v.extend(m.tool.iter().zip(fits).filter(|(_, f)| **f).map(|(t, _)| Hit {
        title: t.name.get(l).into(),
        names: both(|l| t.name.get(l).into()),
        kind: area(&t.group).map(|g| g.name.get(l).to_string()).unwrap_or_default(),
        words: both(|l| format!("{} {}", t.desc.get(l), area(&t.group).map_or("", |g| g.name.get(l)))),
        page: "troubleshoot".into(),
        at: Some(t.id.clone()),
        sign: area(&t.group).map_or(Sign::Place, |g| Sign::Icon(g.icon.clone())),
    }));
    v.extend(ttests::all().filter(|id| tests.contains(id)).map(|id| Hit {
        title: try_tr(&format!("tt.{id}")).unwrap_or(id).into(),
        names: pair(&format!("tt.{id}")),
        kind: tr("find.test").into(),
        words: format!("{} test check اختبار فحص", pair(&format!("tt.{id}_d"))),
        page: "troubleshoot".into(),
        at: Some(format!("test-{id}")),
        sign: Sign::Glyph("perf"),
    }));
    v
}

/// A result's picture: all of them in the same small square.
fn sign(h: &Hit, ctx: Option<&crate::engine::Ctx>) -> gtk::Widget {
    let glyph = |g| Glyph::new(g, 18).upcast::<gtk::Widget>();
    let w = match &h.sign {
        Sign::App(id) => match ctx.and_then(|c| c.cat.app(id).cloned().or_else(|| c.cat.launcher(id).map(|l| l.face())).map(|a| (c, a))) {
            Some((c, a)) => widgets::app_icon_soon(&a, c.cat.stand_in(&a), PIC),
            None => glyph("apps"),
        },
        Sign::Icon(n) => {
            let i = gtk::Image::from_icon_name(n);
            i.set_pixel_size(17);
            i.upcast()
        }
        Sign::Glyph(g) => glyph(g),
        Sign::Place => glyph(rail::icon(h.place()).unwrap_or("find")),
    };
    w.set_halign(gtk::Align::Center);
    w.set_valign(gtk::Align::Center);
    w.set_hexpand(true);
    let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    slot.add_css_class("find-sign");
    slot.set_size_request(PIC, PIC);
    slot.set_hexpand(false);
    slot.set_valign(gtk::Align::Center);
    slot.set_accessible_role(gtk::AccessibleRole::Presentation);
    slot.append(&w);
    slot.upcast()
}

/// With nothing typed: the groups' names.
const HERE: &str = "also-here";
const LAST: &str = "last-opened";

/// The setting of a result that may be switched right here: it works at once and is no choice among
/// others.
fn switchable(st: &Studio, h: &Hit) -> Option<String> {
    let id = h.at.as_ref().filter(|_| matches!(h.page.as_str(), "tweaks" | "keyboard"))?;
    let ctx = st.ctx.borrow().clone()?;
    let t = ctx.tweak(id).filter(|t| !crate::engine::Ctx::is_look(t) && !tweaks::is_once(&t.id))?;
    crate::now::can_be_now(st, &t.id).then(|| t.id.clone())
}

/// What Enter does with it.
fn does(st: &Studio, h: &Hit) -> String {
    let place = place_name(h.place());
    if h.page == kdepages::PLACE {
        tr("fr.does_kde").into()
    } else if matches!(h.sign, Sign::App(_)) {
        tr("fr.does_app").into()
    } else {
        trf(if switchable(st, h).is_some() { "fr.does_now" } else { "fr.does_open" }, &[&place])
    }
}

/// `group`: the heading it stands under, when that is not its place.
fn row(st: &Rc<Studio>, h: &Hit, group: Option<&str>) -> gtk::ListBoxRow {
    let ctx = st.ctx.borrow().clone();
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.append(&sign(h, ctx.as_deref()));
    let l = gtk::Label::new(Some(&h.title));
    l.set_xalign(0.0);
    l.set_hexpand(true);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.add_css_class("find-title");
    b.append(&l);
    let place = place_name(h.place());
    let kind = if group == Some(LAST) { place } else { h.kind.as_str() };
    let mut said = format!("{}, {place}", h.title);
    if !kind.is_empty() {
        let k = gtk::Label::new(Some(kind));
        k.set_ellipsize(gtk::pango::EllipsizeMode::End);
        k.add_css_class("find-kind");
        b.append(&k);
        if group.is_none() {
            said = format!("{said}, {kind}");
        }
    }
    if let Some(id) = switchable(st, h) {
        let s = gtk::Switch::builder().valign(gtk::Align::Center).css_classes(["sw"]).active(crate::now::shown(st, &id)).build();
        s.update_property(&[gtk::accessible::Property::Label(&h.title)]);
        let quiet = Rc::new(std::cell::Cell::new(false));
        let (w, q, i) = (Rc::downgrade(st), quiet.clone(), id.clone());
        s.connect_active_notify(move |s| {
            if let (false, Some(st)) = (q.get(), w.upgrade()) {
                tweaks::at_once(&st, &i, s.is_active());
            }
        });
        // (after a failure or an Undo it goes back by itself)
        let (w, me) = (Rc::downgrade(st), s.downgrade());
        crate::now::listen(st, &s, move || {
            if let (Some(st), Some(s)) = (w.upgrade(), me.upgrade()) {
                quiet.set(true);
                s.set_active(crate::now::shown(&st, &id));
                quiet.set(false);
            }
        });
        b.append(&s);
    } else {
        let g = Glyph::new(if h.page == kdepages::PLACE { "ext" } else { "chev" }, 15);
        g.add_css_class("find-does");
        b.append(&g);
    }
    let r = gtk::ListBoxRow::new();
    r.set_child(Some(&b));
    // (the list puts a place's name over its first row)
    r.set_widget_name(group.unwrap_or(h.place()));
    r.update_property(&[gtk::accessible::Property::Label(&said), gtk::accessible::Property::Description(&does(st, h))]);
    r
}

/// The name of a place over what was found in it.
fn over(row: &gtk::ListBoxRow, before: Option<&gtk::ListBoxRow>, here: &str) {
    let place = row.widget_name();
    if before.is_some_and(|b| b.widget_name() == place) {
        row.set_header(gtk::Widget::NONE);
        return;
    }
    let (icon, name) = match place.as_str() {
        HERE => (rail::icon(here), trf("fr.also_in", &[&place_name(here)])),
        LAST => (Some("clock"), tr("fr.last").to_string()),
        p => (rail::icon(p).or((p == kdepages::PLACE).then_some("gear")), place_name(p).to_string()),
    };
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    b.add_css_class("find-place");
    if let Some(icon) = icon {
        b.append(&Glyph::new(icon, 16));
    }
    b.append(&gtk::Label::new(Some(&name)));
    row.set_header(Some(&b));
}

/// With nothing typed: the open place's other parts, then what was opened last.
fn at_hand(st: &Studio) -> Vec<(&'static str, Hit)> {
    let hit = |p: &crate::order::Part| Hit { title: tr(p.name).into(), names: String::new(), kind: String::new(), words: String::new(), page: p.page.into(), at: Some(p.at.to_string()).filter(|a| !a.is_empty()), sign: Sign::Place };
    let open = st.part.get();
    let place = open.and_then(|p| crate::order::by_id(p.id)).map(|(x, _)| x);
    let here = place.into_iter().flat_map(|x| x.parts).filter(|p| open.is_some_and(|o| o.id != p.id));
    let last = st.settings.borrow().last.clone();
    let last = last.iter().filter_map(|id| crate::order::by_id(id)).filter(|(x, _)| place.is_none_or(|p| p.id != x.id)).take(5);
    here.map(|p| (HERE, hit(p))).chain(last.map(|(_, p)| (LAST, hit(p)))).collect()
}

pub fn open(st: &Rc<Studio>) {
    open_with(st, "");
}

/// With this typed already.
pub fn open_with(st: &Rc<Studio>, typed: &str) {
    if st.mode.get() != crate::studio::Mode::Center || st.running.get() {
        return;
    }
    let entry = gtk::SearchEntry::builder().placeholder_text(tr("find.hint")).hexpand(true).build();
    entry.add_css_class("find-entry");
    let list = gtk::ListBox::new();
    list.add_css_class("find-list");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    let here = st.part.get().and_then(|p| crate::order::by_id(p.id)).map_or("", |(x, _)| x.id);
    list.set_header_func(move |r, b| over(r, b, here));
    let none = widgets::label(tr("find.none"), &["dim"]);
    none.set_halign(gtk::Align::Center);
    none.set_margin_top(36);
    none.set_margin_bottom(36);
    let start = widgets::label(tr("find.start"), &["dim"]);
    start.set_margin_top(28);
    start.set_margin_bottom(28);
    start.set_halign(gtk::Align::Center);
    start.set_justify(gtk::Justification::Center);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("find-box");
    let d = adw::Dialog::builder().title(tr("find.title")).content_width(620).content_height(520).build();
    b.append(&widgets::search_line(&d, &entry));
    b.append(&start);
    b.append(&none);
    b.append(&sc);
    // what Enter does with the one that is marked
    let foot = widgets::label("", &["find-foot"]);
    foot.set_wrap(false);
    foot.set_ellipsize(gtk::pango::EllipsizeMode::End);
    b.append(&foot);
    d.set_child(Some(&b));
    d.add_css_class("find-dialog");

    let all = Rc::new(RefCell::new(hits(st)));
    let shown: Rc<RefCell<Vec<Hit>>> = Rc::default();
    let faults: Rc<RefCell<Option<Faults>>> = Rc::default();
    // the text the list was made for (the field tells about typing a moment later)
    let made: Rc<RefCell<Option<glib::GString>>> = Rc::default();
    let fill: Rc<dyn Fn()> = {
        let (all, faults, shown, made, list, entry, none, start, sc) = (all.clone(), faults.clone(), shown.clone(), made.clone(), list.clone(), entry.downgrade(), none.clone(), start.clone(), sc.clone());
        let w = Rc::downgrade(st);
        Rc::new(move || {
            let (Some(entry), Some(st)) = (entry.upgrade(), w.upgrade()) else { return };
            let q = entry.text();
            made.replace(Some(q.clone()));
            let mut v: Vec<Hit> = best(&q, &all.borrow()).into_iter().cloned().collect();
            if let Some(f) = faults.borrow().as_ref() {
                v = f.before(&q, v);
            }
            list.remove_all();
            let empty = q.trim().is_empty();
            if empty {
                let hand = at_hand(&st);
                hand.iter().for_each(|(g, h)| list.append(&row(&st, h, Some(g))));
                v = hand.into_iter().map(|(_, h)| h).collect();
            } else {
                v.iter().for_each(|h| list.append(&row(&st, h, None)));
            }
            sc.vadjustment().set_value(0.0);
            start.set_visible(empty && v.is_empty());
            none.set_visible(!empty && v.is_empty());
            sc.set_visible(!v.is_empty());
            shown.replace(v);
            list.select_row(list.row_at_index(0).as_ref());
        })
    };
    let (w, s2) = (Rc::downgrade(st), shown.clone());
    list.connect_row_selected(move |_, r| {
        // (the list is made before `shown` is: then it is said once more below)
        let hit = r.and_then(|r| usize::try_from(r.index()).ok()).and_then(|i| s2.borrow().get(i).cloned());
        foot.set_text(&w.upgrade().zip(hit).map(|(st, h)| does(&st, &h)).unwrap_or_default());
    });
    fill();
    // after quick typing the list may still be the one of the text before
    let catch_up = {
        let fill = fill.clone();
        move |e: &gtk::SearchEntry| {
            if made.borrow().as_ref() != Some(&e.text()) {
                fill();
            }
        }
    };
    entry.connect_search_changed(catch_up.clone());
    let catch = catch_up.clone();
    let go: Rc<dyn Fn(i32)> = {
        let (w, d, shown) = (Rc::downgrade(st), d.downgrade(), shown.clone());
        Rc::new(move |i| {
            let hit = usize::try_from(i).ok().and_then(|i| shown.borrow().get(i).cloned());
            let (Some(st), Some(d), Some(h)) = (w.upgrade(), d.upgrade(), hit) else { return };
            d.close();
            if h.page == kdepages::PLACE {
                kdepages::open(&st, h.at.as_deref().unwrap_or(""));
                return;
            }
            go(&st, &h.page, h.at.as_deref());
        })
    };
    let g = go.clone();
    list.connect_row_activated(move |_, r| g(r.index()));
    let (g, l) = (go, list.clone());
    entry.connect_activate(move |e| {
        catch_up(e);
        if let Some(r) = l.selected_row() {
            g(r.index());
        }
    });
    // the arrows move in the list while the typing goes on
    let keys = gtk::EventControllerKey::new();
    let (l, e) = (list.clone(), entry.downgrade());
    keys.connect_key_pressed(move |_, k, _, _| {
        let step = match k {
            gtk::gdk::Key::Down => 1,
            gtk::gdk::Key::Up => -1,
            _ => return glib::Propagation::Proceed,
        };
        // the arrow is for the list of what is typed now
        if let Some(e) = e.upgrade() {
            catch(&e);
        }
        let at = l.selected_row().map_or(0, |r| r.index());
        if let Some(r) = l.row_at_index((at + step).max(0)) {
            l.select_row(Some(&r));
            // keep it in view without taking the keyboard from the field
            if let (Some(sc), Some(b)) = (l.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>(), r.compute_bounds(&l)) {
                let a = sc.vadjustment();
                // (with the place's name, where it is over this row)
                let head = r.header().map_or(0.0, |h| f64::from(h.height()));
                a.clamp_page(f64::from(b.y()) - head, f64::from(b.y() + b.height()));
            }
        }
        glib::Propagation::Stop
    });
    entry.add_controller(keys);
    // so does what people know from Windows
    let (all2, fill2, ctx) = (all.clone(), fill.clone(), st.ctx.borrow().clone());
    st.spawn(async move {
        if let (Ok(g), Some(ctx)) = (crate::engine::bg(andalus_core::guide::Guide::load).await, ctx) {
            all2.borrow_mut().extend(crate::pages::windows::entries(&g, &ctx).into_iter().map(|(id, title, names, words)| Hit { title, names, kind: tr("wn.kind").into(), words, page: "windows".into(), at: Some(id), sign: Sign::Glyph("window") }));
            fill2();
        }
    });
    // what KDE's own settings have and this app does not
    let (all3, fill3) = (all.clone(), fill.clone());
    st.spawn(async move {
        let found = crate::engine::bg(kdepages::here).await;
        all3.borrow_mut().extend(found.into_iter().map(|(p, kde)| Hit { title: p.title().into(), names: p.names(), kind: String::new(), words: p.words(&kde), page: kdepages::PLACE.into(), at: Some(p.id.into()), sign: Sign::Glyph("ext") }));
        fill3();
    });
    // what there is to fix comes from a file: added when it is there
    st.spawn(async move {
        let r = crate::engine::bg(|| {
            Manifest::load().map(|m| {
                let fits = trouble::detect(&m);
                let faults = Faults::load(&m, &fits);
                (m, fits, ttests::fitting(), faults)
            })
        });
        if let Ok((m, fits, tests, found)) = r.await {
            faults.replace(found);
            all.borrow_mut().extend(fixes(&m, &fits, &tests));
            fill();
        }
    });
    d.set_focus(Some(&entry));
    d.present(Some(&st.host));
    if !typed.is_empty() {
        entry.set_text(typed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(q: &str, names: &str, words: &str) -> Option<Fit> {
        Query::new(q).score(names, words)
    }

    fn hit(t: &str, w: &str, page: &str) -> Hit {
        Hit { title: t.into(), names: t.into(), kind: String::new(), words: w.into(), page: page.into(), at: Some(String::new()), sign: Sign::Place }
    }

    /// A row's text that was renamed, or a part that is gone, would lead nowhere.
    #[test]
    fn rows_found_by_name_are_there() {
        for (part, key, _) in super::ROWS {
            assert!(crate::order::by_id(part).is_some(), "{part}");
            assert!(crate::i18n::try_tr(key).is_some(), "{key}");
        }
        for (id, key) in crate::order::SHOWN_AS {
            assert!(crate::i18n::try_tr(key).is_some(), "{id}: {key}");
        }
    }

    #[test]
    fn remote_control_is_found_by_the_words_people_use() {
        let cat = andalus_core::catalog::Catalog::load().unwrap();
        let all: Vec<Hit> = cat
            .apps
            .iter()
            .map(|a| Hit { at: Some(a.name.clone()), ..hit(&a.name, &format!("{} {}", both(|l| a.description_in(l).into()), a.tags.join(" ")), "center-apps") })
            .collect();
        for q in ["rustdesk", "روست ديسك", "روست", "remote desktop", "ريموت ديسكتوب", "ريموت", "تحكم عن بعد"] {
            assert!(best(q, &all).iter().any(|h| h.title == "RustDesk"), "{q}: {:?}", best(q, &all).iter().map(|h| &h.title).collect::<Vec<_>>());
        }
    }

    #[test]
    fn arabic_is_found_however_it_is_typed() {
        assert!(score("الالعاب", "الألعاب", "").is_some());
        assert!(score("العاب", "الألعاب", "").is_some(), "without the article");
        assert!(score("الشاشة", "شاشة الدخول", "").is_some(), "with it");
        assert!(score("شاشه", "كرت الشاشة", "").is_some());
        assert!(score("شاشة", "الشاشات", "").is_some(), "one of many");
        assert!(score("الشاشة سوداء", "الشاشة سوداء بعد التحديث", "").is_some());
        assert!(score("طابعة", "الألعاب", "games").is_none());
        assert!(score("  ", "الألعاب", "").is_none());
    }

    #[test]
    fn either_language_finds_it() {
        // (names that are only there in one language)
        assert!(score("screen", "الشاشات", "").is_some());
        assert!(score("الشاشة", "Screens", "").is_some());
        assert!(score("scre", "الشاشات", "").is_some(), "while it is being typed");
        assert!(score("font size", "حجم الخط", "size").is_some());
        assert!(score("سكرين", "الشاشات", "").is_some(), "English in Arabic letters");
        assert!(score("speed", "fastfetch", "").is_none());
        // its own word is better than one of the same meaning
        assert!(score("screen", "Screens\nالشاشات", "") < score("screen", "Monitor", ""));
        for l in SAME {
            assert!(l.split_whitespace().all(|w| !w.is_empty() && score(w, l, "").is_some()), "{l}");
        }
    }

    #[test]
    fn the_name_comes_before_the_description() {
        let all = [hit("Discord", "chat for games on steam", "center-apps"), hit("Steam", "games", "center-apps"), hit("SteamTinkerLaunch", "", "center-apps")];
        let v: Vec<&str> = best("steam", &all).iter().map(|h| h.title.as_str()).collect();
        assert_eq!(v, ["Steam", "SteamTinkerLaunch", "Discord"]);
    }

    #[test]
    fn kdes_own_pages_come_last() {
        let kde = |id: &str| {
            let p = kdepages::PAGES.iter().find(|p| p.id == id).unwrap();
            Hit { names: p.names(), ..hit(p.en, &p.words(""), kdepages::PLACE) }
        };
        let all: Vec<Hit> = kdepages::PAGES.iter().map(|p| kde(p.id)).chain([hit("Printer not working", "", "troubleshoot"), hit("Steam", "wifi", "center-apps")]).collect();
        let titles = |q: &str| best(q, &all).iter().map(|h| h.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles("printer")[..2], ["Printer not working", "Printers"]);
        assert_eq!(titles("wifi")[0], "Steam", "ours first, however well KDE's fits");
        for (q, t) in [("طابعة", "Printers"), ("المستخدمين", "Users and password"), ("واي فاي", "Wi-Fi and networks"), ("time zone", "Date and time"), ("focus assist", "Notifications"), ("pair", "Bluetooth devices"), ("wacom", "Drawing tablet"), ("لغات أخرى", "Formats and other languages of the PC"), ("currency", "Formats and other languages of the PC"), ("vpn", "Wi-Fi and networks"), ("flatseal", "App permissions (Flatpak)")] {
            assert!(titles(q).iter().take(3).any(|x| x == t), "{q}: {:?}", titles(q));
        }
        assert!(titles("e").iter().filter(|t| kdepages::PAGES.iter().any(|p| p.en == *t)).count() <= EACH);
    }

    #[test]
    fn mouse_light_and_sleep_are_ours() {
        let all: Vec<Hit> = crate::pages::pointer::PLACES.iter().chain(crate::pages::night::PLACES).chain(crate::pages::sleep::PLACES).map(|(at, key, words)| Hit { names: pair(key), at: Some((*at).into()), ..hit(key, words, "devices") }).collect();
        for (q, at) in [("blue light", "rest-night"), ("ضوء ليلي", "rest-night"), ("sleep", "rest-sleep"), ("سكون", "rest-sleep"), ("lid", "rest-lid"), ("mouse speed", "mouse-speed"), ("سرعة الماوس", "mouse-speed"), ("enhance pointer precision", "mouse-acceleration"), ("تاتش باد", "mouse-touchpad"), ("natural scrolling", "mouse-natural")] {
            let v: Vec<_> = best(q, &all).iter().filter_map(|h| h.at.clone()).collect();
            assert!(v.iter().take(3).any(|x| x == at), "{q}: {v:?}");
        }
    }

    #[test]
    fn a_fault_that_is_said_comes_first() {
        let m = Manifest::load().unwrap();
        let mut f = Faults::load(&m, &vec![true; m.tool.len()]).unwrap();
        let all: Vec<Hit> = [hit("Sound", "صوت", "thing"), hit("Volume control", "sound", "center-apps"), hit("No sound", "", "troubleshoot")].into_iter().chain(fixes(&m, &vec![true; m.tool.len()], &Default::default())).collect();
        let see = |f: &Faults, q: &str| f.before(q, best(q, &all).into_iter().cloned().collect());
        for (q, at) in [("no sound", "no-sound"), ("الصوت ما يشتغل", "no-sound"), ("the update is stuck", "update-fails"), ("اللابتوب ما يصحى بعد النوم", "no-wake")] {
            let v = see(&f, q);
            assert_eq!(v[0].at.as_deref(), Some(at), "{q}");
            // its place stands once
            let n = v.iter().take_while(|h| h.place() == "troubleshoot").count();
            assert!(n <= EACH && v[n..].iter().all(|h| h.place() != "troubleshoot"), "{q}");
        }
        // a thing by its name is no fault
        assert_ne!(see(&f, "sound")[0].at.as_deref(), Some("no-sound"));
        // what this PC cannot have is not said
        f.hits.retain(|(id, _)| id != "no-wake");
        assert!(see(&f, "it does not wake up").iter().all(|h| h.at.as_deref() != Some("no-wake")));
    }

    /// A name's words and the name itself, with everything that Arabic writes together with them.
    fn said_of(name: &str) -> Vec<String> {
        let mut v: Vec<&str> = name.split_whitespace().filter(|w| w.chars().filter(|c| c.is_alphanumeric()).count() > 1).collect();
        v.push(name);
        let mut out = vec![];
        for w in v {
            out.push(w.to_string());
            let w = w.trim_start_matches(|c: char| !c.is_alphanumeric());
            // (nobody writes "بلا" and means a part with "لا" in its name)
            let small = ["لا", "ما", "من", "هو", "أو", "كل", "الذي", "أين", "في"].contains(&w);
            if !small && !w.chars().any(|c| c.is_ascii_alphabetic()) && w.starts_with(|c: char| ('ء'..='ي').contains(&c)) {
                let w = w.strip_prefix("ال").unwrap_or(w);
                out.extend(["", "ال", "و", "ف", "ب", "ل", "ك", "وال", "فال", "بال", "كال", "لل", "ولل", "وبال"].iter().map(|p| format!("{p}{w}")));
            }
        }
        out
    }

    /// Whoever types a word that stands in a part's own name finds that part, however it is written.
    #[test]
    fn a_word_of_its_own_name_finds_it() {
        let g = andalus_core::guide::Guide::load().unwrap();
        let parts = crate::order::all().map(|(_, p)| (pair(p.name), p.said().to_string()));
        let places = g.places.iter().map(|p| (both(|l| p.name.get(l).into()), p.find.clone()));
        let all: Vec<(String, String)> = parts.chain(places).collect();
        let mut lost = vec![];
        for (i, (names, _)) in all.iter().enumerate() {
            for q in names.lines().flat_map(said_of) {
                if !fitting(&q, &all).contains(&i) {
                    lost.push(format!("{q} ({})", names.replace('\n', " / ")));
                }
            }
        }
        assert!(lost.is_empty(), "{} {lost:#?}", lost.len());
    }

    /// The same for the troubles: never nothing, and by its whole name the trouble itself.
    #[test]
    fn a_word_of_a_troubles_name_finds_something() {
        let s = Symptoms::load().unwrap();
        let m = Matcher::load(&s).unwrap();
        let names: Vec<(String, String)> = s.symptom.iter().map(|x| (both(|l| x.name.get(l).into()), String::new())).collect();
        let mut lost = vec![];
        for (x, (both, _)) in s.symptom.iter().zip(&names) {
            for name in both.lines() {
                for q in said_of(name) {
                    let found = crate::pages::help::closest(&s, &m, &q);
                    if found.is_empty() || q == name && !found.contains(&x.id.as_str()) {
                        lost.push(format!("{q} ({}): {found:?}", x.id));
                    }
                }
            }
        }
        assert!(lost.is_empty(), "{} {lost:#?}", lost.len());
    }

    #[test]
    fn questions_lose_their_frame() {
        for (q, names, words) in [("how do i change the wallpaper", "Wallpaper", ""), ("كيف أغير الخلفية", "الخلفية", ""), ("وين الطابعة", "الطابعات", ""), ("where are my fonts?", "Fonts", "")] {
            assert!(score(q, names, words).is_some_and(|f| f.0 == 0), "{q}");
        }
        // a verb helps the order and hides nothing
        assert!(score("remove program", "Remove programs", "") < score("remove program", "Programs", ""));
        assert!(score("change wallpaper", "Wallpaper", "").is_some());
        // typed alone it is what is looked for
        assert!(score("remove", "Wallpaper", "").is_none() && score("remove", "Remove packages", "").is_some());
        assert!(score("كيف", "الألعاب", "").is_none());
        // the more of the words, the better; half of them only when nothing has all
        let all = [hit("Font size", "", "center-look"), hit("Fonts", "", "center-look"), hit("Window size", "", "center-look")];
        let titles = |q: &str| best(q, &all).iter().map(|h| h.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles("font size"), ["Font size"]);
        assert_eq!(titles("font printer"), ["Font size", "Fonts"]);
        // the PC itself is not what is looked for, unless nothing else is
        assert_eq!(Query::new("update the device").words.len(), 1);
        assert_eq!(Query::new("computer").words.len(), 1);
        // what the words mean together
        assert!(score("stop the screen from turning off", "Power", "sleep").is_some() && score("stop the screen from turning off", "Screens", "").is_none());
        assert!(score("عيوني تتعب من الشاشة", "Night light", "").is_some());
        assert!(score("a program from a web page", "Files", "download program").is_some_and(|f| f.0 == 0));
        // what stands behind "because of", and the rest when that is nowhere
        assert!(score("it is loud because of the fan", "Fans", "").unwrap() < score("it is loud because of the fan", "Loud", "").unwrap());
        assert!(score("louder because of the rain", "Sound", "louder").is_some());
    }

    #[test]
    fn a_places_results_stand_together() {
        let mut all = vec![hit("Steam", "", "center-apps"), hit("Steam stutters", "", "troubleshoot"), hit("Discord", "steam", "center-apps")];
        all.push(Hit { at: None, ..hit("Games", "launch steam", "games") });
        let v: Vec<(&str, &str)> = best("steam", &all).iter().map(|h| (h.place(), h.title.as_str())).collect();
        assert_eq!(v, [("center-apps", "Steam"), ("center-apps", "Discord"), ("troubleshoot", "Steam stutters"), ("games", "Games")]);
        // no place takes all the room
        all.extend((0..40).map(|i| hit(&format!("Steam {i}"), "", "center-apps")));
        assert_eq!(best("steam", &all).iter().filter(|h| h.place() == "center-apps").count(), EACH);
    }
}
