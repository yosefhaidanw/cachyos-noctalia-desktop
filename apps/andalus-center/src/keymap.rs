//! What a keyboard layout writes, from the same tables the desktop uses: libxkbcommon compiles them
//! (GTK brings the library along). For the rows of keys one compares with the keyboard on the desk,
//! and to know which languages type a to z.
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CString};

#[repr(C)]
struct Names {
    rules: *const c_char,
    model: *const c_char,
    layout: *const c_char,
    variant: *const c_char,
    options: *const c_char,
}

// xkbcommon.h
#[link(name = "xkbcommon")]
extern "C" {
    fn xkb_context_new(flags: c_int) -> *mut c_void;
    fn xkb_context_unref(c: *mut c_void);
    fn xkb_context_set_log_level(c: *mut c_void, level: c_int);
    fn xkb_keymap_new_from_names(c: *mut c_void, names: *const Names, flags: c_int) -> *mut c_void;
    fn xkb_keymap_unref(k: *mut c_void);
    fn xkb_keymap_key_get_syms_by_level(k: *mut c_void, key: u32, layout: u32, level: u32, syms: *mut *const u32) -> c_int;
    fn xkb_keysym_to_utf32(sym: u32) -> u32;
}

/// The kernel's number of the key left of 1.
pub const LEFT_OF_1: u16 = 41;
/// What the row for comparing has: the key left of 1, then 1 2 3, then the first three letters.
pub const COMPARE: [u16; 7] = [LEFT_OF_1, 2, 3, 4, 16, 17, 18];
/// The three rows of letters of an ordinary keyboard.
const LETTERS: [std::ops::RangeInclusive<u16>; 3] = [16..=27, 30..=40, 44..=53];

/// The characters of the keys without Shift, by the kernel's number of the key.
type Plain = HashMap<u16, char>;

/// By layout and variant; None: XKB does not know it.
type Known = HashMap<(String, String), Option<std::rc::Rc<Plain>>>;

thread_local!(static KNOWN: RefCell<Known> = RefCell::default());

/// None: XKB does not know this layout.
fn compile(code: &str, variant: &str) -> Option<Plain> {
    let (layout, variant, empty) = (CString::new(code).ok()?, CString::new(variant).ok()?, CString::default());
    let names = Names { rules: c"evdev".as_ptr(), model: c"pc105".as_ptr(), layout: layout.as_ptr(), variant: variant.as_ptr(), options: empty.as_ptr() };
    let mut m = Plain::new();
    // SAFETY: the strings outlive the calls; context and keymap are checked and released here; the
    // list of symbols belongs to the keymap and is read before that.
    unsafe {
        let c = xkb_context_new(0);
        if c.is_null() {
            return None;
        }
        // (an unknown name is an answer, not a matter for the log)
        xkb_context_set_log_level(c, 10);
        let k = xkb_keymap_new_from_names(c, &names, 0);
        if !k.is_null() {
            for key in 1..=88u16 {
                let mut syms: *const u32 = std::ptr::null();
                if xkb_keymap_key_get_syms_by_level(k, u32::from(key) + 8, 0, 0, &mut syms) == 1 && !syms.is_null() {
                    if let Some(ch) = char::from_u32(xkb_keysym_to_utf32(*syms)).filter(|c| !c.is_control() && !c.is_whitespace()) {
                        m.insert(key, ch);
                    }
                }
            }
            xkb_keymap_unref(k);
        }
        xkb_context_unref(c);
    }
    (!m.is_empty()).then_some(m)
}

fn plain(code: &str, variant: &str) -> Option<std::rc::Rc<Plain>> {
    KNOWN.with(|k| k.borrow_mut().entry((code.into(), variant.into())).or_insert_with(|| compile(code, variant).map(Into::into)).clone())
}

/// What stands on these keys (a letter as a keycap has it, the row of digits as it types); empty where a key has no character of its own.
pub fn row(code: &str, variant: &str, keys: &[u16]) -> Vec<String> {
    let m = plain(code, variant);
    keys.iter().map(|k| m.as_ref().and_then(|m| m.get(k)).map_or(String::new(), |c| if *k < 16 { c.to_string() } else { c.to_uppercase().collect() })).collect()
}

/// Does it type a to z without help? Passwords, addresses and commands need one that does. A layout
/// XKB does not know counts as one that does not.
pub fn latin(code: &str, variant: &str) -> bool {
    let Some(m) = plain(code, variant) else { return false };
    let have: std::collections::HashSet<char> = LETTERS.into_iter().flatten().chain([LEFT_OF_1, 43, 86]).filter_map(|k| m.get(&k)).map(char::to_ascii_lowercase).collect();
    ('a'..='z').all(|c| have.contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there() -> bool {
        std::path::Path::new("/usr/share/X11/xkb/rules/evdev").exists() || std::path::Path::new("/usr/share/xkeyboard-config-2/rules/evdev").exists()
    }

    /// The drawings beside "Which keyboard do you have?" say what the layouts really write.
    #[test]
    fn the_rows_of_arabic_keyboards_are_the_compiled_ones() {
        if !there() {
            return;
        }
        let r = |v: &str| row("ara", v, &COMPARE).join(" ");
        assert_eq!(r(""), "ذ 1 2 3 ض ص ث", "the usual one: ذ left of 1");
        assert_eq!(r("digits"), "ذ ١ ٢ ٣ ض ص ث");
        assert_eq!(r("azerty"), "ذ & é \" ض ص ث");
        assert!(r("mac").starts_with("ـ ١ ٢ ٣ "), "Apple's: {}", r("mac"));
        // every kind has ذ once among all its keys
        for v in ["", "digits", "azerty", "azerty_digits", "mac"] {
            let n = plain("ara", v).unwrap().values().filter(|c| **c == 'ذ').count();
            assert_eq!(n, 1, "ذ on ara({v})");
        }
    }

    #[test]
    fn it_is_known_which_layouts_type_a_to_z() {
        if !there() {
            return;
        }
        for (c, v, yes) in [("us", "", true), ("fr", "", true), ("de", "", true), ("tr", "", true), ("us", "dvorak", true), ("ara", "", false), ("ara", "mac", false), ("ru", "", false), ("gr", "", false), ("il", "", false), ("no such", "", false)] {
            assert_eq!(latin(c, v), yes, "{c}({v})");
        }
        assert_eq!(row("no such", "", &[2]), [""]);
        assert_eq!(row("us", "no such", &[2]).len(), 1);
    }
}
