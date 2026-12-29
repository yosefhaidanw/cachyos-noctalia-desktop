//! Strings of the place Apps: what is on this PC, and taking it out. Same format as strings.rs (key,
//! English, Arabic).
pub const STRINGS: &[(&str, &str, &str)] = &[
    // the question before something goes
    ("a7.ask", "Remove {}?", "أتزيل {}؟"),
    ("a7.keep", "Keep it", "أبقِه"),
    ("a7.stay", "Your files and its settings stay.", "تبقى ملفاتك وإعداداته."),
    // it can only go with a set of packages that asks for it: {} the program, {} the set
    ("a7.set", "{} belongs to “{}”. It can only go together with the whole set.", "{} جزء من «{}»، ولا يُزال إلا مع المجموعة كلها."),
    ("a7.set_programs", "These programs go too:", "وتُزال معه هذه البرامج:"),
    ("a7.set_rest", "And what only they need:", "وما لا يحتاجه غيرها:"),
    ("a7.set_do", "Remove the whole set", "أزِل المجموعة كلها"),
    // a web page that opens as a program
    ("a7.web_stay", "Only its entry in the menu goes. You stay signed in in the browser.", "يُزال مدخله من القائمة فقط، ويبقى حسابك مفتوحًا في المتصفح."),
];
