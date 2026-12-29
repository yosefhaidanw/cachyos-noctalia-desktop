//! The page "kit" (ANDALUS_KIT=<rows|choose|things|states|page>): every shared part in every state,
//! to look at and to check. Its names and values are made up.
use super::*;
use crate::court::Basin;
use crate::i18n::is_arabic;
use crate::studio::Studio;
use crate::theme::rem;
use adw::prelude::*;
use std::rc::Rc;

fn t(en: &'static str, ar: &'static str) -> &'static str {
    if is_arabic() { ar } else { en }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let part = std::env::var("ANDALUS_KIT").unwrap_or_default();
    let part = if ["choose", "things", "states", "page"].contains(&part.as_str()) { part } else { "rows".into() };
    let s = status(st);
    s.say(t("The parts of a page", "أجزاء الصفحة"), t("Each form with its states.", "كل شكل بحالاته."));
    let p = Rc::new(page(st, &s));
    let views = [("rows", t("Rows", "الصفوف")), ("choose", t("Choosing", "الاختيار")), ("things", t("Things", "الأشياء")), ("states", t("States", "الحالات")), ("page", t("Settings", "الإعدادات"))];
    let v = seg(t("Which parts", "أي الأجزاء"), &views, &part);
    v.count("states", Some(3));
    s.end(v.widget());
    let (w, p2) = (Rc::downgrade(st), Rc::downgrade(&p));
    v.on_change(move |id| {
        if let (Some(st), Some(p)) = (w.upgrade(), p2.upgrade()) {
            p.clear();
            fill(&st, &p, id);
        }
    });
    fill(st, &p, &part);
    let w = p.widget();
    arrive(st, &p);
    st.keep(p);
    w
}

fn fill(st: &Rc<Studio>, p: &Page, part: &str) {
    match part {
        "choose" => choose(st, p),
        "things" => things(st, p),
        "states" => states(p),
        "page" => settings(st, p),
        _ => rows(st, p),
    }
}

