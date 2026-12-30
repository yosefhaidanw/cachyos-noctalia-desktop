//! What the window shows, in another light. GTK describes a window as a tree of simple things (a
//! colour, a gradient, a shadow, a line of letters, a picture). By day and by night that tree is the
//! same one, only its colours differ: so it is read once in the old look and once in the new one, and
//! every moment between them is the same tree again, each colour on its own way between the two
//! (`sunset`) and each soft shadow bent as the light stands. No stylesheet is worked out again, nothing
//! is laid out, and at no moment do two pictures lie over each other: letters are drawn once, in one
//! colour. What the page does meanwhile (a new reading, a button pressed) is in the next moment.
use crate::sunset::{self, Cast, Tone, Way};
use crate::theme::Look;
use gtk::gdk::RGBA;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use gtk::{graphene, gsk, pango};
use gsk::{RenderNode, RenderNodeType as Kind, RoundedRect};
use std::collections::HashMap;
use std::rc::Rc;

/// The floor paints its light itself: a node with this name is taken as it is.
pub const FLOOR: &str = "andalus-floor";

/// Drawings of which pictures are made in one frame, at most (about 1 ms each): the way begins slowly
/// enough that nobody sees which of them already follows the light.
const PICTURES: u32 = 3;

/// Shadows reach a little out of what is drawn: this far around what is seen it is drawn as well.
const AROUND: f32 = 48.0;

type Bits = [u32; 4];

fn bits(c: &RGBA) -> Bits {
    [c.red(), c.green(), c.blue(), c.alpha()].map(f32::to_bits)
}

/// A colour's place in the list of this moment's colours.
type C = usize;

/// Where a gradient begins and ends, and its colours.
struct Line {
    start: [graphene::Point; 2],
    end: [graphene::Point; 2],
    stops: Vec<(f32, C)>,
}

struct Soft {
    outline: RoundedRect,
    /// its place in the old look, where it was another one
    was: Option<(RoundedRect, [f32; 4])>,
    color: C,
    dx: f32,
    dy: f32,
    spread: f32,
    blur: f32,
    inside: bool,
}

/// A part of the tree: how to draw it at any moment.
enum Op {
    Keep(RenderNode),
    Group(Vec<Rc<Op>>),
    Clip(Rc<Op>, graphene::Rect),
    /// (as it is, and as it was where the corners were others)
    Round(Rc<Op>, RoundedRect, Option<RoundedRect>),
    Move(Rc<Op>, gsk::Transform),
    /// (by day, by night)
    Fade(Rc<Op>, f32, f32),
    Flat(graphene::Rect, C),
    Line(graphene::Rect, Line),
    Glow(graphene::Rect, graphene::Point, [f32; 4], Vec<(f32, C)>),
    Shadow(Soft),
    Border(RoundedRect, Option<RoundedRect>, [f32; 4], [C; 4]),
    Text(pango::Font, pango::GlyphString, C, graphene::Point),
    Fill(Rc<Op>, gsk::Path, gsk::FillRule),
    Stroke(Rc<Op>, gsk::Path, gsk::Stroke),
    Mask(Rc<Op>, Rc<Op>, gsk::MaskMode),
    Cross(Rc<Op>, Rc<Op>, f32),
    Blur(Rc<Op>, f32),
    /// one and the same drawing in two colourings: by day, by night, and when the second one came
    Both(RenderNode, RenderNode, f64),
    /// only there by night (true) or by day
    Only(bool, Rc<Op>),
    Nothing,
}

/// What a part was before the colours changed.
#[derive(Clone)]
enum Was {
    /// day and night do not change
    Same,
    Node(RenderNode),
    /// they do, but this part is new: its colours tell what it would have been
    Lost,
}

/// The light at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// how far the night is (0..1)
    pub p: f64,
    pub tone: Tone,
    pub cast: Cast,
}

struct Known {
    clip: Option<graphene::Rect>,
    op: Rc<Op>,
    /// the nodes themselves: as long as they live, no other has their address
    hold: (RenderNode, Was),
    seen: u32,
}

/// The way of the whole window from one look to the other.
pub struct Relight {
    /// whole pictures are made with it
    renderer: Option<gsk::Renderer>,
    /// the window in its old look (none: only the light moves)
    old: Was,
    /// the new look is the darker one ("the night" below, whichever two they are)
    dark: bool,
    /// every colour of the house as it was and as it is (true: of letters)
    pairs: Vec<(bool, RGBA, RGBA)>,
    known: HashMap<(usize, usize), Known>,
    round: u32,
    colours: Vec<(Way, RGBA, RGBA)>,
    places: HashMap<(Way, Bits, Bits), C>,
    now: Vec<RGBA>,
    /// a colour of the new look (true: of letters) → the same one in the old look
    names: HashMap<(bool, Bits), RGBA>,
    /// what was on the page before another one came, with what it was in the old look
    before: HashMap<usize, (RenderNode, RenderNode)>,
    /// where in the tree one is: device pixels per unit; whether the surface below keeps its brightness
    scale: f32,
    steady: bool,
    /// how far the night is now
    p: f64,
    /// the pictures that were made of drawings, those that may still be made for this moment, and
    /// whether one has to wait for the next
    pictures: HashMap<(usize, usize), [RenderNode; 4]>,
    may: u32,
    waits: bool,
    /// a picture of the old look → when its new one came first: painted again on the way (a reading
    /// in it changed) it goes on from there, not back to the start
    first: HashMap<usize, f64>,
}

