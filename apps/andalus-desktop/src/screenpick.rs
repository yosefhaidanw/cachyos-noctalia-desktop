//! The picker's screen selector, shown only with two screens or more: "All screens", and a small
//! map of the screens as they are really arranged, each one a button with its number. What is
//! applied next (wallpaper, layout, taskbar) goes to the selected one.
use crate::i18n::t;
use crate::screens::{Scope, Screen};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const CSS: &str = r#"
.andalus-screens { background-color: alpha(@window_bg_color, 0.94); border-radius: 16px; padding: 6px 10px;
                   border: 1px solid alpha(@window_fg_color, 0.10); box-shadow: 0 8px 24px alpha(black, 0.4); }
.andalus-screens button { background: none; box-shadow: none; min-height: 0; min-width: 0; padding: 0; margin: 0; }
.andalus-screens button.all { min-height: 30px; padding: 0 12px; border-radius: 10px; font-weight: 600; }
.andalus-screens button.all:hover { background-color: alpha(@window_fg_color, 0.08); }
.andalus-screens button.all:checked { background-color: alpha(@accent_bg_color, 0.9); color: @accent_fg_color; }
.andalus-screens button.screen { border-radius: 4px; border: 1.5px solid alpha(@window_fg_color, 0.45);
                   background-color: alpha(@window_fg_color, 0.07); font-size: 11px; font-weight: 700; }
.andalus-screens button.screen:hover { background-color: alpha(@window_fg_color, 0.20); }
.andalus-screens button.screen:checked, .andalus-screens.every button.screen { background-color: alpha(@accent_bg_color, 0.9);
                   border-color: @accent_bg_color; color: @accent_fg_color; }
.andalus-screens label.name { font-size: 13px; color: alpha(@window_fg_color, 0.78); }
"#;

const MAP_H: f64 = 34.0;
/// with upright or stacked screens the map may be higher, so that the others stay readable
const MAP_H_MAX: f64 = 58.0;
const READABLE: f64 = 24.0;
const MAP_W: f64 = 230.0;
const GAP: f64 = 3.0;
/// smallest side of a screen on the map (still clickable)
const MIN: f64 = 15.0;

/// The screens' rectangles (x, y, w, h) on the map: their real arrangement, scaled down to fit.
fn arrange(l: &[Screen]) -> Vec<(f64, f64, f64, f64)> {
    let min = |f: fn(&Screen) -> i32| l.iter().map(f).min().unwrap_or(0) as f64;
    let max = |f: fn(&Screen) -> i32| l.iter().map(f).max().unwrap_or(1) as f64;
    let (x0, y0) = (min(|s| s.x), min(|s| s.y));
    let (w, h) = ((max(|s| s.x + s.w) - x0).max(1.0), (max(|s| s.y + s.h) - y0).max(1.0));
    let lowest = l.iter().map(|s| s.h).min().unwrap_or(1).max(1) as f64;
    let map_h = (READABLE / lowest * h).clamp(MAP_H, MAP_H_MAX);
    let k = (map_h / h).min(MAP_W / w);
    l.iter()
        .map(|s| {
            let side = |v: i32| (v as f64 * k - GAP).max(MIN).round();
            (((s.x as f64 - x0) * k).round(), ((s.y as f64 - y0) * k + (MAP_H - h * k).max(0.0) / 2.0).round(), side(s.w), side(s.h))
        })
        .collect()
}

pub struct ScreenPick {
    pub root: gtk::Box,
    all: gtk::ToggleButton,
    map: gtk::Fixed,
    name: gtk::Label,
    screens: RefCell<Vec<Screen>>,
    buttons: RefCell<Vec<gtk::ToggleButton>>,
    scope: RefCell<Scope>,
    /// being set from the program, not clicked
    quiet: Cell<bool>,
    picked: RefCell<Option<Rc<dyn Fn()>>>,
}