fn rows(st: &Rc<Studio>, p: &Page) {
    let g = group(t("Everyday", "كل يوم"), "");
    g.when(When::Now);
    g.add(&switch_row(Sign::Glyph("moon"), t("Night light", "الضوء الليلي"), t("Warmer colours after sunset", "ألوان أدفأ بعد الغروب"), true).row);
    g.add(&switch_row(Sign::Glyph("keys"), t("Num Lock at start", "أرقام اللوحة عند البدء"), "", false).row);
    let r = switch_row(Sign::Glyph("shield"), t("Firewall", "الجدار الناري"), t("Nobody from outside reaches this PC", "لا أحد من الخارج يصل إلى هذا الحاسوب"), true);
    r.row.tech("firewalld");
    let w = Rc::downgrade(st);
    r.row.info(move || {
        if let Some(st) = w.upgrade() {
            ask(&st, Ask { title: t("Firewall", "الجدار الناري").into(), text: t("The long text about it.", "الشرح الطويل عنه.").into(), verb: t("Turn off", "إيقاف").into(), danger: true }, |_| {});
        }
    });
    g.add(&r.row);
    let r = switch_row(Sign::Glyph("touch"), t("Tap to click", "النقر باللمس"), "", false);
    r.row.why_not(Some(t("No touchpad on this PC", "لا لوحة لمس في هذا الحاسوب")));
    g.add(&r.row);
    let r = switch_row(Sign::Glyph("net"), t("Wi-Fi", "الواي فاي"), t("Being turned on", "يُشغَّل الآن"), true);
    r.row.busy(true);
    g.add(&r.row);
    p.put(&g.root);

    let g = group(t("With your review", "بعد مراجعتك"), "");
    g.when(When::Review);
    let all = [
        ("perf", t("Process priorities", "أولويات البرامج"), t("Games and the open window come first", "الألعاب والنافذة المفتوحة أولًا"), Stand::Chosen),
        ("game", t("Game overlay", "معلومات فوق اللعبة"), t("Frames and temperatures over the game", "الإطارات والحرارة فوق اللعبة"), Stand::Off),
        ("cpu", t("CPU scheduler", "مجدول المعالج"), t("Smoother under heavy load", "أسلس تحت الحمل الثقيل"), Stand::On),
        ("broom", t("Unused packages", "حزم لا تُستخدم"), "", Stand::Unsure),
        ("gpu", t("Reading GPU sensors", "قراءة حسّاسات البطاقة"), "", Stand::Never(t("Not needed with this graphics card", "لا حاجة إليه مع بطاقتك").into())),
    ];
    for (sign, name, what, s) in all {
        g.add(&tick_row(Sign::Glyph(sign), name, what, s).row);
    }
    p.put(&g.root);

    let g = group(t("Only to know", "للعلم"), "");
    let f = fact_row(t("Address at home", "العنوان في البيت"), "192.168.1.20");
    f.copy();
    g.add(&f.row);
    g.add(&fact_row(t("Driver", "التعريف"), "Mesa 25.3.1").row);
    let f = g.fold(t("Rarely needed: sample rate, buffer", "يندر استخدامه: معدل العينات والمخزن المؤقت"), t("2 changed", "تغيّر اثنان"));
    f.add(&fact_row(t("Sample rate", "معدل العينات"), "48 kHz").row);
    f.add(&switch_row(Sign::None, t("Large buffer", "مخزن كبير"), t("Against crackling", "ضد التشويش"), false).row.at("buffer"));
    if std::env::var_os("ANDALUS_KIT_OPEN").is_some() {
        f.open(true);
    }
    p.put(&g.root);

    let g = group(t("Done once", "يُفعل مرة"), "");
    let d = do_row(Sign::Glyph("print"), t("Test page", "صفحة تجربة"), t("Prints one page in colour", "يطبع صفحة ملوّنة واحدة"), t("Print", "اطبع"));
    d.run(|| async {
        gtk::glib::timeout_future(std::time::Duration::from_millis(900)).await;
        Ok(t("Sent to the printer", "أُرسلت إلى الطابعة").to_string())
    });
    g.add(&d.row);
    let d = do_row(Sign::Glyph("broom"), t("Sound service", "خدمة الصوت"), "", t("Restart…", "أعد تشغيلها…"));
    d.said(t("Restarted, sound works again", "أُعيد تشغيلها، والصوت يعمل"), Level::Ok);
    d.ask(st, Ask { title: t("Restart the sound?", "إعادة تشغيل الصوت؟").into(), text: t("It is silent for a second.", "يصمت الصوت ثانية.").into(), verb: t("Restart", "أعد التشغيل").into(), danger: false });
    d.on_press(|| {});
    g.add(&d.row);
    let d = do_row(Sign::Glyph("net"), t("Connection", "الاتصال"), "", t("Check", "افحص"));
    d.said(t("The router does not answer", "الموجّه لا يجيب"), Level::Fail);
    g.add(&d.row);
    p.put(&g.root);
    let to_kde = |n, k| link_row(st, Sign::None, n, "", To::Kde(k));
    p.last(&links(t("More of it", "المزيد من هذا"), &[link_row(st, Sign::None, t("Keyboard", "لوحة المفاتيح"), "", To::Page("devices", Some("keyboard"))), link_row(st, Sign::None, t("Proxy", "الوكيل"), "", To::Web("https://example.org/")), to_kde(t("Printers", "الطابعات"), "kcm_printer_manager")]));
}

/// ANDALUS_KIT_LOG: what was heard, and where the focus is, for checks with keys and wheel.
fn heard(what: &'static str, v: impl std::fmt::Display) {
    if std::env::var_os("ANDALUS_KIT_LOG").is_some() {
        eprintln!("kit: {what}: {v}");
    }
}