fn at(n: &RenderNode) -> usize {
    let p: *mut gsk::ffi::GskRenderNode = n.to_glib_none().0;
    p as usize
}

fn as_<T: gsk::prelude::IsRenderNode>(n: &RenderNode) -> Option<&T> {
    n.downcast_ref::<T>()
}

fn near(a: &graphene::Rect, b: &graphene::Rect) -> bool {
    [(a.x(), b.x()), (a.y(), b.y()), (a.width(), b.width()), (a.height(), b.height())].iter().all(|(a, b)| (a - b).abs() < 1.0)
}

/// The same outline with other corners, `t` of the way from `a` to `b`.
fn between(a: &RoundedRect, b: &RoundedRect, t: f32) -> RoundedRect {
    let m = |x: f32, y: f32| x + (y - x) * t;
    let (ca, cb) = (a.corner(), b.corner());
    let c = |i: usize| graphene::Size::new(m(ca[i].width(), cb[i].width()), m(ca[i].height(), cb[i].height()));
    RoundedRect::new(*b.bounds(), c(0), c(1), c(2), c(3))
}

/// What it was, where only the corners were others.
fn other(new: &RoundedRect, old: Option<RoundedRect>) -> Option<RoundedRect> {
    let same = |a: &RoundedRect, b: &RoundedRect| a.corner().iter().zip(b.corner()).all(|(a, b)| (a.width() - b.width()).abs() < 0.05 && (a.height() - b.height()).abs() < 0.05);
    old.filter(|o| near(o.bounds(), new.bounds()) && !same(o, new))
}

fn light(c: &RGBA) -> f64 {
    sunset::lab(c)[0]
}

/// Something a surface consists of: it may come and go. Letters and signs may not.
fn is_surface(n: &RenderNode) -> bool {
    match n.node_type() {
        Kind::ColorNode | Kind::LinearGradientNode | Kind::RadialGradientNode | Kind::InsetShadowNode | Kind::OutsetShadowNode | Kind::BorderNode => true,
        Kind::RoundedClipNode => as_::<gsk::RoundedClipNode>(n).is_some_and(|n| is_surface(&n.child())),
        Kind::ClipNode => as_::<gsk::ClipNode>(n).is_some_and(|n| is_surface(&n.child())),
        _ => false,
    }
}

impl Relight {
    /// `old`: the window as it was before the colours changed, if they do; `looks`: from which to which.
    /// `begin`: the colours of the first one as they are seen, if it is not whole (see `palette`).
    pub fn new(old: Option<RenderNode>, looks: [Look; 2], begin: Option<Vec<RGBA>>, renderer: Option<gsk::Renderer>, scale: f32) -> Relight {
        let mut pairs = if old.is_some() { crate::theme::pairs(looks[0], looks[1]) } else { vec![] };
        if let Some(b) = begin {
            pairs.iter_mut().zip(b).for_each(|(p, b)| p.1 = b);
        }
        let names = pairs.iter().map(|(ink, was, is)| ((*ink, bits(is)), *was)).collect();
        let old = old.map_or(Was::Same, Was::Node);
        let dark = looks[1] > looks[0];
        Relight { renderer, old, dark, pairs, known: HashMap::new(), round: 0, colours: vec![], places: HashMap::new(), now: vec![], names, before: HashMap::new(), scale, steady: false, p: 0.0, pictures: HashMap::new(), may: 0, waits: false, first: HashMap::new() }
    }

    /// Another page has come: what is there now was not there before.
    pub fn forget(&mut self) {
        if self.changes() {
            self.old = Was::Lost;
            // (the page that goes is still seen for a moment)
            for k in self.known.drain().map(|(_, k)| k) {
                if let (live, Was::Node(old)) = k.hold {
                    self.before.insert(at(&live), (live, old));
                }
            }
        }
    }

    /// The colours of the house at this moment of the way.
    pub fn palette(&self, p: f64, tone: Tone) -> Vec<RGBA> {
        self.pairs.iter().map(|(ink, was, is)| {
            let (day, night) = if self.dark { (was, is) } else { (is, was) };
            sunset::colour(if *ink { Way::Ink } else { Way::Surface }, day, night, p, tone)
        }).collect()
    }

    pub fn changes(&self) -> bool {
        !matches!(self.old, Was::Same)
    }

