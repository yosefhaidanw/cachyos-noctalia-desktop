//! "Internet", "Phone" and "Firewall" (nm.rs, handset.rs and the pages to come).
pub const STRINGS: &[(&str, &str, &str)] = &[
    // the phone's picture, for a screen reader: its battery
    ("hs.charge", "Battery {}", "البطارية {}"),
    ("hs.charging", "Battery {}, charging", "البطارية {}، تُشحن"),
    ("hs.low", "Battery {}, low", "البطارية {}، منخفضة"),
    ("hs.unknown", "Battery: not known", "البطارية: غير معروفة"),
];
