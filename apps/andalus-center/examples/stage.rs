//! Pictures and timings of the stage alone (development only, not part of the product):
//! `cargo run --example stage -- out_dir "name;shape=laptop;gpu=1;fans=2;pal=rose;theme=light;w=880;h=900" …`
//! Run it on a private bus and a virtual compositor. Keys: shape gpu gpufans fans pal theme light lang
//! w h inset reserve hover focus marks tags(design|long|hot|none) tab(times) enter picture bench. The job `sweep` checks the labels at many sizes, `cards` draws six small pictures.
#![allow(dead_code)]
#[path = "../src/i18n.rs"]
mod i18n;
#[path = "../src/stage/mod.rs"]
mod stage;
#[path = "../src/strings.rs"]
mod strings;
#[path = "../src/strings_more/mod.rs"]
mod strings_more;
#[path = "../src/theme.rs"]
mod theme;

use adw::prelude::*;
use andalus_core::shape::{Part, Shape};
use gtk::{glib, graphene};
use stage::{Build, Stage, Tag, Tone};
use std::collections::HashMap;
use std::time::{Duration, Instant};

type Job = HashMap<String, String>;

fn tags(j: &Job, b: Build) -> Vec<Tag> {
    let ar = i18n::is_arabic();
    let t = |a: &str, e: &str| if ar { a } else { e }.to_string();
    let kind = j.get("tags").map_or("design", |s| s.as_str());
    if kind == "none" {
        return vec![];
    }
    let (long, hot) = (kind == "long", kind == "hot");
    let of = |x: &str| if ar { format!("من {x}") } else { format!("of {x}") };
    let load = |x: &str| if ar { format!("الحمل {x}") } else { format!("{x} load") };
    let tag = |part, name: String, value: &str, sub: Vec<String>, bar, tone| Tag { part, name, value: value.into(), sub, bar, tone };
    let cpu = |v: &str, m: &str, l: u8| tag(Part::Cpu, t("المعالج", "Processor"), v, vec![if long { "AMD Ryzen Threadripper PRO 7995WX".into() } else { m.to_string() }, load(&format!("{l} %"))], Some(l as f64 / 100.0), Tone::Live);
    let ram = |v: f64, of_: f64| tag(Part::Ram, t("الذاكرة المستخدمة", "Memory in use"), &format!("{v} GB"), vec![of(&format!("{of_} GB"))], Some(v / of_), Tone::Live);
    let disk = |v: f64, of_: f64, m: &str| tag(Part::Disk, t("قرص النظام", "System disk"), &format!("{v} GB"), [vec![of(&format!("{of_} GB"))], if m.is_empty() { vec![] } else { vec![m.to_string()] }].concat(), Some(v / of_), Tone::Live);
    let bat = |v: u8| tag(Part::Battery, t("البطارية", "Battery"), &format!("{v} %"), vec![t("على البطارية", "On battery")], Some(v as f64 / 100.0), Tone::Live);
    let mute = || tag(Part::Fans, t("المروحة", "Fan"), &t("لا تعطي قراءة", "No reading"), vec![t("الجهاز لا يعلن سرعتها", "Its speed is not reported")], None, Tone::Quiet);
    let mut l = match b.shape {
        Shape::Tower => {
            let gpu = if hot {
                tag(Part::Gpu, t("كرت الشاشة", "Graphics card"), "104 °C", vec![t("قريب من حدّه 110 °C", "near its limit, 110 °C")], None, Tone::Alarm)
            } else if b.gpu {
                tag(Part::Gpu, t("كرت الشاشة", "Graphics card"), "44 °C", vec![if long { "Radeon RX 7900 XTX".into() } else { "Radeon RX 9070 XT".into() }, load("6 %")], Some(0.06), Tone::Live)
            } else {
                tag(Part::Gpu, t("الرسوميات", "Graphics"), &t("داخل المعالج", "In the processor"), vec![t("لا يوجد كرت منفصل", "No separate card")], None, Tone::Word)
            };
            let mut l = vec![cpu("58 °C", "Ryzen 7 9800X3D", 23), ram(11.4, 48.0), disk(412.0, 931.0, "990 PRO 1TB"), gpu];
            if b.case_fans > 0 && (b.case_fans < 3 || long) {
                l.push(tag(Part::Fans, t("مراوح الصندوق", "Case fans"), &t("لا تعطي قراءة", "No reading"), vec![t("اللوحة لا تعلن سرعتها", "The board does not report them")], None, Tone::Quiet));
            }
            l
        }
        Shape::Laptop if b.gpu => vec![
            cpu("64 °C", "Ryzen 7 8845HS", 12),
            ram(6.2, 16.0),
            tag(Part::Gpu, t("كرت الشاشة", "Graphics card"), &t("نائم", "Asleep"), vec![if long { "NVIDIA GeForce RTX 5070 Ti".into() } else { "RTX 4060 Laptop".into() }, t("لا نوقظه لنقرأه", "We let it sleep")], None, Tone::Quiet),
            disk(188.0, 512.0, ""),
            bat(76),
        ],
        Shape::Laptop => vec![cpu("51 °C", "Core Ultra 5 125U", 7), tag(Part::Fans, t("المروحة", "Fan"), &t("متوقفة", "Stopped"), vec![t("الجهاز بارد فلا يحتاجها", "Cool enough without it")], None, Tone::Word), ram(5.1, 16.0), disk(143.0, 512.0, ""), bat(62)],
        Shape::Mini => vec![cpu("49 °C", "Ryzen 7 8745HS", 9), mute(), ram(8.8, 32.0), disk(260.0, 931.0, "")],
        Shape::Handheld => vec![cpu("56 °C", "Ryzen Z1 Extreme", 14), tag(Part::Fans, t("المروحة", "Fan"), "2100", vec![t("دورة/دقيقة", "rpm")], None, Tone::Live), ram(5.9, 16.0), disk(341.0, 512.0, ""), bat(58)],
        Shape::AllInOne => vec![cpu("52 °C", "Ryzen 5 8640U", 11), mute(), ram(6.4, 16.0), disk(201.0, 512.0, "")],
        Shape::Neutral => {
            let mut l = vec![cpu("54 °C", "", 18), ram(9.3, 32.0), disk(305.0, 931.0, "")];
            l[0].sub.remove(0);
            if b.gpu {
                l.push(tag(Part::Gpu, t("كرت الشاشة", "Graphics card"), "41 °C", vec![load("3 %")], Some(0.03), Tone::Live));
            }
            l
        }
    };
    if b.shape == Shape::Laptop && long && b.gpu {
        l.push(tag(Part::Fans, t("المراوح", "Fans"), "2400", vec![t("دورة/دقيقة", "rpm")], None, Tone::Live));
    }
    l
}