    /// The window as it is drawn now, at that moment of the light.
    pub fn draw(&mut self, live: &RenderNode, m: Moment) -> RenderNode {
        self.round += 1;
        let was = self.old.clone();
        self.p = m.p;
        (self.may, self.waits) = (PICTURES, false);
        self.steady = false;
        let clip = live.bounds();
        let op = self.read(live, &was, Some(clip));
        self.now.clear();
        self.now.extend(self.colours.iter().map(|(w, d, n)| sunset::colour(*w, d, n, m.p, m.tone)));
        if self.waits {
            self.known.clear();
        } else {
            let round = self.round;
            self.known.retain(|_, k| k.seen == round);
        }
        self.make(&op, &m).unwrap_or_else(|| live.clone())
    }

    // --------------------------------------------------------------------------- reading the tree

    fn place(&mut self, way: Way, day: RGBA, night: RGBA) -> C {
        let key = (way, bits(&day), bits(&night));
        if let Some(i) = self.places.get(&key) {
            return *i;
        }
        self.colours.push((way, day, night));
        self.places.insert(key, self.colours.len() - 1);
        self.colours.len() - 1
    }

    /// A colour of the tree; `old`: the same one in the old look, when that is known.
    fn colour(&mut self, way: Way, live: RGBA, old: Option<RGBA>, was: &Was) -> C {
        let old = match (was, old) {
            (Was::Same, _) => return self.place(Way::Still, live, live),
            (_, Some(o)) => {
                self.names.entry((way == Way::Ink, bits(&live))).or_insert(o);
                o
            }
            // letters on a ledge, which is light by day and by night
            (_, None) if way == Way::Ink && self.steady => live,
            _ => self.names.get(&(way == Way::Ink, bits(&live))).copied().unwrap_or(live),
        };
        let (day, night) = if self.dark { (old, live) } else { (live, old) };
        self.place(way, day, night)
    }

    fn stops(&mut self, live: &[gsk::ColorStop], old: Option<&[gsk::ColorStop]>, was: &Was) -> Vec<(f32, C)> {
        let find = |l: &[gsk::ColorStop], x: f32| -> RGBA {
            let i = l.iter().position(|s| s.offset() >= x).unwrap_or(l.len() - 1);
            let (b, a) = (&l[i], &l[i.saturating_sub(1)]);
            if b.offset() <= x || b.offset() - a.offset() < 1e-6 || i == 0 {
                return *b.color();
            }
            let t = ((x - a.offset()) / (b.offset() - a.offset())).clamp(0.0, 1.0);
            let m = |a: f32, b: f32| a + (b - a) * t;
            let (a, b) = (a.color(), b.color());
            // (as a gradient is drawn: the colours times their alpha)
            let al = m(a.alpha(), b.alpha());
            let c = |x: f32, y: f32| if al > 0.0 { m(x * a.alpha(), y * b.alpha()) / al } else { x };
            RGBA::new(c(a.red(), b.red()), c(a.green(), b.green()), c(a.blue(), b.blue()), al)
        };
        let mut places: Vec<f32> = live.iter().chain(old.unwrap_or_default()).map(gsk::ColorStop::offset).collect();
        places.sort_by(f32::total_cmp);
        if old.is_some() {
            places.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        }
        places.iter().map(|x| (*x, self.colour(Way::Surface, find(live, *x), old.map(|o| find(o, *x)), was))).collect()
    }

    /// A whole picture of a part, in the window's pixels.
    fn picture(&self, n: &RenderNode) -> RenderNode {
        let (b, k) = (n.bounds(), self.scale.clamp(0.25, 4.0));
        let Some(r) = self.renderer.as_ref().filter(|_| n.node_type() == Kind::CairoNode && b.width() >= 1.0 && b.height() >= 1.0) else { return n.clone() };
        let t = gsk::Transform::new().scale(k, k);
        let area = graphene::Rect::new((b.x() * k).floor(), (b.y() * k).floor(), (b.width() * k).ceil() + 1.0, (b.height() * k).ceil() + 1.0);
        let tex = r.render_texture(gsk::TransformNode::new(n, &t), Some(&area));
        gsk::TextureNode::new(&tex, &graphene::Rect::new(area.x() / k, area.y() / k, area.width() / k, area.height() / k)).upcast()
    }

    /// The same drawing in the old and the new look; none: not in this frame.
    fn pictures_of(&mut self, old: &RenderNode, live: &RenderNode) -> Option<(RenderNode, RenderNode)> {
        if live.node_type() != Kind::CairoNode {
            return Some((old.clone(), live.clone()));
        }
        let key = (at(old), at(live));
        if let Some([a, b, ..]) = self.pictures.get(&key) {
            return Some((a.clone(), b.clone()));
        }
        if self.may == 0 {
            self.waits = true;
            return None;
        }
        self.may -= 1;
        let l = [self.picture(old), self.picture(live), old.clone(), live.clone()];
        let two = (l[0].clone(), l[1].clone());
        self.pictures.insert(key, l);
        Some(two)
    }

