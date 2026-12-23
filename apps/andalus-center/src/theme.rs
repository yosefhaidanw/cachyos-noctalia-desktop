//! The app's colour sets.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Palette {
    #[default]
    Glass,
    Sand,
    Mute,
    Rose,
    Olive,
    Copper,
}

impl Palette {
    pub const ALL: [Palette; 6] = [Palette::Glass, Palette::Sand, Palette::Mute, Palette::Rose, Palette::Olive, Palette::Copper];

    pub fn id(self) -> &'static str {
        match self {
            Palette::Glass => "glass",
            Palette::Sand => "sand",
            Palette::Mute => "mute",
            Palette::Rose => "rose",
            Palette::Olive => "olive",
            Palette::Copper => "copper",
        }
    }

    pub fn from_id(id: &str) -> Palette {
        Palette::ALL.into_iter().find(|s| s.id() == id).unwrap_or_default()
    }
}