/// Every machine at many sizes, in both languages: nothing may overlap, leave the stage or lie on the machine.
fn sweep() {
    use stage::{labels, list::Machine};
    let w = gtk::Label::new(None);
    let (mut all, mut bad) = (0, HashMap::<&str, (u32, String)>::new());
    for (ar, shape, n) in [true, false].into_iter().flat_map(|a| Shape::ALL.into_iter().flat_map(move |s| (0..8u8).map(move |n| (a, s, n)))) {
        i18n::set_arabic(ar);
        let b = Build { shape, gpu: n & 1 > 0, gpu_fans: 3, case_fans: (n >> 1) & 3 };
        let m = Machine::new(b, false);
        for kind in ["design", "long", "hot"] {
            let list = tags(&Job::from([("tags".to_string(), kind.to_string())]), b);
            for (x, y) in (0..18).flat_map(|x| (0..6).map(move |y| (x, y))) {
                let room = labels::Room { w: 340.0 + 36.0 * (x * x) as f64 / 4.0 + 20.0 * x as f64, h: 600.0 + 150.0 * y as f64, top: 52.0, bottom: if x < 9 { 76.0 } else { 102.0 } };
                let sc = labels::arrange(&m, room, &list, ar, &|s| w.create_pango_layout(Some(s)));
                let body = labels::outline(&m, &sc.place);
                let mut fail = |k: &'static str| bad.entry(k).or_insert((0, format!("{shape:?} {b:?} {kind} ar={ar} {}x{}", room.w, room.h))).0 += 1;
                all += 1;
                // left, top, right, bottom of the ink of each label
                let boxes: Vec<Vec<[f64; 4]>> = sc.labels.iter().map(|l| l.texts.iter().map(|t| {
                    let (r, p) = (t.layout.extents().1, gtk::pango::SCALE as f64);
                    let (x, y) = (t.x + r.x() as f64 / p, t.y + r.y() as f64 / p);
                    [x, y, x + r.width() as f64 / p, y + r.height() as f64 / p]
                }).chain(l.bar.map(|(x, y, w, _)| [x, y, x + w, y + 4.0])).collect()).collect();
                for (i, a) in boxes.iter().enumerate() {
                    for r in a {
                        if r[0] < 4.0 || r[2] > room.w - 4.0 { fail("leaves the stage at a side"); }
                        if r[1] < 52.0 || r[3] > room.h - room.bottom + 1.0 { fail("leaves the stage above or below"); }
                        if boxes[..i].iter().flatten().any(|o| r[0] < o[2] && o[0] < r[2] && r[1] + 3.0 < o[3] && o[1] + 3.0 < r[3]) { fail("two labels overlap"); }
                        if labels::reach(&body, r[1] + 3.0, r[3] - 3.0).is_some_and(|(a, b)| r[2] > a + 2.0 && r[0] < b - 2.0) { fail("lies on the machine"); }
                    }
                }
                if sc.labels.iter().any(|l| l.texts[1].layout.is_ellipsized()) { fail("a value is cut"); }
                if sc.labels.iter().any(|l| l.texts[0].layout.is_ellipsized()) { fail("a name is cut"); }
            }
        }
    }
    println!("sweep: {all} scenes");
    for (k, (n, first)) in bad {
        println!("  {k}: {n}, first {first}");
    }
}