    fn read(&mut self, live: &RenderNode, was: &Was, clip: Option<graphene::Rect>) -> Rc<Op> {
        let known = match was {
            Was::Lost => self.before.get(&at(live)).map(|(_, old)| Was::Node(old.clone())),
            _ => None,
        };
        let was = known.as_ref().unwrap_or(was);
        // the very same thing in both looks
        let same = matches!(was, Was::Node(o) if at(o) == at(live));
        let was = if same { &Was::Same } else { was };
        let key = (at(live), match was { Was::Same => 0, Was::Lost => 1 + usize::from(self.steady), Was::Node(o) => at(o) });
        if let Some(k) = self.known.get_mut(&key).filter(|k| k.clip == clip) {
            k.seen = self.round;
            return k.op.clone();
        }
        let op = Rc::new(self.read_new(live, was, clip));
        self.known.insert(key, Known { clip, op: op.clone(), hold: (live.clone(), was.clone()), seen: self.round });
        op
    }

    /// One thing below another (its child).
    fn below(&mut self, live: RenderNode, old: Option<RenderNode>, was: &Was, clip: Option<graphene::Rect>) -> Rc<Op> {
        let w = match (was, old) {
            (Was::Same, _) => Was::Same,
            (_, Some(o)) => Was::Node(o),
            _ => Was::Lost,
        };
        self.read(&live, &w, clip)
    }