impl ScreenPick {
    pub fn new() -> Rc<ScreenPick> {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        root.add_css_class("andalus-screens");
        root.set_halign(gtk::Align::Center);
        root.set_margin_top(12);
        root.set_direction(crate::i18n::direction());
        root.set_visible(false);
        let all = gtk::ToggleButton::with_label(t("All screens", "كل الشاشات"));
        all.add_css_class("all");
        all.set_focusable(false);
        all.set_valign(gtk::Align::Center);
        all.set_tooltip_text(Some(t("Apply to every screen  ( M: next screen )", "تطبيق على كل الشاشات  ( M: الشاشة التالية )")));
        root.append(&all);
        let map = gtk::Fixed::new();
        // (left is left: the screens on the desk are not mirrored in Arabic)
        map.set_direction(gtk::TextDirection::Ltr);
        map.set_valign(gtk::Align::Center);
        root.append(&map);
        let name = gtk::Label::new(None);
        name.add_css_class("name");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_width_chars(16);
        name.set_max_width_chars(16);
        name.set_xalign(if crate::i18n::is_arabic() { 1.0 } else { 0.0 }); // next to the map
        root.append(&name);
        let p = Rc::new(ScreenPick {
            root,
            all: all.clone(),
            map,
            name,
            screens: RefCell::default(),
            buttons: RefCell::default(),
            scope: RefCell::default(),
            quiet: Cell::new(false),
            picked: RefCell::default(),
        });
        let w = Rc::downgrade(&p);
        all.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.pick(Scope::All);
            }
        });
        p
    }

    /// Run `f` when the user selects.
    pub fn connect_picked(&self, f: impl Fn() + 'static) {
        self.picked.replace(Some(Rc::new(f)));
    }

    pub fn scope(&self) -> Scope {
        self.scope.borrow().clone()
    }

    /// The screens as they are now. A selected screen that has gone gives way to "all".
    pub fn set_screens(self: &Rc<Self>, l: &[Screen]) {
        if *self.screens.borrow() == l {
            return;
        }
        while let Some(c) = self.map.first_child() {
            self.map.remove(&c);
        }
        let mut buttons = vec![];
        for (i, (s, (x, y, w, h))) in l.iter().zip(arrange(l)).enumerate() {
            let b = gtk::ToggleButton::new();
            let n = gtk::Label::new(Some(&(i + 1).to_string()));
            b.set_child(Some(&n));
            b.add_css_class("screen");
            b.set_focusable(false);
            b.set_size_request(w as i32, h as i32);
            let (pw, ph) = s.px();
            b.set_tooltip_text(Some(&format!("{} · {} · {}{}", i + 1, s.name, crate::i18n::size(pw, ph), if s.main { t("  ·  main screen", "  ·  الشاشة الرئيسية") } else { "" })));
            let (me, id) = (Rc::downgrade(self), s.id.clone());
            b.connect_clicked(move |_| {
                if let Some(p) = me.upgrade() {
                    p.pick(Scope::One(id.clone()));
                }
            });
            self.map.put(&b, x, y);
            buttons.push(b);
        }
        self.buttons.replace(buttons);
        self.screens.replace(l.to_vec());
        self.root.set_visible(l.len() > 1);
        let gone = matches!(&*self.scope.borrow(), Scope::One(id) if l.len() < 2 || !l.iter().any(|s| s.id == *id));
        let now = if gone { Scope::All } else { self.scope() };
        self.select(now);
    }

    /// Select without telling anyone.
    pub fn select(&self, scope: Scope) {
        self.quiet.set(true);
        let every = scope == Scope::All;
        self.all.set_active(every);
        if every {
            self.root.add_css_class("every");
        } else {
            self.root.remove_css_class("every");
        }
        let l = self.screens.borrow();
        let mut name = t("{} screens", "{} شاشات").replace("{}", &l.len().to_string());
        if l.len() == 2 {
            name = t("Both screens", "الشاشتان").to_string();
        }
        for (s, b) in l.iter().zip(self.buttons.borrow().iter()) {
            let on = scope == Scope::One(s.id.clone());
            b.set_active(on);
            if on {
                name = s.name.clone();
            }
        }
        self.name.set_text(&name);
        self.scope.replace(scope);
        self.quiet.set(false);
    }

    fn pick(&self, scope: Scope) {
        if self.quiet.get() {
            return;
        }
        let changed = *self.scope.borrow() != scope;
        self.select(scope); // (a click on the selected one leaves it selected)
        if changed {
            let f = self.picked.borrow().clone();
            if let Some(f) = f {
                f();
            }
        }
    }

    /// The next one: all, then each screen in turn.
    pub fn next(&self) {
        let l: Vec<String> = self.screens.borrow().iter().map(|s| s.id.clone()).collect();
        if l.len() < 2 {
            return;
        }
        let i = match &*self.scope.borrow() {
            Scope::All => 0,
            Scope::One(id) => l.iter().position(|x| x == id).map_or(0, |i| i + 1),
        };
        self.pick(l.get(i).map_or(Scope::All, |id| Scope::One(id.clone())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: i32, y: i32, w: i32, h: i32) -> Screen {
        Screen { x, y, w, h, ..Screen::default() }
    }

    #[test]
    fn the_map_keeps_the_arrangement_and_nothing_overlaps() {
        let cases = [
            vec![s(0, 0, 2560, 1440), s(2560, 0, 1920, 1080)],
            vec![s(0, 0, 1080, 1920), s(1080, 400, 2560, 1440), s(3640, 0, 1920, 1080)],
            vec![s(0, 0, 1920, 1080), s(0, 1080, 1920, 1080)],
            vec![s(-1920, 0, 1920, 1080), s(0, 0, 1920, 1080), s(-1920, 1080, 1920, 1080), s(0, 1080, 1920, 1080)],
            (0..6).map(|i| s(i * 3840, 0, 3840, 2160)).collect(),
        ];
        for l in cases {
            let r = arrange(&l);
            for (i, a) in r.iter().enumerate() {
                assert!(a.0 >= 0.0 && a.1 >= 0.0 && a.0 + a.2 <= MAP_W + 1.0 && a.1 + a.3 <= MAP_H_MAX + 2.0, "{a:?}");
                assert!(a.2 >= MIN && a.3 >= 12.0);
                for b in &r[i + 1..] {
                    let apart = a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
                    assert!(apart, "{a:?} {b:?}");
                }
            }
        }
        assert!(arrange(&[]).is_empty());
    }
}