fn choose(st: &Rc<Studio>, p: &Page) {
    if std::env::var_os("ANDALUS_KIT_LOG").is_some() {
        st.win.connect_focus_widget_notify(|w| {
            if let Some(f) = gtk::prelude::GtkWindowExt::focus(w) {
                heard("focus", format!("{} {}", f.css_name(), f.css_classes().join(".")));
            }
        });
    }
    let g = group(t("One of a few", "واحد من قلائل"), "");
    let c = seg_row(t("Appearance", "المظهر"), t("Light by day, dark by night", "فاتح نهارًا وداكن ليلًا"), &[("light", t("Light", "فاتح")), ("dark", t("Dark", "داكن")), ("auto", t("Automatic", "تلقائي"))], "auto");
    c.on_change(|v| heard("look", v));
    g.add(c.widget());
    let c = seg_row(t("Refresh rate", "معدل التحديث"), "", &[("60", "60 Hz"), ("144", "144 Hz"), ("240", "240 Hz")], "144");
    c.enable("240", false, t("Not at this size", "ليس بهذه الدقة"));
    g.add(c.widget());
    let c = seg(t("Games", "الألعاب"), &[("ok", t("Ready", "جاهزة")), ("step", t("Need a step", "تحتاج خطوة")), ("no", t("Do not run", "لا تعمل"))], "step");
    c.count("ok", Some(12));
    c.count("step", Some(3));
    g.add_free(c.widget());
    let many: Vec<(String, String)> = [("cairo", t("Cairo", "القاهرة")), ("riyadh", t("Riyadh", "الرياض")), ("amman", t("Amman", "عمّان")), ("tunis", t("Tunis", "تونس")), ("granada", t("Granada", "غرناطة"))].map(|(a, b)| (a.into(), b.into())).into();
    g.add(list_row(t("City", "المدينة"), t("For the hour of sunset", "لوقت الغروب"), many, "granada").widget());
    g.add(list_row(t("Screen off after", "إطفاء الشاشة بعد"), "", vec![("5".into(), t("5 minutes", "5 دقائق").into()), ("10".into(), t("10 minutes", "10 دقائق").into())], "17 min").widget());
    p.put(&g.root);

    let g = group(t("How it runs", "كيف يعمل"), "");
    let c = radio_rows(
        t("How it runs", "كيف يعمل"),
        &[
            ("quiet", t("Quiet", "هادئ"), t("Cooler and quieter, less speed", "أبرد وأهدأ، بسرعة أقل")),
            ("balanced", t("Balanced", "متوازن"), t("Speed when you need it", "السرعة عند الحاجة")),
            ("fast", t("Performance", "الأداء"), t("Full speed, more heat and noise", "أقصى سرعة، مع حرارة وضجيج أكثر")),
        ],
        "balanced",
    );
    c.on_change(|v| heard("mode", v));
    c.enable("fast", false, t("Not on battery", "ليس على البطارية"));
    g.add(c.widget());
    p.put(&g.root);

    let g = group(t("How much", "كم"), "");
    let pc = |v: f64| format!("{v:.0} %");
    let v = slide_row(Sign::Glyph("speaker"), t("Volume", "مستوى الصوت"), Amount::new(0.0, 100.0, 1.0), ("", ""), 62.0, pc);
    v.on_move(|v| heard("volume moves", v));
    v.on_rest(|v| heard("volume rests", v));
    g.add(&v.row);
    let warm = |v: f64| t(["None", "A little", "Warm", "Very warm"][(v / 26.0) as usize], ["بلا", "قليلًا", "دافئ", "دافئ جدًا"][(v / 26.0) as usize]).to_string();
    g.add(&slide_row(Sign::Glyph("moon"), t("Warmth", "الدفء"), Amount::new(0.0, 100.0, 1.0), (t("White", "أبيض"), t("Orange", "برتقالي")), 40.0, warm).row);
    let speed = |v: f64| if v == 0.0 { t("Usual", "المعتادة").to_string() } else { format!("{v:+.1}") };
    g.add(&slide_row(Sign::Glyph("mouse"), t("Pointer speed", "سرعة المؤشر"), Amount::new(-1.0, 1.0, 0.1).mark(0.0), (t("Slow", "بطيء"), t("Fast", "سريع")), 0.3, speed).row);
    let m = slide_line(Sign::Glyph("headset"), t("Headset", "السماعة"), Amount::new(0.0, 100.0, 1.0), 80.0, pc);
    m.row.sign_button(t("Mute", "كتم الصوت"), || {});
    m.row.lit(true);
    g.add(&m.row);
    let m = slide_line(Sign::Glyph("speaker"), t("Speakers", "السماعات الخارجية"), Amount::new(0.0, 100.0, 1.0), 35.0, pc);
    m.mute(true, t("Muted", "صامت"));
    g.add(&m.row);
    p.put(&g.root);

    let shelf = looks(13.0, 9.0);
    for (i, (name, l)) in [(t("Courtyard", "الفناء"), Look::InUse), (t("Alhambra", "الحمراء"), Look::None), (t("Cordoba", "قرطبة"), Look::Waiting), (t("Night over the river", "ليل فوق النهر"), Look::LookingAt), (t("Seville", "إشبيلية"), Look::None)].into_iter().enumerate() {
        let c = look_card(&sample(i), name);
        c.set(l);
        shelf.put(&c.button);
    }
    let g = group(t("A look", "مظهر"), "");
    g.add_free(&shelf);
    p.wide(&g.root);
    let b = try_bar(t("Is this readable? Back in 12 seconds", "هل هذا مقروء؟ يعود بعد 12 ثانية"), "", "");
    p.last(&b.root);
    let _ = st;
}