    fn read_new(&mut self, live: &RenderNode, was: &Was, clip: Option<graphene::Rect>) -> Op {
        let kind = live.node_type();
        if kind == Kind::DebugNode && as_::<gsk::DebugNode>(live).is_some_and(|d| d.message() == FLOOR) {
            return Op::Keep(live.clone());
        }
        // what it was, if it was something of this kind; a list with one thing in it is that thing
        let old = match was {
            Was::Node(o) if o.node_type() == kind => Some(o.clone()),
            // (it was on its way already, from a third look: two pictures over each other)
            Was::Node(o) if o.node_type() == Kind::CrossFadeNode && matches!(kind, Kind::TextureNode | Kind::TextureScaleNode | Kind::CairoNode) => Some(o.clone()),
            Was::Node(o) if kind == Kind::ContainerNode => Some(gsk::ContainerNode::new(std::slice::from_ref(o)).upcast()),
            Was::Node(o) if o.node_type() == Kind::ContainerNode => {
                as_::<gsk::ContainerNode>(o).and_then(|c| (0..c.n_children()).map(|i| c.child(i)).find(|x| x.node_type() == kind && near(&x.bounds(), &live.bounds())))
            }
            _ => None,
        };
        let still = matches!(was, Was::Same);
        let was = &match (was, &old) {
            (Was::Same, _) => Was::Same,
            (_, Some(o)) => Was::Node(o.clone()),
            _ => Was::Lost,
        };
        let o = old.as_ref();
        macro_rules! pair {
            ($t:ty) => {
                (as_::<$t>(live).expect("a node is of the type it says"), o.and_then(|o| as_::<$t>(o)))
            };
        }
        // something with one child: it stays as it is when the child does
        macro_rules! around {
            ($child:expr, $make:expr) => {{
                let c: Rc<Op> = $child;
                match &*c {
                    Op::Keep(_) => Op::Keep(live.clone()),
                    Op::Nothing => Op::Nothing,
                    _ => $make(c),
                }
            }};
        }
        match kind {
            Kind::ContainerNode => {
                let (n, o) = pair!(gsk::ContainerNode);
                let all = |c: &gsk::ContainerNode| (0..c.n_children()).map(|i| c.child(i)).collect::<Vec<_>>();
                let (new, old) = (all(n), o.map(all));
                self.list(live, new, old, was, clip)
            }
            Kind::TransformNode => {
                let (n, o) = pair!(gsk::TransformNode);
                let t = n.transform();
                let flat = matches!(t.category(), gsk::TransformCategory::Identity | gsk::TransformCategory::_2dTranslate);
                let clip = clip.filter(|_| flat).map(|c| {
                    let (x, y) = t.to_translate();
                    graphene::Rect::new(c.x() - x, c.y() - y, c.width(), c.height())
                });
                let scale = self.scale;
                if !flat {
                    let (a, b, c, d, ..) = if matches!(t.category(), gsk::TransformCategory::_2d | gsk::TransformCategory::_2dAffine) { t.to_2d() } else { (1.0, 0.0, 0.0, 1.0, 0.0, 0.0) };
                    self.scale *= (a * d - b * c).abs().sqrt();
                }
                let c = self.below(n.child(), o.map(gsk::TransformNode::child), was, clip);
                self.scale = scale;
                around!(c, |c| Op::Move(c, t))
            }
            Kind::ClipNode => {
                let (n, o) = pair!(gsk::ClipNode);
                let r = n.clip();
                let clip = clip.map(|c| c.intersection(&r).unwrap_or_else(graphene::Rect::zero));
                around!(self.below(n.child(), o.map(gsk::ClipNode::child), was, clip), |c| Op::Clip(c, r))
            }
            Kind::RoundedClipNode => {
                let (n, o) = pair!(gsk::RoundedClipNode);
                around!(self.below(n.child(), o.map(gsk::RoundedClipNode::child), was, clip), |c| Op::Round(c, n.clip(), other(&n.clip(), o.map(gsk::RoundedClipNode::clip))))
            }
            Kind::OpacityNode => {
                let (n, o) = pair!(gsk::OpacityNode);
                let (new, old) = (n.opacity(), o.map_or(n.opacity(), gsk::OpacityNode::opacity));
                let c = self.below(n.child(), o.map(gsk::OpacityNode::child), was, clip);
                if matches!(&*c, Op::Keep(_)) && new == old {
                    return Op::Keep(live.clone());
                }
                let (day, night) = if self.dark { (old, new) } else { (new, old) };
                Op::Fade(c, day, night)
            }
            Kind::CrossFadeNode => {
                let (n, o) = pair!(gsk::CrossFadeNode);
                let a = self.below(n.start_child(), o.map(gsk::CrossFadeNode::start_child), was, clip);
                let b = self.below(n.end_child(), o.map(gsk::CrossFadeNode::end_child), was, clip);
                if let (Op::Keep(_), Op::Keep(_)) = (&*a, &*b) {
                    return Op::Keep(live.clone());
                }
                Op::Cross(a, b, n.progress())
            }
            Kind::MaskNode => {
                let (n, o) = pair!(gsk::MaskNode);
                let a = self.below(n.source(), o.map(gsk::MaskNode::source), was, clip);
                let b = self.below(n.mask(), o.map(gsk::MaskNode::mask), was, clip);
                if let (Op::Keep(_), Op::Keep(_)) = (&*a, &*b) {
                    return Op::Keep(live.clone());
                }
                // (a mask is a shape, whatever its colours are)
                let b = if n.mask_mode() == gsk::MaskMode::Alpha { Rc::new(Op::Keep(n.mask())) } else { b };
                Op::Mask(a, b, n.mask_mode())
            }
            Kind::BlurNode => {
                let (n, o) = pair!(gsk::BlurNode);
                around!(self.below(n.child(), o.map(gsk::BlurNode::child), was, None), |c| Op::Blur(c, n.radius()))
            }
            Kind::FillNode => {
                let (n, o) = pair!(gsk::FillNode);
                around!(self.sign(n.child(), o.map(gsk::FillNode::child), was), |c| Op::Fill(c, n.path(), n.fill_rule()))
            }
            Kind::StrokeNode => {
                let (n, o) = pair!(gsk::StrokeNode);
                around!(self.sign(n.child(), o.map(gsk::StrokeNode::child), was), |c| Op::Stroke(c, n.path(), n.stroke()))
            }
            Kind::InsetShadowNode => {
                let (n, o) = pair!(gsk::InsetShadowNode);
                if still && !sunset::moves(n.dx(), n.dy(), n.blur_radius()) {
                    return Op::Keep(live.clone());
                }
                let color = self.colour(Way::Plain, n.color(), o.map(gsk::InsetShadowNode::color), was);
                let new = [n.dx(), n.dy(), n.spread(), n.blur_radius()];
                let was = o.map(|o| (o.outline(), [o.dx(), o.dy(), o.spread(), o.blur_radius()])).filter(|(r, w)| near(r.bounds(), n.outline().bounds()) && (*w != new || other(&n.outline(), Some(*r)).is_some()));
                Op::Shadow(Soft { outline: n.outline(), was, color, dx: n.dx(), dy: n.dy(), spread: n.spread(), blur: n.blur_radius(), inside: true })
            }
            Kind::OutsetShadowNode => {
                let (n, o) = pair!(gsk::OutsetShadowNode);
                if still && !sunset::moves(n.dx(), n.dy(), n.blur_radius()) {
                    return Op::Keep(live.clone());
                }
                let color = self.colour(Way::Plain, n.color(), o.map(gsk::OutsetShadowNode::color), was);
                let new = [n.dx(), n.dy(), n.spread(), n.blur_radius()];
                let was = o.map(|o| (o.outline(), [o.dx(), o.dy(), o.spread(), o.blur_radius()])).filter(|(r, w)| near(r.bounds(), n.outline().bounds()) && (*w != new || other(&n.outline(), Some(*r)).is_some()));
                Op::Shadow(Soft { outline: n.outline(), was, color, dx: n.dx(), dy: n.dy(), spread: n.spread(), blur: n.blur_radius(), inside: false })
            }
            // (everything below has nothing that the light's place changes)
            _ if still => Op::Keep(live.clone()),
            Kind::ColorNode => {
                let (n, o) = pair!(gsk::ColorNode);
                let b = n.bounds();
                // (a small one is a sign: a bar, a dot, a line under a word)
                let small = b.width() * b.height() < 600.0;
                let c = self.surface(n.color(), o.map(gsk::ColorNode::color), was, small);
                Op::Flat(b, c)
            }
            Kind::LinearGradientNode => {
                let (n, o) = pair!(gsk::LinearGradientNode);
                let new = n.color_stops();
                let old = o.map(gsk::LinearGradientNode::color_stops);
                let stops = self.stops(&new, old.as_deref(), was);
                self.stand_on(&stops);
                let both = |new: graphene::Point, old: Option<graphene::Point>| {
                    let old = old.unwrap_or(new);
                    if self.dark { [old, new] } else { [new, old] }
                };
                // (one that lies elsewhere now is not turned: it is where it is)
                let there = o.filter(|o| near(&o.bounds(), &n.bounds()));
                Op::Line(n.bounds(), Line { start: both(n.start(), there.map(gsk::LinearGradientNode::start)), end: both(n.end(), there.map(gsk::LinearGradientNode::end)), stops })
            }
            Kind::RadialGradientNode => {
                let (n, o) = pair!(gsk::RadialGradientNode);
                let new = n.color_stops();
                let old = o.map(gsk::RadialGradientNode::color_stops);
                Op::Glow(n.bounds(), n.center(), [n.hradius(), n.vradius(), n.start(), n.end()], self.stops(&new, old.as_deref(), was))
            }
            Kind::BorderNode => {
                let (n, o) = pair!(gsk::BorderNode);
                let c = std::array::from_fn(|i| self.colour(Way::Plain, n.colors()[i], o.map(|o| o.colors()[i]), was));
                Op::Border(n.outline(), other(&n.outline(), o.map(gsk::BorderNode::outline)), *n.widths(), c)
            }
            Kind::TextNode => {
                let (n, o) = pair!(gsk::TextNode);
                let c = self.colour(Way::Ink, n.color(), o.map(gsk::TextNode::color), was);
                let l = n.glyphs();
                let mut g = pango::GlyphString::new();
                g.set_size(l.len() as i32);
                g.glyph_info_mut().copy_from_slice(&l);
                Op::Text(n.font(), g, c, n.offset())
            }
            // a picture, or something this program has no name for: the same thing in other colours
            _ => match o {
                Some(o) if near(&o.bounds(), &live.bounds()) && !self.same_texture(live, o) => {
                    let Some((old, new)) = self.pictures_of(o, live) else { return Op::Keep(o.clone()) };
                    // (there from the beginning, or painted later in another thread)
                    let came = if self.round > 1 && live.node_type() != Kind::CairoNode { self.p } else { f64::from(u8::from(!self.dark)) };
                    let came = *self.first.entry(at(o)).or_insert(came);
                    if self.dark { Op::Both(old, new, came.min(0.999)) } else { Op::Both(new, old, came.max(0.001)) }
                }
                _ => Op::Keep(live.clone()),
            },
        }
    }

