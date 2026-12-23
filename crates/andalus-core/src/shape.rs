//! What kind of PC this is, for the drawing on the home page.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    Tower,
    Laptop,
    Mini,
    Handheld,
    AllInOne,
    /// unknown: the parts without a case
    Neutral,
}

impl Shape {
    pub const ALL: [Shape; 6] = [Shape::Tower, Shape::Laptop, Shape::Mini, Shape::Handheld, Shape::AllInOne, Shape::Neutral];

    pub fn id(self) -> &'static str {
        match self {
            Shape::Tower => "tower",
            Shape::Laptop => "laptop",
            Shape::Mini => "mini",
            Shape::Handheld => "handheld",
            Shape::AllInOne => "aio",
            Shape::Neutral => "neutral",
        }
    }

    pub fn from_id(id: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// A part of the PC that has its own page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Cpu,
    Gpu,
    Ram,
    Disk,
    Fans,
    Battery,
}

impl Part {
    pub const ALL: [Part; 6] = [Part::Cpu, Part::Gpu, Part::Ram, Part::Disk, Part::Fans, Part::Battery];

    pub fn id(self) -> &'static str {
        match self {
            Part::Cpu => "cpu",
            Part::Gpu => "gpu",
            Part::Ram => "ram",
            Part::Disk => "disk",
            Part::Fans => "fans",
            Part::Battery => "battery",
        }
    }

    pub fn from_id(id: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|s| s.id() == id)
    }
}