/// A picture of nothing in particular.
fn sample(i: usize) -> gtk::Widget {
    let d = gtk::DrawingArea::new();
    d.set_content_height(rem(6.5));
    d.set_draw_func(move |_, c, w, h| {
        let (w, h) = (f64::from(w), f64::from(h));
        let k = [(0.89, 0.80, 0.70), (0.55, 0.24, 0.16), (0.70, 0.52, 0.25), (0.09, 0.13, 0.20), (0.20, 0.42, 0.40)][i % 5];
        c.set_source_rgb(k.0, k.1, k.2);
        let _ = c.paint();
        c.set_source_rgba(1.0, 0.95, 0.85, 0.5);
        c.arc(w * 0.72, h * 0.34, h * 0.16, 0.0, std::f64::consts::TAU);
        let _ = c.fill();
        c.set_source_rgba(0.05, 0.25, 0.3, 0.75);
        c.rectangle(0.0, h * 0.72, w, h * 0.28);
        let _ = c.fill();
    });
    d.upcast()
}

fn things(st: &Rc<Studio>, p: &Page) {
    let g = group(t("Connected now", "المتصل الآن"), "");
    let (w, open) = (Rc::downgrade(st), t("Opened", "فُتح"));
    let say = move || {
        if let Some(st) = w.upgrade() {
            st.toast(open);
        }
    };
    let l = thing_list(t("Connected now", "المتصل الآن"));
    let r = thing_row(Sign::Glyph("headset"), "WH-1000XM5", t("Battery 80 %", "البطارية 80 %"), Level::Info);
    r.current(true);
    r.level(Some(0.8));
    r.act(t("Disconnect", "افصل"), || {});
    r.open(say.clone());
    let r2 = thing_row(Sign::Glyph("mouse"), "MX Master 3S", t("Battery 15 %, charge it soon", "البطارية 15 %، اشحنه قريبًا"), Level::Warn);
    r2.level(Some(0.15));
    r2.act(t("Disconnect", "افصل"), || {});
    r2.open(say);
    let r3 = thing_row(Sign::Glyph("speaker"), t("Kitchen speaker", "مكبر المطبخ"), t("Not here now", "غير موجود الآن"), Level::Info);
    r3.act(t("Connect", "اتصل"), || {});
    r3.more(&[("forget", t("Forget it", "انسَه"), true), ("name", t("Rename", "غيّر اسمه"), false)], |_| {});
    let all: Vec<(String, ThingRow)> = [("a", r), ("b", r2), ("c", r3)].map(|(i, r)| (i.to_string(), r)).into();
    l.renew(&all, |_, r| r.clone(), |_, _| {});
    g.add(&l.root);
    p.put(&g.root);

    let g = group(t("Opens in place", "يُفتح في مكانه"), "");
    let r = thing_row(Sign::Glyph("print"), "Canon TS5300", t("Ready", "جاهزة"), Level::Ok);
    r.current(true);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add(&do_row(Sign::None, t("Test page", "صفحة تجربة"), "", t("Print", "اطبع")).row);
    b.add(&fact_row(t("Waiting", "في الانتظار"), t("2 pages", "صفحتان")).row);
    r.opens(&b);
    r.row.open(true);
    g.add(&r.row);
    let r = thing_row(Sign::Glyph("print"), "Office", t("Paper is missing", "ينقصها الورق"), Level::Fail);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add(&fact_row(t("Waiting", "في الانتظار"), "0").row);
    r.opens(&b);
    g.add(&r.row);
    p.put(&g.root);

    let g = group(t("Now", "الآن"), "");
    let line = gtk::Box::builder().homogeneous(true).build();
    for (n, v, w, f) in [(t("Memory", "الذاكرة"), "7.0 GB", t("of 48 GB", "من 48 GB"), Some(0.15)), (t("Battery", "البطارية"), "64 %", t("3 hours left", "تكفي 3 ساعات"), Some(0.64))] {
        let r = reading(n);
        r.set(v, w, f);
        line.append(&r.root);
    }
    g.add(&line);
    p.put(&g.root);

    let g = group(t("What was done", "ما جرى"), "");
    let now = gtk::glib::real_time() / 1_000_000;
    for (i, names) in [(0, &[t("Night light turned on", "شُغّل الضوء الليلي"), t("Pointer speed", "سرعة المؤشر")][..]), (4, &[t("Three apps installed", "ثُبّتت ثلاثة تطبيقات")][..])] {
        let at = (now - i * 86_400).to_string();
        g.add(&day_heading(&at));
        for n in names {
            let d = do_row(Sign::Glyph("log"), n, &crate::widgets::date(&at), t("Undo", "تراجع"));
            g.add(&d.row);
        }
    }
    p.put(&g.root);

    let g = group("", "");
    g.add(&drop_place(t("Drop a subtitle or a song here", "أفلت ترجمة أو أغنية هنا"), t("or press to choose a file", "أو اضغط لاختيار ملف"), || {}, |_| {}));
    p.put(&g.root);
}