    fn same_texture(&self, a: &RenderNode, b: &RenderNode) -> bool {
        let of = |n: &RenderNode| as_::<gsk::TextureNode>(n).map(gsk::TextureNode::texture).or_else(|| as_::<gsk::TextureScaleNode>(n).map(gsk::TextureScaleNode::texture));
        of(a).is_some_and(|x| of(b) == Some(x))
    }

    /// What a shape is filled with: a plain colour there is a sign.
    fn sign(&mut self, live: RenderNode, old: Option<RenderNode>, was: &Was) -> Rc<Op> {
        match (as_::<gsk::ColorNode>(&live), was) {
            (_, Was::Same) => Rc::new(Op::Keep(live)),
            (Some(n), _) => {
                let old = old.as_ref().and_then(|o| as_::<gsk::ColorNode>(o)).map(gsk::ColorNode::color);
                let c = self.surface(n.color(), old, was, true);
                if matches!(was, Was::Lost) {
                    self.stand_on(&[(0.0, c)]);
                }
                Rc::new(Op::Flat(n.bounds(), c))
            }
            _ => self.below(live, old, was, None),
        }
    }

    /// `sign`: it goes the letters' way if it is lighter by night (against the light, as they are).
    fn surface(&mut self, live: RGBA, old: Option<RGBA>, was: &Was, sign: bool) -> C {
        let c = self.colour(if sign { Way::Ink } else { Way::Surface }, live, old, was);
        let (_, day, night) = self.colours[c];
        if sign && light(&night) <= light(&day) + 0.12 {
            return self.place(Way::Surface, day, night);
        }
        if !sign {
            self.stand_on(&[(0.0, c)]);
        }
        c
    }

    /// The next things lie on this.
    fn stand_on(&mut self, stops: &[(f32, C)]) {
        if stops.iter().all(|(_, c)| self.colours[*c].2.alpha() > 0.9) {
            self.steady = stops.iter().all(|(_, c)| (light(&self.colours[*c].1) - light(&self.colours[*c].2)).abs() < 0.2);
        }
    }