/// The six cards of the settings at once.
async fn cards(app: &adw::Application, out: &str) {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let all: Vec<Stage> = theme::Palette::ALL.iter().map(|p| {
        let s = Stage::new();
        s.set_picture(true);
        s.set_build(Build { shape: Shape::Laptop, gpu: true, gpu_fans: 0, case_fans: 2 });
        s.set_look(*p, true);
        s.set_size_request(190, 196);
        line.append(&s);
        s
    }).collect();
    let win = gtk::Window::builder().application(app).decorated(false).child(&line).build();
    let t = Instant::now();
    win.present();
    while all.iter().any(|s| s.width() == 0 || s.is_drawing()) {
        frames(2).await;
    }
    println!("six cards: {:?} from opening the window", t.elapsed());
    frames(300).await;
    save(win.upcast_ref(), &format!("{out}/cards.png"));
    win.destroy();
}

fn save(w: &gtk::Widget, path: &str) -> Duration {
    let snap = gtk::Snapshot::new();
    let t = Instant::now();
    gtk::WidgetPaintable::new(Some(w)).snapshot(&snap, w.width() as f64, w.height() as f64);
    let Some(node) = snap.to_node() else { return Duration::ZERO };
    let Some(r) = w.native().and_then(|n| n.renderer()) else { return Duration::ZERO };
    let tex = r.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, w.width() as f32, w.height() as f32)));
    let took = t.elapsed();
    tex.save_to_png(path).expect("save the picture");
    took
}

async fn frames(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await;
}