trait Add {
    fn add(&self, w: &impl IsA<gtk::Widget>);
}

impl Add for gtk::Box {
    fn add(&self, w: &impl IsA<gtk::Widget>) {
        self.append(w);
    }
}

fn states(p: &Page) {
    p.put(&void(Void::Empty, t("No Bluetooth device yet", "لا جهاز بلوتوث بعد"), t("What you connect stays here and is found again by itself.", "ما تصله يبقى هنا ويُعثر عليه تلقائيًا."), Some((t("Add a device", "أضف جهازًا"), Box::new(|| {})))));
    p.put(&void(Void::NotHere, t("This PC has no Bluetooth", "لا بلوتوث في هذا الحاسوب"), t("A small USB adapter adds it.", "يضيفه محوّل USB صغير."), None));
    p.put(&void(Void::NoRight, t("The system does not let us read this", "لا يسمح النظام بقراءة هذا"), t("Everything else on this page works.", "كل ما عداه في الصفحة يعمل."), None));
    let f = failed(t("The printers could not be read", "تعذّرت قراءة الطابعات"), t("The print service does not answer.", "خدمة الطباعة لا تجيب."), "lpstat: Connection refused", Some(Box::new(|| {})));
    p.put(&f);
    p.put(&loading(3));
    let g = group(t("Buttons", "الأزرار"), "");
    let line = adw::WrapBox::builder().child_spacing(rem(0.7)).line_spacing(rem(0.6)).build();
    for b in [main_button(t("Apply", "طبّق")), button(t("Restart", "أعد التشغيل")), small_button(t("Undo", "تراجع")), quiet_button(t("Not now", "ليس الآن")), danger_button(t("Remove", "أزل"))] {
        line.append(&b);
    }
    g.add_free(&line);
    let line = adw::WrapBox::builder().child_spacing(rem(0.7)).line_spacing(rem(0.6)).build();
    for b in [main_button(t("Apply", "طبّق")), button(t("Restart", "أعد التشغيل")), small_button(t("Undo", "تراجع")), quiet_button(t("Not now", "ليس الآن"))] {
        b.set_sensitive(false);
        line.append(&b);
    }
    g.add_free(&line);
    p.put(&g.root);
    let g = group(t("On a card", "على بطاقة"), "");
    let shelf = crate::shelf::Shelf::new(15.0, 11.0);
    for (i, s) in [Stand::Off, Stand::Chosen, Stand::On, Stand::Never(t("Not for this PC", "لا يناسب هذا الجهاز").into())].into_iter().enumerate() {
        let f = tick_foot(t("Game mode", "وضع الألعاب"), s);
        let face = gtk::Button::new();
        shelf.put(&crate::shelf::Card::new(&face, &crate::pic::Pic::paint(Box::new(move |_, _, _| {})), [t("Game mode", "وضع الألعاب"), t("Fast start", "بدء سريع")][i % 2], Some(f.root.upcast_ref())));
    }
    g.add_free(&shelf);
    p.wide(&g.root);
    let _ = Basin::new("");
}

fn settings(st: &Rc<Studio>, p: &Page) {
    let g = group(t("Settings of ours", "إعدادات أندلس"), t("These are real. Switch or tick box follows from the setting.", "هذه حقيقية. المفتاح أو المربع يتبع الإعداد نفسه."));
    p.put(&g.root);
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    g.add(&holder);
    st.fill_when_ready(&holder, |st, ctx, b| {
        // (first those that work at once, then those that wait)
        let mut all: Vec<_> = ctx.tweaks.iter().filter(|t| !crate::engine::Ctx::is_look(t) && matches!(ctx.state(&t.id), crate::engine::TState::Needed(_) | crate::engine::TState::Applied)).map(|t| (!crate::now::can_be_now(st, &t.id), t.id.clone())).collect();
        all.sort_by_key(|x| x.0);
        let now = all.iter().filter(|x| !x.0).count().min(4);
        let rows: Vec<_> = all[..now].iter().chain(all.iter().filter(|x| x.0).take(4)).filter_map(|x| setting_row(st, &x.1)).collect();
        for r in &rows {
            b.append(r.row());
        }
        let c = seg_row(t("Size of the letters", "حجم الحروف"), "", &[("look-font-size-9", "9"), ("look-font-size-10", "10"), ("look-font-size-11", "11")], "");
        b.append(c.widget());
        let c = setting_choice(st, c, &["look-font-size-9", "look-font-size-10", "look-font-size-11"]);
        st.waits(move || {
            rows.iter().for_each(setting::NowOrLater::sync);
            c.sync();
        });
        st.show_waiting();
    });
}