    /// Many things side by side: each with the one it was.
    fn list(&mut self, live: &RenderNode, new: Vec<RenderNode>, old: Option<Vec<RenderNode>>, was: &Was, clip: Option<graphene::Rect>) -> Op {
        let steady = self.steady;
        let near_enough = clip.map(|c| c.inset_r(-AROUND, -AROUND));
        let seen = |n: &RenderNode| near_enough.is_none_or(|c| c.intersection(&n.bounds()).is_some());
        let mut ops: Vec<Rc<Op>> = vec![];
        let mut kept = true;
        let steps: Vec<(Option<usize>, Option<usize>)> = match &old {
            Some(o) => paired(&new, o),
            None => (0..new.len()).map(|i| (Some(i), None)).collect(),
        };
        for (i, j) in steps {
            let o = j.and_then(|j| old.as_ref().map(|o| &o[j]));
            match (i.map(|i| &new[i]), o) {
                (Some(n), o) => {
                    if !seen(n) {
                        kept = false;
                        continue;
                    }
                    let op = self.below(n.clone(), o.cloned(), was, clip);
                    let op = if o.is_none() && old.is_some() && is_surface(n) { Rc::new(Op::Only(self.dark, op)) } else { op };
                    kept &= matches!(&*op, Op::Keep(_));
                    if !matches!(&*op, Op::Nothing) {
                        ops.push(op);
                    }
                }
                // it is not there any more: a surface goes, letters are gone
                (None, Some(o)) if is_surface(o) && seen(o) => {
                    let op = self.read(o, &Was::Same, None);
                    ops.push(Rc::new(Op::Only(!self.dark, op)));
                    kept = false;
                }
                _ => kept = false,
            }
        }
        self.steady = steady;
        if kept {
            return Op::Keep(live.clone());
        }
        if ops.is_empty() { Op::Nothing } else { Op::Group(ops) }
    }

    // --------------------------------------------------------------------------- drawing it

    fn make(&self, op: &Op, m: &Moment) -> Option<RenderNode> {
        let c = |i: &C| &self.now[*i];
        let stops = |l: &[(f32, C)]| l.iter().map(|(x, i)| gsk::ColorStop::new(*x, *c(i))).collect::<Vec<_>>();
        let only = |o: &Rc<Op>| self.make(o, m);
        // how much of the new look is there
        let there = sunset::fallen(if self.dark { m.p } else { 1.0 - m.p }) as f32;
        Some(match op {
            Op::Nothing => return None,
            Op::Keep(n) => n.clone(),
            Op::Group(l) => {
                let l: Vec<RenderNode> = l.iter().filter_map(only).collect();
                gsk::ContainerNode::new(&l).upcast()
            }
            Op::Clip(o, r) => gsk::ClipNode::new(only(o)?, r).upcast(),
            Op::Round(o, r, was) => gsk::RoundedClipNode::new(only(o)?, &was.as_ref().map_or(*r, |w| between(w, r, there))).upcast(),
            Op::Move(o, t) => gsk::TransformNode::new(only(o)?, t).upcast(),
            Op::Fade(o, day, night) => gsk::OpacityNode::new(only(o)?, day + (night - day) * sunset::fallen(m.p) as f32).upcast(),
            Op::Flat(r, i) => gsk::ColorNode::new(c(i), r).upcast(),
            Op::Line(r, l) => {
                let t = sunset::fallen(m.p) as f32;
                let p = |[a, b]: &[graphene::Point; 2]| graphene::Point::new(a.x() + (b.x() - a.x()) * t, a.y() + (b.y() - a.y()) * t);
                gsk::LinearGradientNode::new(r, &p(&l.start), &p(&l.end), &stops(&l.stops)).upcast()
            }
            Op::Glow(r, at, [h, v, a, b], l) => gsk::RadialGradientNode::new(r, at, *h, *v, *a, *b, &stops(l)).upcast(),
            Op::Shadow(s) => {
                let mut at = [s.dx, s.dy, s.spread, s.blur];
                let mut outline = s.outline;
                if let Some((o, was)) = &s.was {
                    at = std::array::from_fn(|i| was[i] + (at[i] - was[i]) * there);
                    outline = between(o, &s.outline, there);
                }
                let [dx, dy, spread, blur] = at;
                let (dx, dy, blur, strong) = m.cast.shadow(dx, dy, blur);
                let c = c(&s.color);
                let c = c.with_alpha(c.alpha() * strong);
                if s.inside {
                    gsk::InsetShadowNode::new(&outline, &c, dx, dy, spread, blur).upcast()
                } else {
                    gsk::OutsetShadowNode::new(&outline, &c, dx, dy, spread, blur).upcast()
                }
            }
            Op::Border(o, was, w, l) => gsk::BorderNode::new(&was.as_ref().map_or(*o, |p| between(p, o, there)), w, &std::array::from_fn(|i| *c(&l[i]))).upcast(),
            Op::Text(f, g, i, at) => gsk::TextNode::new(f, g, c(i), at)?.upcast(),
            Op::Fill(o, p, r) => shaped(&only(o)?, |s| s.push_fill(p, *r))?,
            Op::Stroke(o, p, l) => shaped(&only(o)?, |s| s.push_stroke(p, l))?,
            Op::Mask(a, b, how) => gsk::MaskNode::new(only(a)?, only(b)?, *how).upcast(),
            Op::Cross(a, b, t) => match (only(a), only(b)) {
                (Some(a), Some(b)) => gsk::CrossFadeNode::new(a, b, *t).upcast(),
                (Some(a), None) => gsk::OpacityNode::new(a, 1.0 - t).upcast(),
                (None, Some(b)) => gsk::OpacityNode::new(b, *t).upcast(),
                _ => return None,
            },
            Op::Blur(o, r) => gsk::BlurNode::new(only(o)?, *r).upcast(),
            Op::Both(day, night, came) => {
                // (one that came on the way starts there)
                let t = if self.dark { sunset::rise(*came, 1.0, m.p) } else { sunset::rise(0.0, *came, m.p) };
                gsk::CrossFadeNode::new(day, night, t as f32).upcast()
            }
            Op::Only(night, o) => {
                let a = if *night { sunset::rise(0.42, 1.0, m.p) } else { 1.0 - sunset::rise(0.0, 0.58, m.p) };
                if a <= 0.001 {
                    return None;
                }
                let n = only(o)?;
                if a >= 0.999 { n } else { gsk::OpacityNode::new(n, a as f32).upcast() }
            }
        })
    }
}