async fn run(app: &adw::Application, out: &str, job: &str) {
    let mut it = job.split(';');
    let name = it.next().unwrap_or("stage").to_string();
    let j: Job = it.filter_map(|p| p.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let get = |k: &str, d: &str| j.get(k).cloned().unwrap_or(d.to_string());
    let num = |k: &str, d: i32| j.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    i18n::set_arabic(get("lang", "ar") == "ar");
    gtk::Widget::set_default_direction(if i18n::is_arabic() { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr });
    let shape = Shape::from_id(&get("shape", "tower")).expect("a shape");
    let desk = matches!(shape, Shape::Tower | Shape::Laptop);
    let b = Build { shape, gpu: num("gpu", desk as i32) > 0, gpu_fans: num("gpufans", 3) as u8, case_fans: num("fans", if shape == Shape::Laptop { 2 } else { 3 }) as u8 };
    let (pal, dark) = (theme::Palette::from_id(&get("pal", "glass")), get("theme", "dark") == "dark");
    adw::StyleManager::default().set_color_scheme(if dark { adw::ColorScheme::ForceDark } else { adw::ColorScheme::ForceLight });
    let s = Stage::new();
    s.set_build(b);
    s.set_look(pal, dark);
    s.set_light(get("light", "on") == "on");
    s.set_inset_top(num("inset", 52));
    s.reserve_bottom(num("reserve", 102));
    let list = tags(&j, b);
    s.set_tags(&list);
    let marks: Vec<(Part, u32)> = get("marks", "").split(',').filter_map(|m| m.split_once(':')).filter_map(|(p, n)| Some((Part::from_id(p)?, n.parse().ok()?))).collect();
    s.set_marks(&marks);
    s.set_picture(num("picture", 0) > 0);
    s.set_focus(Part::from_id(&get("focus", "")));
    s.connect_part(|p| println!("opened {}", p.id()));
    let (room, g1) = stage::ground(pal, dark);
    let css = gtk::CssProvider::new();
    css.load_from_string(&format!("window.stage-test {{ background: linear-gradient(to {}, {g1} 0, {room} 60px, {room} 100%); }}", if i18n::is_arabic() { "left" } else { "right" }));
    gtk::style_context_add_provider_for_display(&s.display(), &css, gtk::STYLE_PROVIDER_PRIORITY_USER + 30);
    let win = gtk::Window::builder().application(app).decorated(false).default_width(num("w", 828)).default_height(num("h", 900)).child(&s).css_classes(["stage-test"]).build();
    win.set_focus_visible(false);
    let t = Instant::now();
    win.present();
    while s.width() == 0 || s.is_drawing() {
        frames(4).await;
    }
    let first = t.elapsed();
    s.highlight(Part::from_id(&get("hover", "")));
    for _ in 0..num("tab", 0) {
        win.set_focus_visible(true);
        win.child_focus(gtk::DirectionType::TabForward);
        if let Some(f) = gtk::prelude::GtkWindowExt::focus(&win).filter(|_| j.contains_key("enter")) {
            print!("{} {:?} ", f.type_(), f.accessible_role());
            f.activate(); // what Enter and Space do
        }
    }
    frames(420).await;
    save(win.upcast_ref(), &format!("{out}/{name}.png"));
    if j.contains_key("bench") {
        let clock = win.frame_clock().expect("a frame clock");
        let mut up = vec![];
        for i in 0..60 {
            let mut l = list.clone();
            for t in &mut l {
                t.value = t.value.replace(['1', '4', '8'], &(i % 10).to_string());
            }
            let t = Instant::now();
            s.set_tags(&l);
            up.push(t.elapsed());
            frames(20).await;
        }
        up.sort();
        let mut dr = vec![];
        for _ in 0..30 {
            dr.push(save(win.upcast_ref(), &format!("{out}/{name}.png")));
        }
        dr.sort();
        let n = clock.frame_counter();
        let cpu = || std::fs::read_to_string("/proc/self/stat").ok().and_then(|s| s.rsplit(')').next().map(|r| r.split_whitespace().skip(11).take(2).filter_map(|v| v.parse::<u64>().ok()).sum::<u64>()));
        let c0 = cpu();
        frames(5000).await;
        println!("{name}: first picture {first:?}; tag update {:?} (worst {:?}); drawing a frame with read-back {:?}; 5 s idle: {} frames, {:?} ticks of processor time", up[30], up[59], dr[15], clock.frame_counter() - n, cpu().zip(c0).map(|(a, b)| a - b));
    }
    win.destroy();
    gtk::style_context_remove_provider_for_display(&gtk::prelude::WidgetExt::display(&win), &css);
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id("org.andalus.StageTest").flags(gtk::gio::ApplicationFlags::NON_UNIQUE).build();
    app.connect_activate(|app| {
        let p = gtk::CssProvider::new();
        p.load_from_string("* { font-family: \"IBM Plex Sans\", \"IBM Plex Sans Arabic\", sans-serif; } *:dir(rtl) { font-family: \"IBM Plex Sans Arabic\", \"IBM Plex Sans\", sans-serif; }");
        gtk::style_context_add_provider_for_display(&gtk::gdk::Display::default().expect("a display"), &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 10);
        let (app, hold) = (app.clone(), app.hold());
        glib::spawn_future_local(async move {
            let _hold = hold;
            let mut args = std::env::args().skip(1);
            let out = args.next().expect("a folder for the pictures");
            for job in args {
                if job == "sweep" {
                    sweep();
                    continue;
                }
                if job == "cards" {
                    cards(&app, &out).await;
                    continue;
                }
                run(&app, &out, &job).await;
            }
            app.quit();
        });
    });
    app.run_with_args::<&str>(&[])
}