/// A shape filled with something. (Not with `FillNode::new` and `StrokeNode::new`: in gsk4 0.10 each
/// node they make is never freed, and here that would be every sign on the page in every frame.)
fn shaped(with: &RenderNode, push: impl FnOnce(&gtk::Snapshot)) -> Option<RenderNode> {
    let s = gtk::Snapshot::new();
    push(&s);
    s.append_node(with);
    s.pop();
    s.to_node()
}

/// Which new thing was which old one: (new, old), in their order. Mostly there are as many of the
/// same kinds; else the longest row of things that go together.
fn paired(new: &[RenderNode], old: &[RenderNode]) -> Vec<(Option<usize>, Option<usize>)> {
    let kinds = |l: &[RenderNode]| l.iter().map(|n| (n.node_type(), n.bounds())).collect::<Vec<_>>();
    let (a, b) = (kinds(new), kinds(old));
    let all = || (0..new.len()).map(|i| (Some(i), Some(i))).collect();
    if a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.0 == y.0) {
        return all();
    }
    let (n, m) = (a.len(), b.len());
    if n * m > 90_000 {
        return (0..n).map(|i| (Some(i), (i < m && a[i].0 == b[i].0).then_some(i))).collect();
    }
    let good = |i: usize, j: usize| if a[i].0 != b[j].0 { 0u32 } else if near(&a[i].1, &b[j].1) { 3 } else { 1 };
    let mut best = vec![0u32; (n + 1) * (m + 1)];
    let w = m + 1;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let g = good(i, j);
            let with = if g > 0 { g + best[(i + 1) * w + j + 1] } else { 0 };
            best[i * w + j] = with.max(best[(i + 1) * w + j]).max(best[i * w + j + 1]);
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < n || j < m {
        let g = if i < n && j < m { good(i, j) } else { 0 };
        if g > 0 && best[i * w + j] == g + best[(i + 1) * w + j + 1] {
            out.push((Some(i), Some(j)));
            i += 1;
            j += 1;
        } else if j < m && (i == n || best[i * w + j] == best[i * w + j + 1]) {
            out.push((None, Some(j)));
            j += 1;
        } else {
            out.push((Some(i), None));
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(grey: u8) -> RenderNode {
        let t = gtk::gdk::MemoryTexture::new(1, 1, gtk::gdk::MemoryFormat::R8g8b8a8, &gtk::glib::Bytes::from_owned(vec![grey, grey, grey, 255]), 4);
        gsk::TextureNode::new(&t, &graphene::Rect::new(0.0, 0.0, 50.0, 50.0)).upcast()
    }

    /// How much of the night's picture is there.
    fn night(n: &RenderNode) -> f32 {
        n.downcast_ref::<gsk::CrossFadeNode>().expect("both pictures").progress()
    }

    #[test]
    fn a_picture_painted_again_on_the_way_does_not_go_back() {
        let (old, day, again) = (painted(20), painted(230), painted(231));
        let mut r = Relight::new(Some(old.clone()), [Look::Night, Look::Day], None, None, 1.0);
        let at = |p: f64| Moment { p, tone: Tone::Sun, cast: sunset::cast(sunset::now(), false) };
        r.draw(&old, at(1.0));
        assert!(night(&r.draw(&day, at(0.8))) > 0.99, "it starts where it comes");
        let before = night(&r.draw(&day, at(0.4)));
        assert!(before > 0.05 && before < 0.95, "{before}");
        assert_eq!(night(&r.draw(&again, at(0.4))), before);
        assert!(night(&r.draw(&again, at(0.0))) < 0.01);
    }
}
