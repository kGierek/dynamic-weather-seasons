//! The prints of shoes near the camera. For more than a dent the small picture's points are too coarse, so
//! there it says each print in words, and the pass draws the sole ([`super::super::patch`]): some of the points about
//! one say which of those on their patch of ground it is, and where that lies, how it is turned and of which shoe it is
//! is in the picture's last rows, farther off than it is used. The pass has the outlines and the treads of the soles, and
//! what makes each print another one: how its edge is torn, whether the heel or the toes went in deeper and how much is
//! seen of the tread goes by the place of the print, and by how much new snow is in it. All that is put in for a picture
//! that is handed over, and taken out again: kept is only the dent, as it is seen from farther off.
//!
//! On a vehicle the points of its tile name those there, hands as well, and say their places on it ([`Mark`]).

use std::collections::HashMap;
use std::sync::Arc;

use super::{Line, STEP, THIN_THERE, Whose, coats, pressed_at};

/// The line of a sole has this for the first number of its `tread`, with RIGHT for a right one, and the number of the shoe ([`shoe`]) for the second. Its
/// middle is that of the sole.
pub(super) const SOLE: u16 = 4;
pub(super) const RIGHT: u16 = 1;
/// A hand's on a vehicle has this instead, with RIGHT for the right one, and for its `pass` how it lay ([`Pose`]). Its middle is the knuckle of the middle finger.
pub(super) const HAND: u16 = 8;
/// A paw's or a hoof's has this instead, and its size in the two lowest bits ([`paw_of`]).
pub(super) const PAW: u16 = 16;
/// So many kinds of soles there are, from the thinnest shoe to a boot, each in so many lengths: by the second divided by the first less the
/// third for each (m).
pub(super) const KINDS: u16 = 4;
pub(super) const SIZES: u16 = 8;
const LENGTHS: [f32; 3] = [0.5625, 2.6786, 0.12344];
/// So far from the camera they are said (m), and looked at again once it went on by the second or after the
/// third (ms). How high it is over them counts only from the last on (m): so nothing is another one by how it sways.
/// A print is some pixels long there and one or two high, so hardly anything is seen of it when it changes from the points' dent to the pass' sole.
pub(super) const FAR: f32 = 28.0;
const ON: f32 = 0.75;
const AGAIN: u64 = 400;
/// Within so long (ms) of the last look only once it went on by so much (m).
const FAST: (u64, f32) = (100, 2.25);
const NEAR_BY: f32 = 4.0;
/// Of more than so many only the nearest are.
const MOST: usize = 2000;

/// The points of a patch on its side, how many patches before they are counted from the first again, and how
/// many prints one has: as many as a green can say. The pass has these numbers too. Of the prints about a place it draws the four
/// with the highest numbers. Those on hard ground have the odd ones and all others the even ones, as long as there are any left of these.
const PATCH: usize = 16;
const PATCHES: usize = 32;
const NAMES: usize = 64;
/// The words of each: two points for a print, eight patches in a row, in the last of the rows.
const WORDS: usize = 2;
/// One on a vehicle has so many: a row below its tile for each.
pub(super) const MARK_WORDS: usize = 4;
pub(super) const ROWS: usize = PATCHES * PATCHES * NAMES * WORDS / super::NEAR_SIDE;
/// Of a word the lowest bits, so many, are not for the place: a print is off by up to 5 mm, the same way as long as it lies there.
/// How new snow fills it has so many steps.
const LOW: u16 = 256;
const FULL: f32 = 15.0;
/// The player's prints are clear while they are new. Those of others are as full as that from the start, by who it is up to so many steps more.
const NOT_NEW: u16 = 1;
const LIGHTER: u16 = 3;
/// Where a sole of 0.3 m is seen: about a line from so far behind its middle to so far ahead of it, as wide to each side as this at the one
/// and at the other end, with all its edge may be torn and its toes drawn out by. A paw has the last of these about it.
const LINE: [f32; 2] = [-0.105, 0.112];
const WIDE: [f32; 2] = [0.057, 0.0767];
const TORN: f32 = 0.011;
/// Farther off a print loses its tread, and from 13 m from the camera on it is wider by so much (m). Here each is taken to be that wide wherever the camera is: which
/// ones there is room for would go by that else, and as it moves some would come and others go.
const WIDER: f32 = 0.010;
/// Where it is not said it is a dent of the small picture: about a line through it that is such a part of it long, half as wide as the second (m), and so deep, less by the
/// last of all that new snow fills. So it takes as much of the light on the whole, and looks as long and as wide, as what the pass draws near by.
const DENT: [f32; 4] = [0.9, 0.045, 0.9, 0.6];
/// Each is said up to a distance of its own, up to so much (m) nearer than the farthest, one that is worn out up to the second: so there is no line up to which they are, and what is
/// larger changes farther off.
const UP_TO: [f32; 2] = [6.0, 1.5];
/// Which ones there is room for is worked out for so much more ground about these (m), and for those that are dents yet, too: so it stays the same as the camera moves.
const BEYOND_THEM: f32 = 2.0;
/// How far its farthest place is from its middle, and the farthest point that names it (m).
const REACHES: f32 = 0.33;
/// A pixel looks for names at six points: the one it is nearest to, the next ones on both sides along the row and along the column, and across
/// the one it is nearest to. So what it finds goes by which quarter of a point's square it is in. These are the quarters where a point's name is
/// found, of the six by six from two before its own two on, by rows of bits.
const FOUND: u64 = 0b001100_011110_111111_111111_011110_001100;
/// It looks only where one of the four nearest says anything but that all the snow is there: so those about a print that name none say that it is
/// pressed, though by so little that nothing is seen of it.
pub(super) const PRESSED: u16 = 30 << 11 | coats::EVEN;
/// So many points each way can name one, and so many quarters they reach.
const POINTS: usize = 9;
const QUARTERS: usize = POINTS * 2 + 4;
type Quarters = [u32; QUARTERS];
/// One that is laid out is left out if there is no point left to name it in more than such a part of it: the prints on it have trodden it over.
const LOST: u32 = 12;
/// Nor is one that would make more names than this in some quarter: the pass draws no more there, and one of them would be cut off straight.
const DRAWN: u8 = 4;
/// How thin the snow is on hard ground, in the pass' steps, for each choice of its strength ([`super::super::strengths`]): there a print goes through
/// to the ground, the sooner the more steps it is; with 0 of them it is a dent as everywhere else.
const THIN: [u32; 8] = [7, 6, 5, 4, 3, 2, 0, 0];
/// How firm such a print was trodden on the whole, as the pass has it: at the least and how much more by chance, and how much less as new snow fills it; and how much less where
/// the snow is in lumps, at the least, by chance, and as new snow fills it. The chances are the fractions of a number that goes by where it is, times these.
const FIRM: [f32; 6] = [0.50, 0.36, 0.46, 0.05, 0.15, 0.06];
const CHANCES: [f64; 4] = [112.0, 48.0, 1.6180, 2.6180];
/// Where it is not said it is a line of thinner snow in the points of the small picture, as long as a [`DENT`]: so much of the cover is gone in its middle, how much more the
/// firmer it is, and that for each step of [`THIN`]; and up to so far off (m). So it is as dark on the whole as what the pass draws near by.
const GONE: [f32; 4] = [0.33, 0.44, 0.045, 0.125];
/// Some are drawn out at the toe or at the heel, where the foot slid. By which part goes by the fraction of the first of its words (of 65536) times the first of these, as nothing else in them
/// stays the same while new snow fills it: that is taken as many times as the second says, less the third (on hard ground, which may be slippery, less the fourth), and it is no more than the
/// last. What is farther from the middle than [`SLIDES_FROM`] (m, for a shoe of 0.3 m) is taken to be nearer to there by that part: so a print gets up to 8 cm longer. Which end it is goes by
/// the lowest bit of its place. (Four times the points of a patch go into the first of them, as a picture may begin at every fourth.)
const SLIDES: [f32; 5] = [172.0, 3.0, 2.4, 2.1, 0.55];
const SLIDES_FROM: f32 = 0.085;
/// Where many trod on it since a print is worn out: it is up to four soles laid over each other, each with its tread, and how many and how far apart goes by the length its words name. That
/// is said by so much new snow in it, which one that is not worn never has. The pass lays them in the same way ([`Over`]).
const WORN: u16 = 14;
/// Each place on it is taken to be so much nearer to its middle than it is, ahead and aside: so its soles are larger than a print. All else is for a shoe of 0.3 m (m), and that times the
/// number of its length where a larger one has more.
const LARGER: [f32; 2] = [0.90, 0.82];
/// Two lie side by side, a right one and a left one: turned by up to half the first of these to each side, by chance, and each so far ahead or back of its middle (at the least, and how much
/// more or less by half of that) and so far aside.
const BESIDE: [f32; 5] = [0.5, 0.005, 0.013, 0.0085, 0.005];
/// From this number of a length on two more lie on them that go back, of the shoe that is as thick as that one is thin: turned in the same way, each so far ahead or back and so far aside, and both
/// together off by up to half as much as the last two say.
const BACK: (f32, [f32; 5]) = (3.5, [0.9, 0.010, 0.0075, 0.14, 0.08]);
/// What is by chance goes by the fractions of the first of its words times these, in the same way as [`SLIDES`]: so they lie as they did while there get more of them.
const LIES_BY: [f32; 3] = [412.0, 652.0, 820.0];
/// In the points of the pictures its edge is so much farther in, as lumps stand in it that they do not show (m, for a shoe of 0.3 m), and it is pressed so deep. Where the snow is thin its edge
/// is as much farther in as the third, and that gets thicker by the last for each m beyond it. So it is as dark on the whole as what the pass draws near by.
const AFAR: [f32; 4] = [0.022, 0.74, 0.025, 4.6];
/// So far from its middle anything is of one that is worn out or drawn out (m), instead of [`REACHES`].
const REACHES_ON: f32 = 0.40;
/// The treads the pass has for each kind, first for the lengths with an even number and then for the others: how close the grooves are ahead (0: none) and across, how far they
/// slant and how far each row is moved on, and whether there are rings below the ball. (A heel has those of the next kind or of the one before, by the next bit of the length.)
#[cfg(test)]
const TREADS: [[u32; 8]; 5] = [[0, 5, 4, 2, 10, 4, 3, 3], [0, 0, 0, 5, 0, 9, 0, 7], [0, 0, 11, 0, 0, 0, 6, 3], [0, 0, 0, 8, 0, 0, 0, 5], [0, 1, 0, 0, 0, 0, 0, 0]];
/// The outline of a sole of 0.3 m for the thinnest one and what each kind has more: how wide it is at the waist, and how it gets wider to both sides of that.
const WAIST: [f32; 2] = [0.028, 0.024];
const WIDENS: [f32; 2] = [10.6, -0.9];
/// A hand as the pass draws it, from the knuckle of its middle finger: ahead, and to the side of its thumb (m). Each finger from the index on: where
/// its knuckle is, how long it is from there on, and half its width. A print is wider than what made it, as the snow gives way: these are as wide as that is at its edge.
const FINGERS: [[f32; 4]; 4] = [[-0.004, 0.0235, 0.085, 0.0179], [0.0, 0.0015, 0.094, 0.0179], [-0.005, -0.0195, 0.088, 0.0173], [-0.015, -0.0385, 0.069, 0.0157]];
/// Its thumb begins near the wrist with its ball, which gets narrower by the last of these for each m, down to the one before that. (On the whole the pass takes it as half as wide as the next one.)
const THUMB: [f32; 6] = [-0.066, 0.017, 0.094, 0.0275, 0.0190, 0.16];
#[cfg(test)]
const THUMB_WIDE: f32 = 0.022;
/// So far beyond the tip of a finger it reaches (m).
const BEYOND: f32 = 0.0075;
/// At which angles they may lie, the thumb as the last: from the first on by the second for each of eight steps, and by a quarter of that for each step of how long they are (degrees, to the
/// side of the thumb).
const ANGLES: [[f32; 2]; 5] = [[-9.0, 5.0], [-13.0, 3.5], [-24.0, 4.0], [-44.0, 6.6], [9.0, 7.4]];
/// Which part of a finger and of the thumb lies there: the least of four, and how much more for each.
const LIES: [[f32; 2]; 2] = [[0.46, 0.18], [0.64, 0.12]];
/// The palm is two lines up to where the fingers part, each from and to, and both half as wide as the next one. They go over into each other so far from where they meet, and into the
/// fingers by the last.
const PALM: [[f32; 4]; 2] = [[-0.008, -0.0265, -0.066, -0.0205], [-0.002, 0.0095, -0.065, 0.0045]];
const PALM_WIDE: f32 = 0.0262;
const MELTS: [f32; 2] = [0.020, 0.007];
/// How large a hand is: the smallest of four, and how much more for each.
const HANDS: [f32; 2] = [0.88, 0.06];
/// How high the wrist is over the tips of the fingers of one that leans on the heel of his hand alone, and how much higher for each step from there to the
/// tips alone (m). One whose wrist is lower than the last hangs on to an edge by them.
const LEANS: [f32; 3] = [-0.015, 0.0135, -0.04];
/// A paw is round, half as wide as the first of these, and for each size so much more than the last (of 0.3 m, as long as the shoe is
/// that its words say: the last two sizes have a longer one). The hips of an animal with the next one's are so high at least (m).
const PAWS: [f32; 2] = [0.02, 0.017];
const PAW_AS: [u16; 2] = [4, 7];
const TALL: [f32; 3] = [0.35, 0.9, 1.15];
/// Once new snow has filled so much of one it is gone, as it is too small to say how full it is.
const PAW_GONE: f32 = 0.6;
/// How new snow fills a print on a vehicle has so many steps.
const FILLED: f32 = 31.0;

/// A print as it is said: its middle in points from the origin of the world (east, north), which way it points,
/// which shoe it is of, or how large a paw's it is, whether it is a right one, how much new snow is in it (up to [`FULL`]), and how far its
/// dent goes from its line (m), which is half so long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sole {
    mid: [f64; 2],
    ahead: [f32; 2],
    shoe: u16,
    right: bool,
    full: u16,
    paw: bool,
    /// It is laid out with the pavement ([`super::ruts`]): nobody about left it.
    laid: bool,
    /// It lies on a street or on a pavement.
    hard: bool,
    /// How far below the camera it is (m), or 0 ([`NEAR_BY`]).
    below: f32,
    /// Which part of [`UP_TO`] nearer it is said.
    nearer: f32,
}

/// The number of a shoe with such a sole ([`KINDS`]) and so long ([`SIZES`]).
pub(super) fn shoe(kind: u16, size: u16) -> u16 {
    kind.min(KINDS - 1) | size.min(SIZES - 1) << 2
}

/// Whether it is one of the longer half.
#[cfg(test)]
pub(super) fn is_large(shoe: u16) -> bool {
    shoe >> 2 >= SIZES / 2
}

/// How long it is (m).
pub(super) fn long(shoe: u16) -> f32 {
    let [all, by, less] = LENGTHS;
    all / (by - less * f32::from(shoe >> 2))
}

/// The kind of an animal's print, by how high its hips are over its feet (m).
pub(super) fn paw_of(hips: f32) -> u16 {
    PAW | TALL.iter().filter(|t| hips >= **t).count() as u16
}

impl Sole {
    /// Of a line, if it is one; `full`: how much new snow is in it.
    pub(super) fn of(l: &Line, full: f32) -> Option<Sole> {
        let d = [l.b[0] - l.a[0], l.b[1] - l.a[1]];
        let long = d[0].hypot(d[1]);
        let (paw, least) = (l.is_paw(), least(l));
        // Full is what no shoe's print is that is still said: that stands for a paw. It has no dent.
        (l.is_sole() && long > 0.0 && !(paw && full >= PAW_GONE)).then(|| Sole {
            mid: [0, 1].map(|i| (f64::from(l.a[i]) + f64::from(l.b[i])) * 0.5 / f64::from(STEP)),
            ahead: d.map(|v| v / long),
            shoe: if paw { l.tread[0] & 3 } else { l.tread[1] },
            right: l.tread[0] & RIGHT != 0,
            full: if paw { FULL as u16 } else { least + (full.clamp(0.0, 1.0) * (FULL - f32::from(least))).round() as u16 },
            paw,
            laid: false,
            hard: false,
            below: 0.0,
            nearer: (l.a[0].to_bits() ^ l.a[1].to_bits().rotate_left(9)).wrapping_mul(0x9E37_79B1) as f32 / u32::MAX as f32,
        })
    }

    /// Of the shoe with this number that points `ahead` at a place of the ground (points from the middle of the map).
    pub(super) fn laid(mid: [f64; 2], ahead: [f32; 2], right: bool, shoe: u16, full: f32, nearer: f32) -> Sole {
        let full = (full.clamp(0.0, 1.0) * FULL).round() as u16;
        Sole { mid, ahead, shoe, right, full, paw: false, laid: true, hard: true, below: 0.0, nearer }
    }

    pub(super) fn is_worn(&self) -> bool {
        !self.paw && self.full == WORN
    }

    /// So far from its middle is all of its dent (m).
    pub(super) fn dented(&self) -> f32 {
        if self.is_worn() { REACHES_ON + 0.1 } else { DENTED }
    }

    /// So far from its middle it may be seen (m), if it is drawn out by such a part ([`SLIDES`]).
    fn reaches(&self, slid: f32) -> f32 {
        if self.is_worn() || slid != 0.0 { REACHES_ON } else { REACHES }
    }

    /// By which part it is drawn out where the foot slid, in a picture whose first point is there ([`SLIDES`]): more than 0 at its toe, less at its heel.
    fn slid(&self, from: [f64; 2]) -> f32 {
        if self.paw || self.is_worn() {
            return 0.0;
        }
        let ([x, _], [by, times, less, hard, most]) = (self.words(from), SLIDES);
        let chance = (f64::from(x) / 65536.0 * f64::from(by)).fract() as f32;
        let part = (chance * times - if self.hard { hard } else { less }).clamp(0.0, most);
        if x & LOW == 0 { part } else { -part }
    }

    /// The same with fewer soles, if it is worn out and laid out.
    fn fewer(&self) -> Option<Sole> {
        let size = [3, 0].into_iter().find(|size| self.is_worn() && self.laid && *size < self.shoe >> 2)?;
        Some(Sole { shoe: shoe(self.shoe & 3, size), ..*self })
    }

    /// How its soles lie, if it is worn out, in such a picture.
    pub(super) fn over(&self, from: [f64; 2]) -> Option<Over> {
        self.is_worn().then(|| {
            let x = f64::from(self.words(from)[0]) / 65536.0;
            Over { size: f32::from(self.shoe >> 2), kind: self.shoe & 3, by: 0.3 / long(self.shoe), chance: LIES_BY.map(|by| (x * f64::from(by)).fract() as f32 - 0.5) }
        })
    }

    /// How firm it was trodden (0 to 1), in a picture whose first point is there ([`FIRM`]).
    pub(super) fn firm(&self, from: [f64; 2]) -> f32 {
        let [x, y] = self.words(from).map(|w| f64::from(w) / 65536.0);
        let at = x * CHANCES[0] + y * CHANCES[1];
        let [lumps, chance] = [CHANCES[2], CHANCES[3]].map(|by| (at * by).fract() as f32);
        let old = if self.is_worn() { 0.0 } else { f32::from(self.full) / FULL };
        (FIRM[0] + FIRM[1] * chance - FIRM[2] * old - FIRM[3] - FIRM[4] * lumps - FIRM[5] * old).max(0.0)
    }

    /// The number of the shoe its words have.
    fn as_shoe(&self) -> u16 {
        if self.paw { shoe(0, PAW_AS[usize::from(self.shoe >> 1)]) } else { self.shoe }
    }

    /// Of a paw so large (0 to 3), in the same way.
    pub(super) fn laid_paw(mid: [f64; 2], ahead: [f32; 2], size: u16, nearer: f32) -> Sole {
        Sole { paw: true, right: size & RIGHT != 0, shoe: size, full: FULL as u16, ..Sole::laid(mid, ahead, false, 0, 0.0, nearer) }
    }

    /// The same, so far below the camera (m).
    pub(super) fn below(self, by: f32) -> Sole {
        Sole { below: if by > NEAR_BY { by } else { 0.0 }, ..self }
    }

    /// The same on such ground.
    pub(super) fn on(self, hard: bool) -> Sole {
        // (Only one that is worn out has so much snow in it.)
        let full = self.full - u16::from(!self.paw && self.full == WORN);
        Sole { hard, full, ..self }
    }

    /// The same worn out, and so large by then (one of [`SIZES`]), or not.
    pub(super) fn worn(self, size: Option<u16>) -> Sole {
        match size.filter(|_| !self.paw) {
            Some(size) => Sole { full: WORN, shoe: shoe(self.shoe & 3, size.min(SIZES - 1)), right: false, ..self },
            None => self.on(self.hard),
        }
    }

    /// What a point of the small picture has that is so far ahead of its middle and to its left (m), where it is said by no word: how it is pressed ([`dent`]), or how much is left of
    /// `thin` snow on hard ground, if it is so `firm` ([`through`]). `over`: how its soles lie, if it is worn out.
    pub(super) fn leaves(&self, at: [f32; 2], thin: Option<(f32, u32)>, over: Option<&Over>) -> u8 {
        if let Some(over) = over {
            let [edge, deep, edge_thin, soft] = AFAR;
            // Beyond its edge (m).
            let off = |edge: f32| edge / over.by - over.inside(at);
            return if thin.is_some() { ((THIN_THERE + off(edge_thin) * soft).clamp(0.05, 1.0) * 255.0) as u8 } else { pressed_at(off(edge), deep) };
        }
        let left = 1.0 - f32::from(self.full) / FULL;
        thin.map_or_else(|| dent(self.shoe, at, left), |(firm, thin)| through(self.shoe, at, firm, thin))
    }

    /// Whether its dent is there: so far ahead of its middle, and to its left (m).
    fn dents(&self, at: [f32; 2], over: Option<&Over>) -> bool {
        !self.paw && if over.is_some() { self.leaves(at, Some((1.0, 0)), over).min(self.leaves(at, None, over)) } else { dent(self.shoe, at, 1.0) } < 255
    }

    /// How far ahead of its middle and to its left a point of a picture is, which has its middle there (m).
    fn lies(&self, point: [i64; 2], mid: [f64; 2]) -> [f32; 2] {
        let p = [(point[0] as f64 - mid[0]) as f32 * STEP, (mid[1] - point[1] as f64) as f32 * STEP];
        [p[0] * self.ahead[0] + p[1] * self.ahead[1], p[1] * self.ahead[0] - p[0] * self.ahead[1]]
    }

    /// Whether it is said to a camera over this place.
    fn is_said(&self, p: [f32; 2]) -> bool {
        self.off(p) < FAR - self.nearer * UP_TO[usize::from(self.is_worn())]
    }

    /// How far from a camera over this place it is (m).
    pub(super) fn off(&self, p: [f32; 2]) -> f32 {
        let d = [0, 1].map(|i| (self.mid[i] * f64::from(STEP) - f64::from(p[i])) as f32);
        d[0].hypot(d[1]).hypot(self.below)
    }

    /// Its words on a picture from this point of the ground (west, north; in points): where it is on its patch, first
    /// to the east, then to the south, and in the lowest bits of the first one its turn and the kind of its sole, of the second all else.
    fn words(&self, from: [f64; 2]) -> [u16; WORDS] {
        let turn = f64::from(self.ahead[1]).atan2(f64::from(self.ahead[0])) / std::f64::consts::TAU;
        let (shoe, size) = (self.as_shoe(), self.as_shoe() >> 2);
        let low = |full: u16| [(shoe & 3) << 6 | (turn * 64.0).round().rem_euclid(64.0) as u16, size >> 1 << 6 | full << 2 | (size & 1) << 1 | u16::from(self.right)];
        let at = [self.mid[0] - from[0], from[1] - self.mid[1]].map(|v| v / PATCH as f64 * 65536.0);
        // Those bits are taken for some of the way, too; as new snow fills it nothing jumps.
        let (is, usual) = (low(self.full), low(FULL as u16 / 2));
        [0, 1].map(|i| (((at[i] - f64::from(usual[i])) / f64::from(LOW)).round() as i64 * i64::from(LOW)) as u16 | is[i])
    }

    /// In which quarters of the points' squares it is seen, in rows of bits: the first ones are three before the square of the point `first`. `mid`: where its
    /// middle is, counted from there and in points, east and south; `over`: how its soles lie, if it is worn out. And the first and the last column and row of those. `slid`: how it is
    /// drawn out ([`Sole::slid`]).
    fn seen_in(&self, mid: [f32; 2], slid: f32, over: Option<&Over>) -> (Quarters, [[usize; 2]; 2]) {
        let ([ax, ay], by) = ([self.ahead[0], -self.ahead[1]], 0.3 / long(self.as_shoe()) * STEP);
        let more = WIDER;
        let ([back, on], [heel, toes]) = if self.paw { ([0.0; 2], [PAWS[0] + PAWS[1] * f32::from(self.shoe) + TORN; 2]) } else { (LINE, WIDE) };
        let grows = if self.paw { 0.0 } else { (toes - heel) / (on - back) };
        // (A foot that slid went on beyond that.)
        let longer = (0.15 + TORN - SLIDES_FROM) * slid.abs() / (1.0 - slid.abs());
        let (back, on) = (back - if slid < 0.0 { longer } else { 0.0 }, on + if slid > 0.0 { longer } else { 0.0 });
        // Of each sole how far ahead of its middle and to its side a place is: at the print's middle, and how much farther for each point to the east and to the south.
        let plain = [[0.0, ax * by, ay * by], [0.0, ay * by, -ax * by]];
        let soles = over.map_or([Some(plain), None, None, None], |o| o.soles().map(|sole| {
            sole.map(|sole| sole.map(|[at, ahead, left]| [at, (ahead * ax + left * ay) * by, (ahead * ay - left * ax) * by]))
        }));
        let (mut rows, mut ends) = ([0u32; QUARTERS], [[QUARTERS - 1, 0]; 2]);
        for [s, l] in soles.into_iter().flatten() {
            let wide = heel.max(toes) + more;
            // Between which columns, or rows, each of the two is no more than that (of the points from its middle on).
            let of = |a: usize, b: usize| {
                let turned = s[a] * l[b] - s[b] * l[a];
                let ([x0, x1], [y0, y1]) = ([back - wide - s[0], on + wide - s[0]], [-wide - l[0], wide - l[0]]);
                let all = [(x0, y0), (x0, y1), (x1, y0), (x1, y1)].map(|(x, y)| (x * l[b] - y * s[b]) / turned);
                [all.iter().fold(f32::MAX, |a, b| a.min(*b)), all.iter().fold(f32::MIN, |a, b| a.max(*b))]
            };
            let place = |[lo, hi]: [f32; 2], mid: f32| [lo, hi].map(|v| (((v + mid) * 2.0) as i32 + 3).clamp(0, QUARTERS as i32 - 1) as usize);
            let ([left, right], [first, last]) = (place(of(1, 2), mid[0]), place(of(2, 1), mid[1]));
            ends = [[ends[0][0].min(left), ends[0][1].max(right)], [ends[1][0].min(first), ends[1][1].max(last)]];
            for (k, row) in rows.iter_mut().enumerate().take(last + 1).skip(first) {
                let y = (k as f32 - 3.0) * 0.5 + 0.25 - mid[1];
                for n in left..=right {
                    let x = (n as f32 - 3.0) * 0.5 + 0.25 - mid[0];
                    let [ahead, aside] = [s, l].map(|v| v[0] + v[1] * x + v[2] * y);
                    let at = ahead.clamp(back, on);
                    let off = ((ahead - at).powi(2) + aside * aside).max(1e-12).sqrt();
                    // How far that quarter goes towards it from its middle.
                    let [u, v] = [1, 2].map(|i| (ahead - at) * s[i] + aside * l[i]);
                    *row |= u32::from(off * (off - heel - (at - LINE[0]).clamp(0.0, LINE[1] - LINE[0]) * grows - more) < (u.abs() + v.abs()) * 0.25) << n;
                }
            }
        }
        (rows, ends)
    }

    /// Whether anything of it would be seen in these quarters, which have no name for it: a hole or an edge that is cut off straight. `mid`, `slid` and `over` as there.
    fn is_cut(&self, left: &Quarters, mid: [f32; 2], slid: f32, over: Option<&Over>) -> bool {
        let [ax, ay] = [self.ahead[0], -self.ahead[1]].map(|v| v * STEP);
        let is_in = |x: f32, y: f32| {
            let at = [x * ax + y * ay, x * ay - y * ax];
            let sided = [drawn_in(at[0], slid, self.as_shoe()), if self.right { -at[1] } else { at[1] }];
            let inside = over.map_or_else(|| if self.paw { (PAWS[0] + PAWS[1] * f32::from(self.shoe)) * long(self.as_shoe()) / 0.3 - at[0].hypot(at[1]) } else { in_sole(sided[0], sided[1], self.shoe) }, |o| o.inside(at));
            inside > -TORN
        };
        left.iter().enumerate().any(|(k, row)| (0..QUARTERS).filter(|n| row >> n & 1 != 0).any(|n| {
            let [x, y] = [(n, mid[0]), (k, mid[1])].map(|(i, mid)| (i as f32 - 3.0) * 0.5 - mid);
            (0..9).any(|i| is_in(x + 0.05 + 0.2 * (i % 3) as f32, y + 0.05 + 0.2 * (i / 3) as f32))
        }))
    }
}

/// How the soles of a print lie that is worn out: how many there are by the number of its length, of which kind the first two are, how much longer than it they are said to be, and what is by
/// chance ([`LIES_BY`]).
#[derive(Clone, Copy, Debug)]
pub(super) struct Over {
    size: f32,
    kind: u16,
    by: f32,
    chance: [f32; 3],
}

/// Of a left sole of 0.3 m how far ahead of its middle and to its left a place is: at the print's middle, and how much farther for each m ahead there and to the left (of a shoe as long).
type Lies = [[f32; 3]; 2];

impl Over {
    /// Its soles: two side by side, the left one and the right one, and the two that go back.
    fn soles(&self) -> [Option<Lies>; 4] {
        let ([a, b, c], size, [along, across]) = (self.chance, self.size, LARGER);
        let first = |side: f32| {
            let [turned, on, on_by, aside, aside_by] = BESIDE;
            Some([[side * size * (on + b * on_by), along, 0.0], [-size * (aside + c * aside_by), side * a * turned * along, side * across]])
        };
        let (from, [turned, on, aside, off_on, off_aside]) = BACK;
        let back = |side: f32| (size > from).then(|| {
            let turn = c * turned;
            [[a * off_on - side * size * on, -along, -turn * across], [side * b * off_aside - size * aside, side * turn * along, -side * across]]
        });
        [first(1.0), first(-1.0), back(1.0), back(-1.0)]
    }

    /// How far in from the edge of any of them a place is that is so far ahead of its middle and to its left (m; less than 0: beyond all). (The pass takes it for the one whose line is
    /// nearest, by lumps of the ground a little sooner or later, and so may leave some of that out.)
    fn inside(&self, at: [f32; 2]) -> f32 {
        let soles = self.soles().into_iter().zip([self.kind, self.kind, KINDS - 1 - self.kind, KINDS - 1 - self.kind]).filter_map(|(sole, kind)| Some((sole?, kind)));
        soles.fold(f32::MIN, |most, (sole, kind)| {
            let [ahead, left] = sole.map(|v| v[0] + (v[1] * at[0] + v[2] * at[1]) * self.by);
            most.max(edge(ahead, left, kind))
        }) / (self.by * LARGER[1])
    }
}

/// How thin the snow is on hard ground where it has this strength.
pub(super) fn thin(strength: usize) -> u32 {
    THIN[strength.min(THIN.len() - 1)]
}

/// How much of it is filled from the start.
fn least(l: &Line) -> u16 {
    if l.whose == Whose::Player { 0 } else { NOT_NEW + (l.tread[1] ^ l.tread[1] >> 2) % LIGHTER }
}

/// How a point of the small picture is pressed that is so far ahead of the middle of a print and to its side (m), with so much of it left (of 1).
pub(super) fn dent(shoe: u16, [ahead, aside]: [f32; 2], left: f32) -> u8 {
    let [part, half, deep, by_snow] = DENT;
    let off = (ahead.abs() - long(shoe) * part * 0.5).max(0.0).hypot(aside);
    pressed_at(off - half, deep * (1.0 - by_snow * (1.0 - left)))
}

/// The same of a line, of which the snow since has left so much.
pub(super) fn dent_of(l: &Line, at: [f32; 2], left: f32) -> u8 {
    dent(l.tread[1], at, left * (1.0 - f32::from(least(l)) / FULL))
}

/// How much of the snow is left there (of 255) where that is so thin on hard ground ([`THIN`]) and the print so firm ([`Sole::firm`]).
pub(super) fn through(shoe: u16, [ahead, aside]: [f32; 2], firm: f32, thin: u32) -> u8 {
    let [least, by_firm, by_thin, far] = GONE;
    let off = (ahead.abs() - long(shoe) * DENT[0] * 0.5).max(0.0).hypot(aside);
    let gone = (least + firm * (by_firm + by_thin * thin as f32)) * (1.0 - off / far).max(0.0);
    255 - (gone.min(1.0) * 255.0) as u8
}

/// So far from its middle is all of a dent (m).
pub(super) const DENTED: f32 = 0.32;

fn colour(red: u16, green: u16, blue: u16) -> u16 {
    red << 11 | green << 5 | blue
}

/// What is put into a picture that lies so (its south-west corner): the blocks to be drawn without the dents,
/// the prints, and their words, each with its place.
#[derive(Debug, Default)]
pub(super) struct Said {
    pub(super) from: [f32; 2],
    pub(super) blocks: Vec<usize>,
    pub(super) prints: Vec<Print>,
    pub(super) words: Vec<(usize, u16)>,
    /// Whether any is worn out.
    pub(super) worn: bool,
}

/// Of one the points that name it, and whether they are under it; others that can, where one of those has something else to say; all that are
/// next to it; and those of its dent.
#[derive(Debug, Default)]
pub(super) struct Print {
    pub(super) names: Vec<(usize, u16, bool)>,
    pub(super) others: Vec<(usize, u16, bool)>,
    pub(super) about: Vec<usize>,
    pub(super) dent: Vec<usize>,
}

/// Of these the six by six quarters about a point.
fn quarters(rows: &Quarters, [i, j]: [usize; 2]) -> u64 {
    (0..6).fold(0, |all, k| all | u64::from(rows[j * 2 + k] >> (i * 2) & 63) << (k * 6))
}

/// Takes as few of these points as it can, so that a print's name is found in all these quarters: each time the one that is found in the most of them
/// more, or of those the nearest to its middle. What is left then has none.
fn choose(left: &mut Quarters, of: &mut Vec<[usize; 2]>, mid: [f32; 2], chosen: &mut Vec<[usize; 2]>) {
    while left.iter().any(|row| *row != 0) {
        let mut best = (0, f32::MAX, 0);
        for (n, at) in of.iter().enumerate() {
            let more = (quarters(left, *at) & FOUND).count_ones();
            if more > 0 && more >= best.0 {
                let far = (at[0] as f32 - mid[0]).powi(2) + (at[1] as f32 - mid[1]).powi(2);
                if more > best.0 || far < best.1 {
                    best = (more, far, n);
                }
            }
        }
        let (1.., _, n) = best else { break };
        let [i, j] = of.swap_remove(n);
        chosen.push([i, j]);
        (0..6).for_each(|k| left[j * 2 + k] &= !(((FOUND >> (k * 6)) as u32 & 63) << (i * 2)));
    }
}

/// All there is to know of a print that goes by itself alone, and not by what lies about it or where the camera is: counted from the point its middle is on, x east and y south.
struct Shape {
    /// How it is drawn out ([`Sole::slid`]), and how its soles lie, if it is worn out.
    slid: f32,
    over: Option<Over>,
    /// The points of its dent.
    dent: Vec<[i8; 2]>,
    /// The first of the points that may name it, the quarters about them in which it is seen, and the first and the last column and row of them.
    begins: [i64; 2],
    seen: Quarters,
    ends: [[usize; 2]; 2],
    /// Those next to it, and whether one can name it.
    about: Vec<([usize; 2], bool)>,
}

impl Shape {
    /// `corner`: the north-west corner of a picture, in points; `mid`: where its middle is there.
    fn new(s: &Sole, corner: [f64; 2], mid: [f64; 2]) -> Shape {
        let (slid, over) = (s.slid(corner), s.over(corner));
        let mid = mid.map(|v| v - v.floor());
        let by = f64::from(s.dented() / STEP);
        let [across, down] = mid.map(|v| (v - by).ceil() as i64..=(v + by).floor() as i64);
        let dent = down.flat_map(|y| across.clone().map(move |x| [x, y])).filter(|p| s.dents(s.lies(*p, mid), over.as_ref())).map(|p| p.map(|v| v as i8)).collect();
        let begins = mid.map(|v| (v - f64::from(s.reaches(slid) / STEP)).floor() as i64 - 1);
        let from = [0, 1].map(|k| (mid[k] - begins[k] as f64) as f32);
        let (seen, [cols, rows]) = s.seen_in(from, slid, over.as_ref());
        let ends = [cols, rows].map(|[first, last]| [first.saturating_sub(4) / 2, (last / 2).min(POINTS - 1)]);
        // Whether it is seen where a point is one of the four nearest, and where it is the nearest.
        let about = |[i, j]: [usize; 2], rows: std::ops::Range<usize>, of: u32| rows.fold(0, |all, k| all | seen[j * 2 + k]) >> (i * 2) & of != 0;
        let about = Shape::points(ends).filter(|p| about(*p, 1..5, 0b1_1110)).map(|p| (p, about(p, 2..4, 0b1100))).collect();
        Shape { slid, over, dent, begins, seen, ends, about }
    }

    fn points([across, down]: [[usize; 2]; 2]) -> impl Iterator<Item = [usize; 2]> {
        (down[0]..=down[1]).flat_map(move |j| (across[0]..=across[1]).map(move |i| [i, j]))
    }
}

/// Which print a shape is of.
type Of = ([u64; 2], [u32; 2], u32);

/// The shapes of the prints about, kept from look to look: most of them are the same then.
#[derive(Default)]
struct Shapes {
    of: HashMap<Of, (u32, Arc<Shape>)>,
    /// Where on a patch the picture begins that they are for, and how many looks there were.
    begins: [i64; 2],
    looks: u32,
}

impl Shapes {
    fn get(&mut self, s: &Sole, corner: [f64; 2], mid: [f64; 2]) -> Arc<Shape> {
        let is = u32::from(s.shoe) | u32::from(s.full) << 8 | u32::from(s.right) << 16 | u32::from(s.paw) << 17 | u32::from(s.hard) << 18;
        let of = self.of.entry((s.mid.map(f64::to_bits), s.ahead.map(f32::to_bits), is)).or_insert_with(|| (0, Arc::new(Shape::new(s, corner, mid))));
        of.0 = self.looks;
        of.1.clone()
    }

    /// All of these (`all`: those that count most first) near the camera, on a picture so many points wide.
    fn said(&mut self, from: [f32; 2], side: usize, cam: [f32; 2], all: &[Sole]) -> Said {
        // Points from here are the picture's, x east and y south.
        let corner = [f64::from(from[0]) / f64::from(STEP), f64::from(from[1]) / f64::from(STEP) + side as f64];
        let begins = corner.map(|v| (v.round() as i64).rem_euclid(PATCH as i64));
        if begins != self.begins {
            (self.of, self.begins) = (HashMap::new(), begins);
        }
        self.looks = self.looks.wrapping_add(1);
        let out = self.says(from, side, cam, all, corner);
        if self.of.len() > all.len() * 2 + 100 {
            self.of.retain(|_, of| of.0 == self.looks);
        }
        out
    }

    fn says(&mut self, from: [f32; 2], side: usize, cam: [f32; 2], all: &[Sole], corner: [f64; 2]) -> Said {
        // How far they are said: as far as all are known. (Those that are laid out are the first to be left out.)
        let laid = all.iter().any(|s| s.laid);
        let far = if all.len() < MOST { FAR } else { all.iter().filter(|s| s.laid == laid).map(|s| s.off(cam)).fold(0.0, f32::max).min(FAR) };
        let to = |p: [f64; 2]| [p[0] - corner[0] - 0.5, corner[1] - p[1] - 0.5];
        let eye = to(cam.map(|v| f64::from(v) / f64::from(STEP)));
        // Whole blocks, about the camera; the pictures' last rows are farther off.
        let wide = ((far + BEYOND_THEM) / STEP / 4.0) as usize * 2 + 4;
        let first = eye.map(|v| (v / 4.0).floor() as i64 - wide as i64 / 2);
        let mut out = Said { from, ..Said::default() };
        let inside = |i: i64, k: usize| i >= first[k] * 4 && i < (first[k] + wide as i64) * 4 && i >= 0 && i < side as i64;
        let at = |x: i64, y: i64| (y - first[1] * 4) as usize * wide * 4 + (x - first[0] * 4) as usize;
        let block = |x: i64, y: i64| (y - first[1] * 4) as usize / 4 * wide + (x - first[0] * 4) as usize / 4;
        let mut of = |s: &Sole| self.get(s, corner, to(s.mid));
        let shapes: Vec<Arc<Shape>> = all.iter().map(&mut of).collect();
        // How far below the camera what is on each block lies, if there is anything.
        let mut on = vec![f32::MAX; wide * wide];
        for (s, shape) in all.iter().zip(&shapes) {
            let [[x0, x1], [y0, y1]] = to(s.mid).map(|v| [-s.reaches(shape.slid), s.reaches(shape.slid)].map(|by| ((v + f64::from(by / STEP)) / 4.0).floor() as i64));
            for (bx, by) in (y0 - first[1]..=y1 - first[1]).flat_map(|y| (x0 - first[0]..=x1 - first[0]).map(move |x| (x, y))) {
                if (0..wide as i64).contains(&bx) && (0..wide as i64).contains(&by) {
                    let on = &mut on[by as usize * wide + bx as usize];
                    *on = on.min(s.below);
                }
            }
        }
        let near = |bx: usize, by: usize, below: f32| {
            let mid = [bx, by].into_iter().zip(first).map(|(b, f)| ((b as i64 + f) * 4) as f64 + 1.5);
            mid.zip(eye).map(|(m, e)| (m - e).powi(2)).sum::<f64>().sqrt().hypot(f64::from(below / STEP)) < f64::from(far / STEP)
        };
        let on: Vec<bool> = on.into_iter().enumerate().map(|(i, below)| below < f32::MAX && near(i % wide, i / wide, below)).collect();
        out.blocks.extend((0..on.len()).filter(|i| on[*i]).map(|i| (first[1] as usize + i / wide) * (side / 4) + first[0] as usize + i % wide));
        let is_in = |x: i64, y: i64| inside(x, 0) && inside(y, 1);
        let is_on = |x: i64, y: i64| is_in(x, y) && on[block(x, y)];
        // Which points have a name, and how many prints each patch has words of: with even numbers and with odd ones.
        let (mut named, mut used) = (vec![false; wide * wide * 16], vec![[0usize; 2]; PATCHES * PATCHES]);
        // (One that is laid out has none but those of its ground: on the other it would be seen as another one.)
        let is_full = |used: &[usize; 2], s: &Sole| (0..2).all(|odd| used[odd] >= NAMES / 2 || s.laid && odd != usize::from(s.hard));
        // How many prints each quarter of these points finds the name of.
        let across = wide * 8;
        let mut found = vec![0u8; across * across];
        // The points that can name a print, those that do, and its number on each patch.
        let (mut can, mut chosen, mut numbers) = (Vec::with_capacity(POINTS * POINTS), Vec::with_capacity(8), Vec::<(usize, u16)>::with_capacity(4));
        let patch = |x: i64, y: i64| y as usize / PATCH % PATCHES * PATCHES + x as usize / PATCH % PATCHES;
        // (Where there is no room for one that is worn out there may be for one with fewer soles.)
        let (mut all, mut fewer) = (all.iter().copied().zip(shapes).take(usize::from(u16::MAX)), None);
        while let Some((s, shape)) = fewer.take().or_else(|| all.next()) {
            let (mid, over) = (to(s.mid), shape.over.as_ref());
            let own = mid.map(|v| v.floor() as i64);
            let mut print = Print { dent: shape.dent.iter().map(|p| [0, 1].map(|k| own[k] + i64::from(p[k]))).filter(|[x, y]| is_on(*x, *y)).map(|[x, y]| y as usize * side + x as usize).collect(), ..Print::default() };
            // One that is full has nothing left to be seen.
            if !s.paw && s.full >= FULL as u16 {
                continue;
            }
            let is_said = s.is_said(cam);
            let begins = [0, 1].map(|k| own[k] + shape.begins[k]);
            let from = [0, 1].map(|k| (mid[k] - begins[k] as f64) as f32);
            let mut left = shape.seen;
            let place = |[i, j]: [usize; 2]| [begins[0] + i as i64, begins[1] + j as i64];
            // (A block's first two points say other things.)
            let is_free = |[x, y]: [i64; 2]| (y % 4 != 0 || x % 4 > 1) && !named[at(x, y)] && !is_full(&used[patch(x, y)], &s);
            can.clear();
            for &([i, j], names) in &shape.about {
                let [x, y] = place([i, j]);
                if !is_in(x, y) {
                    // It is the dent there.
                    (2..4).for_each(|k| left[j * 2 + k] &= !(0b1100 << (i * 2)));
                    continue;
                }
                if is_said && is_on(x, y) {
                    print.about.push(y as usize * side + x as usize);
                }
                if names && is_free([x, y]) {
                    can.push([i, j]);
                }
            }
            let count = |rows: &Quarters| rows.iter().map(|row| row.count_ones()).sum::<u32>();
            let all_of_it = count(&left);
            chosen.clear();
            choose(&mut left, &mut can, from, &mut chosen);
            if left.iter().any(|row| *row != 0) {
                // Those in it are not enough: any about it will do.
                let mut more = Shape::points(shape.ends).filter(|p| !can.contains(p) && !chosen.contains(p)).filter(|p| is_in(place(*p)[0], place(*p)[1]) && is_free(place(*p))).collect();
                choose(&mut left, &mut more, from, &mut chosen);
            }
            // All the quarters each of its names is found in: it has another one on each patch.
            let mut quarters: Vec<usize> = Vec::new();
            for (n, one) in chosen.iter().enumerate() {
                let on = |p: &[usize; 2]| patch(place(*p)[0], place(*p)[1]);
                if chosen[..n].iter().any(|p| on(p) == on(one)) {
                    continue;
                }
                let mut names = [0; QUARTERS];
                for [i, j] in chosen[n..].iter().filter(|p| on(p) == on(one)) {
                    (0..6).for_each(|k| names[j * 2 + k] |= ((FOUND >> (k * 6)) as u32 & 63) << (i * 2));
                }
                let first = [0, 1].map(|k| (begins[k] - first[k] * 4) * 2 - 2);
                let is_on = |v: i64| (0..across as i64).contains(&v);
                for (row, y) in names.iter().zip(first[1]..).filter(|(_, y)| is_on(*y)) {
                    quarters.extend((0..QUARTERS as i64).filter(|n| row >> n & 1 != 0).map(|n| n + first[0]).filter(|x| is_on(*x)).map(|x| y as usize * across + x as usize));
                }
            }
            quarters.iter().for_each(|q| found[*q] += 1);
            if chosen.is_empty() || s.laid && (count(&left) * LOST > all_of_it || quarters.iter().any(|q| found[*q] > DRAWN) || s.is_cut(&left, from, shape.slid, over)) {
                quarters.iter().for_each(|q| found[*q] -= 1);
                fewer = s.fewer().map(|s| (s, of(&s)));
                if !is_said && !s.laid {
                    out.prints.push(print);
                }
                continue;
            }
            out.worn |= is_said && s.is_worn();
            // Its number on each patch: the first ones have the highest, as the pass takes these if there are too many.
            numbers.clear();
            let words = out.words.len();
            let mut name = |p: [usize; 2], new: bool| {
                let [x, y] = place(p);
                let patch = patch(x, y);
                let number = numbers.iter().find(|(p, _)| *p == patch).map(|(_, n)| *n).or_else(|| {
                    (new && !is_full(&used[patch], &s)).then(|| {
                        let odd = usize::from(s.hard) ^ usize::from(used[patch][usize::from(s.hard)] >= NAMES / 2);
                        used[patch][odd] += 1;
                        let number = NAMES + odd - used[patch][odd] * 2;
                        let to = (side - ROWS) * side + (patch * NAMES + number) * WORDS;
                        out.words.extend(s.words(corner).into_iter().enumerate().map(|(k, w)| (to + k, w)));
                        numbers.push((patch, number as u16));
                        number as u16
                    })
                })?;
                let [ahead, aside] = s.lies([x, y], mid);
                let under = ahead.abs() < if s.paw { WIDE[0] } else { long(s.shoe) * 0.5 } && aside.abs() < WIDE[0];
                Some((y as usize * side + x as usize, colour(31, number, coats::EVEN), under))
            };
            // (What lies on a block that has the dents needs no name.)
            let is_there = |p: &&[usize; 2]| is_on(place(**p)[0], place(**p)[1]);
            let (names, others): (Vec<_>, Vec<_>) = (chosen.iter().map(|p| (name(*p, true), is_there(&p))).collect(), can.iter().filter(is_there).filter_map(|p| name(*p, false)).collect());
            if is_said {
                print.names.extend(names.into_iter().filter(|n| n.1).filter_map(|n| n.0));
                print.others = others;
            } else {
                // It has the room it needs once it is said.
                out.words.truncate(words);
            }
            chosen.iter().map(|p| place(*p)).for_each(|[x, y]| named[at(x, y)] = true);
            out.prints.push(print);
        }
        out
    }
}

/// All of them on a picture, each worked out anew.
#[cfg(test)]
fn said(from: [f32; 2], side: usize, cam: [f32; 2], all: &[Sole]) -> Said {
    Shapes::default().said(from, side, cam, all)
}

/// Those near the camera as they were last looked at.
#[derive(Default)]
pub(super) struct Soles {
    all: Vec<Sole>,
    /// Where the camera was then, and when to look again.
    looked: [f32; 2],
    next: u64,
    /// What is said of them, on the picture it was last asked for, and about where.
    said: Option<Said>,
    shapes: Shapes,
    cam: [f32; 2],
}

impl Soles {
    /// Looks for them once the camera went on or `new` ones came, and now and then for the snow that falls into
    /// them. `find` gives those so far about a place, the newest first. Whether the picture is another one by that.
    pub(super) fn look(&mut self, cam: [f32; 2], new: bool, now: u64, find: impl FnOnce([f32; 2], f32) -> Vec<Sole>) -> bool {
        let on = |from: [f32; 2], by: f32| (cam[0] - from[0]).hypot(cam[1] - from[1]) > by;
        // Who goes so fast that he was here before the first of these is over sees nothing of single prints: he goes farther between two looks.
        let far = if now + AGAIN < self.next + FAST.0 { FAST.1 } else { ON };
        if !new && !on(self.looked, far) && now < self.next {
            return false;
        }
        (self.looked, self.next) = (cam, now + AGAIN);
        // (As he sways about a place none of them comes and goes.)
        let cam = if self.all.is_empty() || on(self.cam, ON) { cam } else { self.cam };
        let mut all = find(cam, FAR + BEYOND_THEM);
        // From high above they are dents, as from anywhere so far off.
        all.retain(|s| s.off(cam) < FAR + BEYOND_THEM);
        if all.len() > MOST {
            // Those that are laid out come after all others.
            let off = |s: &Sole| s.off(cam) + if s.laid { FAR * 2.0 } else { 0.0 };
            let mut every: Vec<f32> = all.iter().map(off).collect();
            let most = *every.select_nth_unstable_by(MOST - 1, f32::total_cmp).1;
            all.retain(|s| off(s) <= most);
        }
        if all == self.all && (all.is_empty() || !on(self.cam, ON)) {
            return false;
        }
        (self.all, self.cam, self.said) = (all, cam, None);
        true
    }

    /// What is said of them on a picture that lies so.
    pub(super) fn said(&mut self, from: [f32; 2], side: usize) -> &Said {
        self.said.take_if(|s| s.from != from);
        self.said.get_or_insert_with(|| self.shapes.said(from, side, self.cam, &self.all))
    }

    pub(super) fn clear(&mut self) {
        *self = Soles::default();
    }
}

/// How a hand lay there: of each finger and of the thumb, 5 bits each from the index in the lowest on, which part of it lay there (2 bits) and which angle it had (3 bits);
/// then how he leaned on it (3 bits: 0 on its heel, 7 on its tips), and how large it is (2 bits).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pose(pub(super) u32);

/// A finger as it mostly lies.
const USUAL: u32 = 3 << 2 | 3;

impl Pose {
    /// By where the tips of the fingers and of the thumb were from the knuckle of the middle finger, ahead and to the side of the thumb (m), as far as that
    /// is known, how high the wrist was over them (m), and how large it is.
    pub(super) fn of(tips: [Option<[f32; 2]>; 5], wrist: f32, size: f32) -> Pose {
        let step = |v: f32, by: [f32; 2], most: f32| ((v - by[0]) / by[1]).round().clamp(0.0, most) as u32;
        let digit = |i: usize| {
            let ([x, y, long, tip], lies) = Pose::root(i);
            tips[i].map_or(USUAL, |t| {
                let [ahead, aside] = [t[0] / size - x, t[1] / size - y];
                let part = step((ahead.hypot(aside) + BEYOND - tip) / long, lies, 3.0);
                step(aside.atan2(ahead).to_degrees() - ANGLES[i][1] * 0.25 * part as f32, ANGLES[i], 7.0) << 2 | part
            })
        };
        let lean = if wrist < LEANS[2] { 7 } else { step(wrist, [LEANS[0], LEANS[1]], 7.0) };
        Pose((0..5).fold(lean << 25 | step(size, HANDS, 3.0) << 28, |all, i| all | digit(i) << (i * 5)))
    }

    /// One of which nothing is known but its place: at each place another one.
    pub(super) fn at(p: [f32; 2]) -> Pose {
        let [a, b] = p.map(|v| (v * 50.0).round() as i64);
        // (The pattern is -1 to 1, and mostly near 0: what is left of many times that is as often each number.)
        let by = |n: i64, from: u32, many: f32| from + ((super::grain_at(a * 7 + n, b * 5 - n) * 97.0).rem_euclid(1.0) * many) as u32;
        // (All fingers are spread by about as much.)
        let far = by(1, 0, 4.0);
        let digits = [2 + far, by(2, 3, 2.0), 5 - far / 2, 5 - far, by(3, 3, 4.0)];
        Pose((0..5).fold(by(4, 2, 3.0) << 25 | 2 << 28, |all, i| all | (digits[i] << 2 | by(5 + i as i64, 2, 2.0)) << (i * 5)))
    }

    /// Where a finger or the thumb (4) begins, how long it is and how far its tip goes on from there (m), and which parts of it there are.
    fn root(i: usize) -> ([f32; 4], [f32; 2]) {
        FINGERS.get(i).map_or(([THUMB[0], THUMB[1], THUMB[2], THUMB[4]], LIES[1]), |f| (*f, LIES[0]))
    }

    /// The way it points (ahead, to the side of the thumb), and how long it is (m).
    fn digit(self, i: usize) -> ([f32; 2], f32) {
        let (is, ([_, _, long, _], lies)) = (self.0 >> (i * 5) & 31, Pose::root(i));
        let turn = (ANGLES[i][0] + ANGLES[i][1] * 0.25 * is as f32).to_radians();
        ([turn.cos(), turn.sin()], long * (lies[0] + lies[1] * (is & 3) as f32))
    }

    pub(super) fn size(self) -> f32 {
        HANDS[0] + HANDS[1] * (self.0 >> 28 & 3) as f32
    }

    /// How far in from its edge each place is, so far from the knuckle of its middle finger (m; less than 0: beyond it). (The pass reckons that by the squares, which is the same at the edge.)
    fn outline(self) -> impl Fn([f32; 2]) -> f32 {
        let size = self.size();
        let digits: [_; 5] = std::array::from_fn(|i| (self.digit(i), Pose::root(i).0));
        // Two that go over into each other so far from where they meet.
        let melt = |a: f32, b: f32, by: f32| {
            let h = ((a - b) * 0.5 / by + 0.5).clamp(0.0, 1.0);
            b + (a - b) * h + h * (1.0 - h) * by
        };
        move |p| {
            let [x, y] = p.map(|v| v / size);
            let digit = |(i, &(([d, s], long), root)): (usize, &(([f32; 2], f32), [f32; 4]))| {
                let [px, py] = [x - root[0], y - root[1]];
                let on = (px * d + py * s).clamp(0.0, long);
                FINGERS.get(i).map_or((THUMB[3] - THUMB[5] * on).max(THUMB[4]), |f| f[3]) - (px - on * d).hypot(py - on * s)
            };
            let [outer, inner] = PALM.map(|[ax, ay, bx, by]| {
                let ([dx, dy], [px, py]) = ([bx - ax, by - ay], [x - ax, y - ay]);
                let on = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                PALM_WIDE - (px - on * dx).hypot(py - on * dy)
            });
            melt(digits.iter().enumerate().map(digit).fold(f32::MIN, f32::max), melt(outer, inner, MELTS[0]), MELTS[1]) * size
        }
    }
}

/// Where a place would be on a sole that did not slide, by how far ahead of the middle it is (m) on one that is drawn out by such a part ([`Sole::slid`]).
fn drawn_in(ahead: f32, slid: f32, shoe: u16) -> f32 {
    let from = SLIDES_FROM * long(shoe) / 0.3;
    ahead - (ahead.abs() - from).max(0.0) * if ahead * slid > 0.0 { slid } else { 0.0 }
}

/// How far in from the edge of a left sole a place is, so far ahead of its middle and to its left (m; less than 0:
/// beyond it).
fn in_sole(ahead: f32, left: f32, shoe: u16) -> f32 {
    let by = 0.3 / long(shoe);
    edge(ahead * by, left * by, shoe & 3) / by
}

/// The same of a shoe of such a kind that is 0.3 m long.
fn edge(s: f32, left: f32, kind: u16) -> f32 {
    let (kind, u) = (f32::from(kind), s + 0.03);
    let t = left + 0.75 * u * u - 0.007;
    let (c, a) = (WIDENS[0] + WIDENS[1] * kind, 0.0225 - s * s);
    let b = WAIST[0] + WAIST[1] * kind + c * u * u;
    (a * b - t * t) / ((2.0 * (a * c * u - s * b)).powi(2) + 4.0 * t * t + 1e-9).sqrt()
}

/// A shoe's print or a hand's on a vehicle: its middle, so far ahead of the vehicle's and to its left (m), its turn from the way that faces, whose it is
/// ([`RIGHT`] and [`HAND`]), which shoe it is of or how the hand lay ([`Pose`]), and how much new snow is in it (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Mark {
    pub(super) mid: [f32; 2],
    turn: f32,
    kind: u16,
    is: u32,
    pub(super) full: f32,
}

impl Mark {
    /// Of a line on a vehicle, if it is one's; `full`: how much new snow is in it.
    pub(super) fn of(l: &Line, full: f32) -> Option<Mark> {
        let mid = [0, 1].map(|i| (l.a[i] + l.b[i]) * 0.5);
        let is = if l.tread[0] & HAND != 0 { l.pass as u32 } else { u32::from(l.tread[1]) };
        (l.tread[0] >= SOLE && !l.is_paw() && l.a != l.b).then(|| Mark { mid, turn: (l.b[1] - l.a[1]).atan2(l.b[0] - l.a[0]), kind: l.tread[0], is, full })
    }

    /// How far in from its edge each place on the vehicle is (m; less than 0: beyond it).
    pub(super) fn outline(&self) -> impl Fn([f32; 2]) -> f32 {
        let ([ahead, left], (sin, cos), right, is) = (self.mid, self.turn.sin_cos(), self.kind & RIGHT != 0, self.is);
        let hand = (self.kind & HAND != 0).then(|| Pose(is).outline());
        move |p| {
            let [x, y] = [p[0] - ahead, p[1] - left];
            let (ahead, left) = (x * cos + y * sin, y * cos - x * sin);
            let left = if right { -left } else { left };
            // (The thumb of a left hand is on its right.)
            hand.as_ref().map_or_else(|| in_sole(ahead, left, is as u16), |h| h([ahead, -left]))
        }
    }

    #[cfg(test)]
    pub(super) fn inside(&self, p: [f32; 2]) -> f32 {
        self.outline()(p)
    }

    /// Its words, on one whose tile is so long and so wide (m). Red and blue of the first two are its place, along the vehicle and across it, where the lowest bit
    /// says whether it is a right one. The first's green is its turn, the second's how full it is, and 32 more for a hand's. The other two say of a hand how the
    /// index, the middle, the ring, the little finger and the thumb lay, how he leaned on it and how large it is; of a shoe, by the first's red, which one it is.
    pub(super) fn words(&self, tile: [f32; 2]) -> [u16; MARK_WORDS] {
        let place = |i: usize, steps: f32, low: f32| ((self.mid[i] / tile[i] + 0.5) * steps - low).round().clamp(0.0, steps - 1.0) as u16;
        let turn = (self.turn / std::f32::consts::TAU * 64.0).round().rem_euclid(64.0) as u16;
        let (hand, right) = (self.kind & HAND != 0, u16::from(self.kind & RIGHT != 0));
        let [along, across] = [place(0, 1024.0, 0.0), place(1, 512.0, f32::from(right) * 0.5) << 1 | right];
        let full = u16::from(hand) << 5 | (self.full.clamp(0.0, 1.0) * FILLED).round() as u16;
        let of = |i: u32| (self.is >> (i * 5) & 31) as u16;
        let [third, last] = if hand { [colour(of(0), of(1), of(2)), colour(of(3), of(4), of(5))] } else { [colour(of(0), 0, 0), 0] };
        [colour(along >> 5, turn, along & 31), colour(across >> 5, full, across & 31), third, last]
    }

    /// As the pass reads them.
    #[cfg(test)]
    pub(super) fn read(words: [u16; MARK_WORDS], tile: [f32; 2]) -> Mark {
        let place = |i: usize| (f32::from(words[i] >> 11 << 5 | words[i] & 31) / 1024.0 - 0.5) * tile[i];
        let [turn, other] = [0, 1].map(|i| words[i] >> 5 & 63);
        let of = |w: u16| u32::from(w >> 11) | u32::from(w >> 5 & 31) << 5 | u32::from(w & 31) << 10;
        let kind = if other > 31 { HAND } else { SOLE } | (words[1] & 1) * RIGHT;
        Mark { mid: [place(0), place(1)], turn: f32::from(turn) / 64.0 * std::f32::consts::TAU, kind, is: of(words[2]) | of(words[3]) << 15, full: f32::from(other % 32) / FILLED }
    }
}

#[cfg(test)]
mod tests {
    use super::super::feet::{paw_at, print_at, sole_at};
    use super::super::wind::Gust;
    use super::super::{ALL_SLUSH, BLEW, HALF, HIS, LAIN, Line, NEAR_SIDE, NEAR_SPAN, SLUSH, Sheet, Stay, Store, Way, Whose, high, stays};
    use super::*;
    use Whose::{Others, Player};
    use std::collections::{HashMap, HashSet};

    /// A print as the pass reads it at a place: the middle of the sole (m from there, east and north), its turn (of a
    /// whole one), how full it is, of which shoe it is, and whether of a right one.
    type Read = ([f64; 2], f64, u16, u16, bool);

    /// What the points about a place say, each print once.
    fn read(fine: &[u16], from: [f32; 2], p: [f32; 2]) -> Vec<Read> {
        let mut out: Vec<Read> = Vec::new();
        names(fine, from, p).into_iter().for_each(|(_, one)| if !out.contains(&one) { out.push(one) });
        out
    }

    /// The names they have, and where the words of each are: those of the four nearest, and of the two on the other sides. None if the four say that all the snow is there.
    fn names(fine: &[u16], from: [f32; 2], p: [f32; 2]) -> Vec<(usize, Read)> {
        let u = [f64::from(p[0] - from[0]), f64::from(from[1] + super::super::NEAR_SPAN - p[1])].map(|v| v / f64::from(STEP));
        let near = u.map(|v| [v as usize, if v.fract() < 0.5 { v as usize - 1 } else { v as usize + 1 }, if v.fract() < 0.5 { v as usize + 1 } else { v as usize - 1 }]);
        let mut out: Vec<(usize, Read)> = Vec::new();
        let six = [(0, 0), (1, 0), (0, 1), (1, 1), (2, 0), (0, 2)].map(|(i, j)| (near[0][i], near[1][j]));
        if six[..4].iter().all(|(x, y)| fine[y * NEAR_SIDE + x] & 31 == 31) {
            return out;
        }
        for (x, y) in six {
            let c = fine[y * NEAR_SIDE + x];
            if c >> 11 != 31 || c & 31 != coats::EVEN || x & 2 | y & 3 == 0 {
                continue;
            }
            // Its row and its column, as one number with 10 bits for the last.
            let at = 0xE0000 | (y & 0x1F0) << 8 | (x & 0x1F0) << 3 | usize::from(c >> 5 & 63) * 2;
            let w = [0, 1].map(|i| fine[(at >> 10) * NEAR_SIDE + (at & 1023) + i]);
            let off = |i: usize| {
                let v = f64::from(w[i]) / 65536.0 - u[i] / PATCH as f64;
                (v - v.round()) * PATCH as f64 * f64::from(STEP)
            };
            let is = shoe(w[0] >> 6 & 3, (w[1] >> 6 & 3) << 1 | w[1] >> 1 & 1);
            let one = ([off(0), -off(1)], f64::from(w[0] % 64) / 64.0, w[1] >> 2 & 15, is, w[1] & 1 != 0);
            if !out.contains(&(at, one)) {
                out.push((at, one));
            }
        }
        out
    }

    /// How far in from the edge of a sole a place is (m; less than 0: beyond it), as the pass has its outline before that is torn.
    fn inside(l: &Line, p: [f32; 2]) -> f32 {
        let (m, by, kind) = (mid(l), 0.3 / long(l.tread[1]), f32::from(l.tread[1] & 3));
        let (d, q) = ([(l.b[0] - l.a[0]) / 0.14, (l.b[1] - l.a[1]) / 0.14], [(p[0] - m[0]) * by, (p[1] - m[1]) * by]);
        let (s, left) = (q[0] * d[0] + q[1] * d[1], q[1] * d[0] - q[0] * d[1]);
        let u = s + 0.03;
        let t = if l.tread[0] & RIGHT != 0 { -left } else { left } + 0.75 * u * u - 0.007;
        let ([b, more], [c, less]) = (WAIST, WIDENS);
        let (b, c) = (b + more * kind, c + less * kind);
        let (a, b) = (0.0225 - s * s, b + c * u * u);
        (a * b - t * t) / (4.0 * (a * c * u - s * b).powi(2) + 4.0 * t * t + 1e-9).sqrt() / by
    }

    fn walk(n: usize, from: [f32; 2], turn: f32, at: u64) -> Vec<Line> {
        let (sin, cos) = turn.sin_cos();
        (0..n).map(|i| {
            let (right, by) = (i % 2 == 1, i as f32 * 0.7);
            let side = if right { -0.09 } else { 0.09 };
            let ankle = [from[0] + cos * by - sin * side, from[1] + sin * by + cos * side, 2.0];
            let out = turn + side * 1.3;
            sole_at(ankle, [out.cos(), out.sin()], right, shoe(i as u16 % 4, i as u16 * 5 % 8), 0.0, at + i as u64 * 500, Others)
        }).collect()
    }

    fn sheet(mid: [f32; 2], lines: &[Line], now: u64) -> Sheet {
        let mut s = Sheet::new(mid, NEAR_SIDE, 0.0, 60_000, now);
        s.draw_all(lines.iter().copied(), &[]);
        s
    }

    /// Those lines' prints, the last one first.
    fn soles(lines: &[Line], now: u64) -> Vec<Sole> {
        lines.iter().rev().filter_map(|l| Sole::of(l, l.filled(now, Stay::from(60_000)))).collect()
    }

    fn mid(l: &Line) -> [f32; 2] {
        [0, 1].map(|i| (l.a[i] + l.b[i]) * 0.5)
    }

    /// Whether what is read at a place is this one: its middle within 5 mm, and turned as it is.
    fn is(r: &Read, p: [f32; 2], l: &Line) -> bool {
        let (m, turn) = (mid(l), f64::from(l.b[1] - l.a[1]).atan2(f64::from(l.b[0] - l.a[0])) / std::f64::consts::TAU);
        (0..2).all(|i| (r.0[i] - f64::from(m[i] - p[i])).abs() < 0.0048) && ((r.1 - turn + 1.5).rem_euclid(1.0) - 0.5).abs() < 0.0081
    }

    /// Evenly over a square of 1 by 1.
    fn spread(i: u64) -> [f32; 2] {
        [0.754_877_67, 0.569_840_3].map(|by: f64| (i as f64 * by).fract() as f32)
    }

    /// Places about a print, 1 cm apart.
    fn about(l: &Line) -> impl Iterator<Item = [f32; 2]> {
        let m = mid(l);
        (0..1600).map(move |i| [m[0] + (i % 40) as f32 * 0.01 - 0.195, m[1] + (i / 40) as f32 * 0.01 - 0.195])
    }

    /// Driving fast it is not looked for them as often as walking.
    #[test]
    fn who_goes_fast_looks_less_often() {
        let mut soles = Soles::default();
        let mut looks = |by: f32, every: u64| {
            let from = std::cell::Cell::new(0);
            (1..=100u64).for_each(|i| _ = soles.look([by * i as f32, 0.0], false, 1000 + i * every, |_, _| { from.set(from.get() + 1); Vec::new() }));
            soles.clear();
            from.get()
        };
        // 2 s each: 1.5 m/s, 6 m/s and 25 m/s.
        let all = [looks(0.03, 20), looks(0.12, 20), looks(0.5, 20)];
        assert!((4..=6).contains(&all[0]) && (14..=17).contains(&all[1]) && (17..=21).contains(&all[2]), "{all:?}");
    }

    /// A hand with its index, middle, ring and little finger and its thumb at these angles, all of them there.
    fn spread_by(angles: [u32; 5], size: u32) -> Pose {
        Pose(angles.iter().enumerate().fold(3 << 25 | size << 28, |all, (i, a)| all | (a << 2 | 3) << (i * 5)))
    }

    /// On a vehicle a sole is as long as its shoe. A hand there reaches from its wrist to the tips of its fingers along its line, with the thumb
    /// towards the other hand; the right one is the left one in a mirror. Between fingers that are spread there is snow, across the palm there is none.
    #[test]
    fn on_a_vehicle_they_have_the_shape_of_soles_and_hands() {
        for (i, l) in walk(12, [3.0, -2.0], 0.7, 1000).iter().enumerate() {
            let (m, d) = (Mark::of(l, 0.0).unwrap(), [(l.b[0] - l.a[0]) / 0.14, (l.b[1] - l.a[1]) / 0.14]);
            let far = |by: f32| (0..400).map(|k| k as f32 * 0.0005).filter(|k| m.inside([0, 1].map(|n| mid(l)[n] + d[n] * k * by)) > 0.0).fold(0.0, f32::max);
            assert!((far(1.0) + far(-1.0) - super::long(l.tread[1])).abs() < 0.012, "{i}: {} {}", far(1.0), far(-1.0));
        }
        let hand = |kind: u16, is: Pose| Mark { mid: [0.0; 2], turn: 0.0, kind: HAND | kind, is: is.0, full: 0.0 };
        let all: Vec<[f32; 2]> = (0..90_000).map(|i| [(i % 300) as f32 * 0.001 - 0.1495, (i / 300) as f32 * 0.001 - 0.1495]).collect();
        for (size, by) in [(0, 0.88), (2, 1.0), (3, 1.06)] {
            let (left, right) = (hand(0, spread_by([5, 4, 2, 0, 5], size)), hand(RIGHT, spread_by([5, 4, 2, 0, 5], size)));
            let on: Vec<[f32; 2]> = all.iter().copied().filter(|p| left.inside(*p) > 0.0).collect();
            let far = |i: usize, way: f32| on.iter().map(|p| p[i] * way).fold(f32::MIN, f32::max) / by;
            let is = [far(0, 1.0), far(0, -1.0), far(1, 1.0), far(1, -1.0)];
            assert!(is.iter().zip([0.1108, 0.0926, 0.0972, 0.1085]).all(|(a, b)| (a - b).abs() < 0.003), "{is:?}");
            assert!(all.iter().all(|&[x, y]| left.inside([x, y]) == right.inside([x, -y])));
            let parts = |on: &dyn Fn(f32) -> [f32; 2]| (0..300).map(|i| left.inside(on(i as f32 / 300.0).map(|v| v * by)) > 0.0).collect::<Vec<_>>().windows(2).filter(|w| w[0] != w[1]).count() / 2;
            assert_eq!([-0.08, -0.05].map(|x| parts(&|t| [x, t * 0.34 - 0.17])), [1, 1]);
            // (On a round about its middle knuckle, from beside the index on, whose thumb is farther aside.)
            assert_eq!([0.08, 0.085, 0.09].map(|r| parts(&|t| [(t * 145.0 - 60.0).to_radians().cos() * r, (t * 145.0 - 60.0).to_radians().sin() * r])), [4; 3]);
        }
        // Side by side the fingers leave one mark at their roots.
        let closed = hand(0, spread_by([2, 3, 5, 6, 1], 2));
        assert!((-40..25).all(|i| closed.inside([0.03, -(i as f32) * 0.001]) > 0.0));
    }

    /// Where its tips are says how a hand lies, and each such way is found again by them; one of which nothing is known has them all, at each place another way.
    #[test]
    fn a_hand_lies_as_its_tips_say() {
        for n in 0..500u32 {
            let by = |k: u32, many: u32| ((super::super::grain_at(i64::from(n * 5 + k), i64::from(k)) * 97.0).rem_euclid(1.0) * many as f32) as u32;
            let is = Pose((0..5).fold(by(0, 8) << 25 | by(1, 4) << 28, |all, i| all | by(2 + i, 32) << (i * 5)));
            let tips = std::array::from_fn(|i| {
                let ([x, y, _, tip], (d, long)) = (Pose::root(i).0, is.digit(i));
                Some([[x, d[0]], [y, d[1]]].map(|[from, d]| (from + d * (long + tip - BEYOND)) * is.size()))
            });
            let wrist = LEANS[0] + LEANS[1] * (is.0 >> 25 & 7) as f32;
            assert_eq!(Pose::of(tips, wrist, is.size()), is, "{n}");
        }
        // One that hangs from an edge does not lean on its heel, and fingers bent under it are short.
        assert_eq!(Pose::of([None; 5], -0.08, 1.0).0 >> 25 & 7, 7);
        assert_eq!(Pose::of([Some([0.03, 0.02]); 5], 0.02, 1.0).0 & 3, 0);
        let all: Vec<Pose> = (0..400).map(|i| Pose::at([(i % 20) as f32 * 0.31, (i / 20) as f32 * 0.17])).collect();
        assert!(all.iter().all(|p| p.size() == 1.0 && (0..5).all(|i| p.0 >> (i * 5) & 3 >= 2)));
        assert!(all.iter().map(|p| p.0).collect::<std::collections::HashSet<_>>().len() > 200);
    }

    /// The pass has the same numbers for them: a hand's and a sole's for both prints a point of a vehicle's tile can name, and
    /// those of the soles on the ground for each of the four that may lie on each other.
    #[test]
    fn the_pass_has_the_same_shapes() {
        let tail = crate::snow::patch::SNOW_PASS.tail.chunks_exact(4).map(|w| f32::from_le_bytes(w.try_into().unwrap()));
        let words: Vec<f32> = tail.collect();
        let times = |v: f32| words.iter().filter(|w| (*w - v).abs() <= v.abs() * 1e-5).count();
        // (By either sign: what is taken away is mostly added with the other one.)
        let either = |v: f32| times(v) + times(-v);
        let long = |long: f32, lies: [f32; 2]| [long * lies[0], long * lies[1] * 4.0];
        let line = |[ax, ay, bx, by]: [f32; 4]| {
            let (dx, dy) = (bx - ax, by - ay);
            [ax, ay, dx, dy, dx / (dx * dx + dy * dy)]
        };
        let hand: Vec<f32> = FINGERS.iter().flat_map(|&[x, y, l, half]| [x, y, half * 0.5, 0.5 / half].into_iter().chain(long(l, LIES[0]))).chain([THUMB[0], THUMB[1], THUMB[3], THUMB[4], THUMB[5], 0.5 / THUMB_WIDE])
            .chain(long(THUMB[2], LIES[1])).chain(ANGLES.iter().flat_map(|a| [a[0] / 360.0, a[1] / 1440.0])).chain(PALM.into_iter().flat_map(line)).chain([PALM_WIDE * 0.5, 0.5 / PALM_WIDE]).chain(HANDS).filter(|v| *v != 0.0).collect();
        assert!(hand.iter().all(|v| either(*v) >= 2), "{:?}", hand.iter().filter(|v| either(**v) < 2).collect::<Vec<_>>());
        // The outlines of the kinds, and the lengths, the second bit of which is one of those that say it on the ground.
        let [all, by, less] = LENGTHS;
        assert!([WAIST[0], WAIST[1], WIDENS[0], WIDENS[1]].iter().all(|v| times(*v) >= 6) && [by, -less].iter().all(|v| times(*v) == 4) && [by * 0.3 / all, less * 0.3 / all].iter().all(|v| either(*v) >= 2));
        assert!((0..SIZES).map(|n| (super::long(shoe(0, n)) * 1000.0).round() as u16).eq([210, 220, 231, 244, 257, 273, 290, 310]));
        // How firm one is trodden: there the lumps are taken from what is there and are 0.5 on the whole. (Of the first the machine has a number of its own.)
        let [_, by_chance, old, lumps, more, older] = FIRM;
        assert!([by_chance, -old / FULL, lumps * 2.0, more * 2.0, older * 2.0 / FULL].iter().chain(&CHANCES.map(|v| v as f32)).all(|v| times(*v) >= 4));
        // The treads: v_bfe_u32 v, table, v, 4.
        let words: Vec<u32> = crate::snow::patch::SNOW_PASS.tail.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
        for tread in TREADS {
            let table = tread.iter().enumerate().map(|(i, v)| v << (i * 4)).sum::<u32>();
            // (A small one is said by the instruction itself.)
            let has = |w: &[u32]| if table <= 64 { w[1] & 0x1FF == 128 + table } else { w[1] & 0x1FF == 0xFF && w[2] == table };
            assert_eq!(words.windows(3).filter(|w| w[0] >> 8 == 0xD5_4800 && w[1] >> 18 == 0x84 && has(w)).count(), 4, "{table:x}");
        }
        // Which patch each of the six points about a pixel is on, and where the words begin: v_and_b32 v, patch, v, and v_lshl_or_b32 v, v, by, first.
        let patch = ((PATCHES - 1) * PATCH) as u32;
        assert_eq!(words.windows(2).filter(|w| w[0] >> 25 == 0x1B && w[0] & 0x1FF == 0xFF && w[1] == patch).count(), 6);
        let (by, first) = ((PATCHES * NAMES * WORDS / PATCH).trailing_zeros(), ((NEAR_SIDE - ROWS) * NEAR_SIDE) as u32);
        assert_eq!(words.windows(3).filter(|w| w[0] >> 8 == 0xD7_6F00 && w[1] >> 18 & 0x1FF == 0xFF && w[1] >> 9 & 0x1FF == 128 + by && w[2] == first).count(), 3);
    }

    /// At each place on a sole and close about it one of the points names it, and says where it is, how it is turned,
    /// which kind it is of and how full of snow; wherever the picture and the ground lie.
    #[test]
    fn a_print_is_said_where_it_is_and_as_it_lies() {
        for (k, from) in [[0.0f32, 0.0], [-5326.3, 3474.7], [7411.9, -6203.4]].into_iter().enumerate() {
            let lines: Vec<Line> = (0..9).flat_map(|i| walk(9, [from[0] - 6.0 + i as f32 * 1.3, from[1] - 5.0 + i as f32 * 1.1], i as f32 * 0.7 + k as f32, 100_000 + i as u64)).collect();
            let mut s = sheet(from, &lines, 140_000);
            let all = said(s.from, NEAR_SIDE, from, &soles(&lines, 140_000));
            let was = s.say(&all);
            let mut seen = 0;
            for (n, l) in lines.iter().enumerate() {
                // Of those near enough, and alone there: where others lie they may have to share the points.
                if !Sole::of(l, 0.0).unwrap().is_said(from) || lines.iter().enumerate().any(|(i, o)| i != n && (mid(o)[0] - mid(l)[0]).hypot(mid(o)[1] - mid(l)[1]) < 0.6) {
                    continue;
                }
                // (So much farther out its edge may be, the less the shorter the shoe is.)
                for p in about(l).filter(|p| inside(l, *p) > -0.0096 * long(l.tread[1]) / 0.3) {
                    let found = read(&s.fine, s.from, p);
                    assert!(found.len() == 1 && is(&found[0], p, l), "{n} {p:?} {found:?}");
                    let (_, _, full, of, right) = found[0];
                    assert!(of == l.tread[1] && l.tread[0] == SOLE | if right { RIGHT } else { 0 });
                    assert_eq!(full, Sole::of(l, l.filled(140_000, Stay::from(60_000))).unwrap().full);
                    seen += 1;
                }
            }
            assert!(seen > 10_000, "{seen}");
            s.unsay(&all, was);
            assert!(s.fine == sheet(from, &lines, 140_000).fine);
        }
    }

    /// Farther off, and in what is kept, they are dents as long and nearly as wide as they are, the shallower the more new snow is in them; so are they all where nothing is said.
    /// Between, each is said up to a distance of its own.
    #[test]
    fn farther_off_a_sole_is_a_dent() {
        let lines: Vec<Line> = (0..12).flat_map(|i| walk(80, [-28.0, -20.0 + i as f32 * 3.3], 0.05 * i as f32, 1000)).collect();
        let mut s = sheet([0.0; 2], &lines, 50_000);
        let plain = Sheet { fine: s.fine.clone(), ..sheet([0.0; 2], &[], 50_000) };
        for l in &lines[..80] {
            let (m, d) = (mid(l), [(l.b[0] - l.a[0]) / 0.14, (l.b[1] - l.a[1]) / 0.14]);
            let at = |ahead: f32, aside: f32| dent(l.tread[1], [ahead, aside], 1.0) < 255 - (super::super::SEEN * 255.0) as u8;
            let far = |f: &dyn Fn(f32) -> bool| (0..40).map(|i| i as f32 * 0.01).filter(|v| f(*v)).fold(0.0, f32::max);
            let (long, wide) = (far(&|v| at(v, 0.0)) * 2.0, far(&|v| at(0.0, v)) * 2.0);
            assert!((long - super::long(l.tread[1])).abs() < 0.14 && (0.1..0.22).contains(&wide), "{long} {wide}");
            // Its points are pressed under it, and none of them half a metre beside it.
            let point = |p: [f32; 2]| s.sole[((s.from[1] + super::super::NEAR_SPAN - p[1]) / STEP) as usize * NEAR_SIDE + ((p[0] - s.from[0]) / STEP) as usize];
            assert!(point(m) < 200 && point([m[0] - d[1] * 0.5, m[1] + d[0] * 0.5]) == 255);
        }
        assert!((0..15).all(|n| dent(9, [0.0; 2], n as f32 / 15.0) >= dent(9, [0.0; 2], (n + 1) as f32 / 15.0)));
        let all = said(s.from, NEAR_SIDE, [1.0, 2.0], &soles(&lines, 50_000));
        let was = s.say(&all);
        let (mut near, mut dents) = (0, 0);
        for (i, (a, b)) in s.fine.iter().zip(&plain.fine).enumerate().filter(|(i, _)| *i < NEAR_SIDE * (NEAR_SIDE - ROWS)) {
            let p = [(i % NEAR_SIDE) as f32 + 0.5, NEAR_SIDE as f32 - (i / NEAR_SIDE) as f32 - 0.5].map(|v| v * STEP);
            let off = (p[0] + s.from[0] - 1.0).hypot(p[1] + s.from[1] - 2.0);
            if off > FAR + 0.4 {
                assert_eq!(a, b);
                dents += usize::from(b >> 11 < 31);
            } else if off < FAR - UP_TO[0] - 0.6 {
                // No dent is left: a point has all the snow and names a print, or no car, or says as good as nothing is pressed.
                assert!(a >> 11 == 31 && a & 31 == coats::EVEN || a & 0x7E0 == b & 0x7E0 && [31 << 11 | 31, PRESSED].contains(&(a & !0x7E0)), "{a:x} {b:x}");
                near += usize::from(a & !0x7E0 == 31 << 11 | coats::EVEN);
            }
        }
        assert!(near > 150 && dents > 1000 && all.words.len() > 200, "{near} {dents}");
        // The words lie in the last rows, each once.
        let mut at: Vec<usize> = all.words.iter().map(|w| w.0).collect();
        at.sort_unstable();
        assert!(at.windows(2).all(|w| w[0] < w[1]) && at[0] >= NEAR_SIDE * (NEAR_SIDE - ROWS) && *at.last().unwrap() < NEAR_SIDE * NEAR_SIDE);
        s.unsay(&all, was);
        assert!(s.fine == plain.fine);
    }

    /// On hard ground, a street or a pavement, a print farther off is thinner snow where that is thin: the thinner it is the more of it is gone, and no more where the print
    /// is old. Nothing is pressed there. Elsewhere, and in more snow, it is a dent.
    #[test]
    fn farther_off_a_print_goes_through_thin_snow_to_hard_ground() {
        let lines: Vec<Line> = (0..12).flat_map(|i| walk(80, [-28.0, -20.0 + i as f32 * 3.3], 0.05 * i as f32, 1000)).collect();
        let drawn = |hard: bool, thin: u32, now: u64| {
            let mut s = Sheet { thin, ..Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, now) };
            s.sole.iter_mut().for_each(|v| *v = if hard { 254 } else { 255 });
            s.draw_all(lines.iter().copied(), &[]);
            s
        };
        let dents = drawn(false, 0, 2000);
        let blue = |s: &Sheet, of: u16| s.fine.iter().filter(|c| *c & 31 == of).count();
        assert!(blue(&dents, coats::EVEN) > 1000 && dents.fine == drawn(false, 5, 2000).fine);
        assert!(drawn(true, 0, 2000).fine.iter().zip(&dents.fine).all(|(a, b)| (a >> 11).abs_diff(b >> 11) <= 1 && (a & 0x7FF == b & 0x7FF || (a & b) >> 11 >= 30)));
        // (With more of the cover than that it is seen as all of it.)
        let gone = |s: &Sheet| s.fine.iter().map(|c| u32::from(20u16.saturating_sub(c >> 11))).sum::<u32>();
        let mut last = 0;
        for thin in [2, 3, 5, 7] {
            let (new, old) = (drawn(true, thin, 2000), drawn(true, thin, 55_000));
            assert!(blue(&new, coats::EVEN) == 0 && gone(&new) > last && gone(&old) < gone(&new) * 3 / 4, "{thin}: {} {}", gone(&new), gone(&old));
            last = gone(&new);
        }
        // Each is as firm as chance has it, in the same way wherever the picture is that much farther on.
        let at = |by: f64| lines.iter().map(|l| Sole::of(l, 0.0).unwrap().firm([by, -by])).collect::<Vec<_>>();
        let (some, all) = (at(0.0), at(32.0));
        assert!(some == all && some.iter().all(|f| (0.0..1.0).contains(f)) && some.iter().any(|f| *f < 0.4) && some.iter().any(|f| *f > 0.6));
    }

    /// The number of a print says whether the ground is hard, by its last bit, as long as any with that is left on its patch.
    #[test]
    fn a_name_says_whether_the_ground_is_hard() {
        let spaced = |n: usize, hard: bool| (0..n as u64).map(move |i| spread(i).map(|v| 1.2 + f64::from(v) * 13.0)).map(move |mid| Sole { laid: false, ..Sole::laid(mid, [0.6, 0.8], true, shoe(1, 0), 0.2, 0.0) }.on(hard));
        let named = |all: Vec<Sole>| {
            let said = said([-NEAR_SPAN * 0.5; 2], NEAR_SIDE, [1.0; 2], &all);
            let mut numbers: Vec<u16> = said.prints.iter().flat_map(|p| p.names.iter().map(|n| n.1 >> 5 & 63).collect::<std::collections::HashSet<_>>()).collect();
            numbers.sort_unstable();
            assert!(numbers.windows(2).all(|w| w[0] < w[1]), "{numbers:?}");
            [0, 1].map(|odd| numbers.iter().filter(|n| *n % 2 == odd).count())
        };
        assert_eq!([false, true].map(|hard| named(spaced(12, hard).collect())), [[12, 0], [0, 12]]);
        let both = named(spaced(24, true).enumerate().map(|(i, s)| s.on(i % 3 == 0)).collect());
        assert_eq!(both, [16, 8]);
        // Those that would be too many have the other ones, as they are seen as they would be on the other ground rather than not at all.
        let many = named(spaced(50, true).collect());
        assert!(many[1] == NAMES / 2 && many[0] > 4, "{many:?}");
        // Of what is laid out there are no more.
        let laid = named(spaced(50, true).map(|s| Sole { laid: true, ..s }).collect());
        assert!(laid == [0, NAMES / 2], "{laid:?}");
    }

    /// One that is worn out says so, and no other does, however old it is. Several soles lie over each other there, four in the longer half. Those that are laid out are said all over or not at
    /// all, and nowhere there are more names than the pass draws: nothing is cut off straight. And the pass has the same numbers for them.
    #[test]
    fn worn_out_prints_are_several_soles_and_nothing_is_cut_off() {
        let of = |full: f32| Sole::laid([4.0, 4.0], [0.6, 0.8], true, shoe(1, 3), full, 0.0);
        for hard in [false, true] {
            assert!((0..=60).map(|i| of(i as f32 / 60.0).on(hard)).all(|s| !s.is_worn() && s.over([0.0; 2]).is_none() && s.worn(Some(2)).is_worn() && !s.worn(None).is_worn()));
        }
        assert!(of(1.0).worn(None).full == FULL as u16);
        // They lie as they did while there get more of them.
        let lie = |size: u16| of(0.0).worn(Some(size)).over([0.0; 2]).unwrap();
        assert!((1..SIZES).all(|size| lie(size).chance == lie(0).chance));
        // How much larger they are than one (m²), and how far from its middle they are; and a place that is at the middle of one of them is on it.
        let areas: Vec<f32> = (0..SIZES).map(|size| (0..40).map(|n| {
            let (over, mut on) = (Sole { mid: [n as f64 * 0.37, n as f64 * 0.73], ..of(0.0) }.worn(Some(size)).over([0.0; 2]).unwrap(), 0);
            for i in 0..101 * 101 {
                let at = [(i % 101) as f32 * 0.01 - 0.5, (i / 101) as f32 * 0.01 - 0.5];
                let inside = over.inside(at) > 0.0;
                assert!(!inside || at[0].hypot(at[1]) < REACHES_ON - TORN, "{size} {n} {at:?}");
                on += usize::from(inside);
            }
            on as f32 * 0.0001 / 40.0
        }).sum()).collect();
        assert!(areas.is_sorted() && (0.012..0.02).contains(&areas[0]) && areas[4] > areas[3] * 1.4 && (0.08..0.16).contains(&areas[7]), "{areas:?}");
        for (many, size) in [(12u64, 0), (12, 7), (60, 4), (160, 5), (400, 6)] {
            let mut s = Sheet { thin: 5, ..Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, 2000) };
            let begins = [f64::from(s.from[0] / STEP), f64::from(s.from[1] / STEP) + NEAR_SIDE as f64];
            let all: Vec<Sole> = (0..many).map(|i| {
                let ([x, y], t) = (spread(i).map(|v| f64::from(v * 5.0 - 2.5) / f64::from(STEP)), i as f32 * 1.68);
                Sole::laid([x, y], [t.cos(), t.sin()], i % 2 == 1, shoe(i as u16 % 4, i as u16 % 8), 0.2, 0.0).worn((i % 3 != 2).then_some(size))
            }).collect();
            s.say(&said(s.from, NEAR_SIDE, [0.0; 2], &all));
            let mut there = 0;
            for sole in &all {
                let (over, m, [dx, dy]) = (sole.over(begins), sole.mid.map(|v| (v * f64::from(STEP)) as f32), sole.ahead);
                let places: Vec<[f32; 2]> = (0..67 * 67).map(|i| [(i % 67) as f32 * 0.012 - 0.396, (i / 67) as f32 * 0.012 - 0.396]).filter(|at| {
                    let left = if sole.right { -at[1] } else { at[1] };
                    over.map_or_else(|| in_sole(at[0], left, sole.shoe), |o| o.inside(*at)) > 0.003
                }).map(|[ahead, left]| [m[0] + dx * ahead - dy * left, m[1] + dy * ahead + dx * left]).collect();
                let is = |r: &Read, p: [f32; 2]| (0..2).all(|i| (r.0[i] - f64::from(m[i] - p[i])).abs() < 0.0048) && r.3 == sole.shoe && r.2 == sole.full;
                let said = places.iter().filter(|p| {
                    let found = names(&s.fine, s.from, **p);
                    assert!(found.len() <= usize::from(DRAWN), "{many} {size}: {}", found.len());
                    found.iter().any(|(_, r)| is(r, **p))
                }).count();
                // (But for a corner of a quarter that goes over its edge by less than its edge is torn.)
                let whole = said * 200 >= places.len() * 199;
                assert!(places.len() > 50 && (whole || said == 0 || !has_words(&s, sole, begins)), "{many} {size}: {said} of {}", places.len());
                there += usize::from(whole);
            }
            assert!(there * [1, 2, 4, 9][[12, 60, 160, 400].iter().position(|n| *n == many).unwrap()] >= all.len(), "{there} of {many}");
        }
        let words: Vec<f32> = crate::snow::patch::SNOW_PASS.tail.chunks_exact(4).map(|w| f32::from_le_bytes(w.try_into().unwrap())).collect();
        let times = |v: f32| words.iter().filter(|w| (w.abs() - v.abs()).abs() < 1e-6).count();
        let (from, back) = BACK;
        assert!(LARGER.iter().chain(&BESIDE).chain(&back).chain(&LIES_BY).chain([&from]).filter(|v| **v != 0.5).all(|v| times(*v) >= 4));
    }

    /// Where the foot slid a print is longer at one end, by up to 8 cm: more often on hard ground. It is said up to there, and as the pass draws it.
    #[test]
    fn where_a_foot_slid_its_print_is_longer() {
        let mut s = Sheet { thin: 5, ..Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, 2000) };
        let begins = s.begins();
        let all: Vec<Sole> = (0..900).map(|i| {
            let ([x, y], t) = (spread(i).map(|v| f64::from(v * 40.0 - 20.0) / f64::from(STEP)), i as f32 * 1.68);
            Sole::laid([x, y], [t.cos(), t.sin()], i % 2 == 1, shoe(i as u16 % 4, i as u16 % 8), 0.2, 0.0).on(i % 3 != 0)
        }).collect();
        let slid = |hard: bool| {
            let those: Vec<f32> = all.iter().filter(|s| s.hard == hard).map(|s| s.slid(begins)).collect();
            assert!(those.iter().all(|v| v.abs() <= SLIDES[4]) && those.iter().any(|v| *v > 0.5) && those.iter().any(|v| *v < -0.4));
            those.iter().filter(|v| **v != 0.0).count() as f32 / those.len() as f32
        };
        assert!((0.15..0.25).contains(&slid(false)) && (0.25..0.35).contains(&slid(true)), "{} {}", slid(false), slid(true));
        // The same wherever the picture lies, and however much new snow is in it.
        assert!(all.iter().all(|s| s.slid([begins[0] + 4.0, begins[1] - 64.0]) == s.slid(begins) && (0..WORN).all(|full| Sole { full, ..*s }.slid(begins) == s.slid(begins))));
        s.say(&said(s.from, NEAR_SIDE, [0.0; 2], &all));
        let (mut longest, mut there) = (0.0f32, 0);
        for sole in all.iter().filter(|s| s.off([0.0; 2]) < 9.0) {
            let (slid, m, [dx, dy]) = (sole.slid(begins), sole.mid.map(|v| (v * f64::from(STEP)) as f32), sole.ahead);
            let on: Vec<[f32; 2]> = (0..61 * 61).map(|i| [(i % 61) as f32 * 0.01 - 0.3, (i / 61) as f32 * 0.01 - 0.3]).filter(|[ahead, left]| {
                in_sole(drawn_in(*ahead, slid, sole.shoe), if sole.right { -left } else { *left }, sole.shoe) > 0.003
            }).collect();
            let end = |by: f32| on.iter().map(|at| at[0] * by).fold(0.0, f32::max) * 0.3 / super::long(sole.shoe);
            // (These places are 1 cm apart.)
            assert!((end(1.0) - end(-1.0)) * slid.signum() >= -0.015 && (slid.abs() < 0.4 || (end(1.0) - end(-1.0)).abs() > 0.03), "{slid}: {} {}", end(1.0), end(-1.0));
            longest = longest.max(end(1.0).max(end(-1.0)));
            let places = || on.iter().map(|[ahead, left]| [m[0] + dx * ahead - dy * left, m[1] + dy * ahead + dx * left]);
            let said = places().filter(|p| names(&s.fine, s.from, *p).iter().any(|(_, r)| (0..2).all(|i| (r.0[i] - f64::from(m[i] - p[i])).abs() < 0.0048) && r.3 == sole.shoe)).count();
            assert!(said * 200 >= on.len() * 199 || !has_words(&s, sole, begins), "{slid}: {said} of {}", on.len());
            there += usize::from(slid != 0.0 && has_words(&s, sole, begins));
        }
        assert!((0.21..0.235).contains(&longest) && there > 30, "{longest} {there}");
        let words: Vec<f32> = crate::snow::patch::SNOW_PASS.tail.chunks_exact(4).map(|w| f32::from_le_bytes(w.try_into().unwrap())).collect();
        let times = |v: f32| words.iter().filter(|w| (w.abs() - v).abs() < 1e-6).count();
        let [by, many, less, hard, most] = SLIDES;
        assert!([by, many, less, (less - hard) * 0.5, most, SLIDES_FROM].iter().all(|v| times(*v) >= 4));
    }

    /// Whether some point of the picture names it.
    fn has_words(s: &Sheet, sole: &Sole, begins: [f64; 2]) -> bool {
        let w = sole.words(begins);
        s.fine[(NEAR_SIDE - ROWS) * NEAR_SIDE..].chunks_exact(2).any(|c| c == w)
    }

    /// A paw is no wider than the animal's foot: it has no dent, is only said, by the kind that no shoe has, and is gone
    /// once much new snow is in it. The pass has the same size for it.
    #[test]
    fn a_paw_is_said_as_small_as_it_is() {
        let paw = |x: f32, hips: f32| paw_at([x, 0.4, 0.0], [0.6, 0.8], hips, 0.0, 1000, Others);
        let lines = [paw(-1.5, 0.24), paw(-0.5, 0.6), paw(0.5, 1.0), paw(1.5, 1.3)];
        assert_eq!(lines.map(|l| l.tread[0] - PAW), [0, 1, 2, 3]);
        let mut s = sheet([0.0; 2], &lines, 1000);
        assert!(s.fine.iter().all(|c| c >> 11 == 31) && lines.iter().all(|l| Mark::of(l, 0.0).is_none()));
        let all = said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines, 1000));
        s.say(&all);
        for (kind, l) in lines.iter().enumerate() {
            let found = read(&s.fine, s.from, mid(l));
            assert!(found.len() == 1 && found[0].2 == FULL as u16 && usize::from(found[0].3 >> 2 & 1) * 2 + usize::from(found[0].4) == kind, "{found:?}");
            assert!((long(found[0].3) - [0.255, 0.295][kind / 2]).abs() < 0.016);
        }
        assert!(soles(&lines, 59_000).is_empty());
        // By the number the pass has: full and the kind are so many of 64, and the first kind is 60 of them.
        let half = |kind: f32| (60.0 + kind) / 64.0 * (PAWS[1] * 64.0) - 1.0;
        let times = crate::snow::patch::SNOW_PASS.tail.chunks_exact(4).filter(|w| f32::from_le_bytes([w[0], w[1], w[2], w[3]]) == PAWS[1] * 64.0).count();
        assert!(times == 4 && (half(0.0) - PAWS[0]).abs() < 1e-5 && (half(3.0) - 0.071).abs() < 1e-5, "{times}");
    }

    /// Of more than can be said those that people about left are all said, wherever they are, and then the nearest of those laid out with a pavement.
    #[test]
    fn prints_of_people_about_go_before_those_laid_out() {
        let lines: Vec<Line> = (0..6).flat_map(|i| walk(20, [-7.0, 8.0 + i as f32 * 0.7], 0.0, 1000)).collect();
        let left: Vec<Sole> = soles(&lines, 2000);
        let laid = |n: usize| (0..n as u64).map(|i| spread(i).map(|v| (f64::from(v) * 39.0 - 19.5) / f64::from(STEP))).map(|mid| Sole::laid(mid, [0.6, 0.8], true, shoe(1, 3), 0.2, 0.0));
        for (n, most) in [(500, 620), (4000, MOST)] {
            let mut s = Soles::default();
            assert!(s.look([0.0; 2], true, 2000, |_, _| left.iter().copied().chain(laid(n)).collect()));
            assert!(s.all.len() == most && s.all[..120] == left[..], "{n}: {}", s.all.len());
            // The nearest of them.
            let off = |s: &Sole| s.off([0.0; 2]);
            let far = s.all[120..].iter().map(off).fold(0.0, f32::max);
            assert_eq!(laid(n).filter(|s| off(s) <= far).count(), most - 120);
            // Farther off than all of these are known none is said, or the others there would have neither words nor dents.
            let blocks = s.said([-60.0; 2], NEAR_SIDE).blocks.iter().map(|b| [b % (NEAR_SIDE / 4), b / (NEAR_SIDE / 4)].map(|v| (v as f32 * 4.0 + 2.0) * STEP - 60.0)).map(|[x, y]| x.hypot(y));
            let farthest = blocks.fold(0.0, f32::max);
            assert!(if most == MOST { far < FAR - 3.0 && farthest < far + 0.1 } else { farthest > FAR - 1.0 }, "{n}: {far} {farthest}");
        }
    }

    /// How high the camera is over them counts for how far off they are: from above fewer are said, and at last none; near the ground it makes no difference.
    #[test]
    fn from_above_prints_are_dents_at_last() {
        let lines: Vec<Line> = (0..80).flat_map(|i| walk(40, [(i % 2) as f32 * 29.0 - 29.0, (i / 2) as f32 * 1.45 - 29.0], 0.0, 1000)).collect();
        let said = |high: f32| {
            let mut s = Soles::default();
            let any = s.look([0.0; 2], true, 2000, |_, _| soles(&lines, 2000).into_iter().step_by(2).map(|s| s.below(high)).collect());
            let off = s.said([-60.0; 2], NEAR_SIDE).blocks.iter().map(|b| [b % (NEAR_SIDE / 4), b / (NEAR_SIDE / 4)].map(|v| (v as f32 * 4.0 + 2.0) * STEP - 60.0)).map(|[x, y]| x.hypot(y));
            (any, off.fold(0.0, f32::max))
        };
        assert_eq!(said(0.0), said(NEAR_BY));
        for (high, far) in [(1.8, FAR), (6.0, 27.35), (10.0, 26.15), (20.0, 19.6)] {
            assert!(said(high).0 && (said(high).1 - far).abs() < 0.35, "{high}: {:?}", said(high));
        }
        assert_eq!([said(FAR + BEYOND_THEM), said(60.0)], [(false, 0.0); 2]);
    }

    /// Where so many lie on each other that they share the points, hardly anything of them is missing.
    #[test]
    fn trodden_ground_has_all_its_prints() {
        for (many, least) in [(100, 0.996), (320, 0.965)] {
            let lines: Vec<Line> = (0..many).map(|i| {
                let ([x, y], t) = (spread(i), i as f32 * 1.68);
                sole_at([x * 5.0 - 2.5, y * 5.0 - 2.5, 2.0], [t.cos(), t.sin()], i % 2 == 1, shoe(i as u16 % 4, i as u16 % 8), 0.0, 1000 + i, Player)
            }).collect();
            let mut s = sheet([0.0; 2], &lines, 2000);
            s.say(&said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines, 2000)));
            let (mut all, mut whole) = (0, 0);
            for p in (0..250_000).map(|i| [(i % 500) as f32 * 0.01 - 2.5, (i / 500) as f32 * 0.01 - 2.5]) {
                let on: Vec<&Line> = lines.iter().filter(|l| (l.b[0] - p[0]).abs() + (l.b[1] - p[1]).abs() < 0.4 && inside(l, p) > 0.0).collect();
                if !on.is_empty() {
                    all += 1;
                    // Any of them there will do, as it is as low as the others.
                    whole += usize::from(read(&s.fine, s.from, p).iter().any(|r| on.iter().any(|l| is(r, p, l))));
                }
            }
            assert!(all > 15_000 && whole as f32 > all as f32 * least, "{many}: {whole} of {all}");
        }
    }

    /// What else lies there keeps its points, and a block its first two; a print goes on up to a tyre's dent.
    #[test]
    fn a_print_takes_no_others_points() {
        let track = Line { a: [-6.0, 0.4], b: [6.0, 0.9], at: 1000, half: HALF, z: [high(2.0); 2], whose: Others, pressed: false, pass: Way::new(1).pass(), tread: [0, 21_000] };
        let body = Line { a: [-3.0, -2.0], b: [-2.4, -2.1], at: 1000, half: 0.2, z: [high(2.0); 2], whose: Others, pressed: true, pass: 0, tread: [0; 2] };
        let bare = Line { a: [2.0, -2.0], b: [3.0, -2.0], half: 0.8, pressed: false, ..body };
        let (others, paws) = ([track, body, bare], [print_at([0.0, -3.0, 2.0], [1.0, 0.0], [-0.02, 0.03], 0.0, 1000, Others)]);
        let mut lines: Vec<Line> = others.into_iter().chain(paws).collect();
        let (without, alone) = (sheet([0.0; 2], &lines, 2000), lines.len());
        lines.extend((0..14).flat_map(|i| walk(12, [-4.0 + i as f32 * 0.6, -4.0], 1.3 + i as f32 * 0.05, 1500)));
        let mut s = sheet([0.0; 2], &lines, 2000);
        let all = said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines[alone..], 2000));
        s.say(&all);
        let named = |i: usize| s.fine[i] >> 11 == 31 && s.fine[i] & 31 == coats::EVEN;
        // But for how high it is, and what is pressed so little that nothing is seen of it.
        for i in (0..NEAR_SIDE * (NEAR_SIDE - ROWS)).filter(|&i| without.fine[i] >> 11 < 25) {
            assert_eq!(s.fine[i] & !0x7E0, without.fine[i] & !0x7E0, "{i}");
        }
        let row = NEAR_SIDE / 4;
        assert!((0..row * (row - ROWS / 4)).all(|b| !named((b / row * NEAR_SIDE + b % row) * 4) && !named((b / row * NEAR_SIDE + b % row) * 4 + 1)));
        // A sole half in the track, or half under who lies there, is named up to where that is seen: so far out.
        let (mut seen, mut lacks) = ([0; 2], [0; 2]);
        for l in &lines[alone..] {
            for p in about(l).filter(|p| inside(l, *p) > 0.0) {
                let t = (p[0] + 3.0).clamp(0.0, 0.6);
                let off = [(p[1] - 0.65 - p[0] * 0.0417).abs() - HALF, (p[0] + 3.0 - t).hypot(p[1] + 2.0 + t / 6.0) - 0.2];
                for i in (0..2).filter(|&i| (0.045..0.2).contains(&off[i])) {
                    seen[i] += 1;
                    lacks[i] += usize::from(!read(&s.fine, s.from, p).iter().any(|r| is(r, p, l)));
                }
            }
        }
        assert!(seen.iter().zip(lacks).all(|(seen, lacks)| *seen > 200 && lacks * 40 < *seen), "{lacks:?} of {seen:?}");
    }

    /// Where a helicopter's wind left thin snow, and next to somebody who lies, the points say other things: a print
    /// that reaches there is the dent it was, all of it. The others are said as ever.
    #[test]
    fn where_points_say_other_things_a_print_is_a_dent() {
        let body = Line { a: [-3.0, 0.2], b: [-2.6, 0.3], at: 5000, half: 0.15, z: [high(2.2); 2], whose: Others, pressed: true, pass: 0, tread: LAIN };
        let lines: Vec<Line> = (0..9).flat_map(|i| walk(18, [-6.5, -3.5 + i as f32 * 0.8], 0.04 * i as f32, 1000)).collect();
        let mut store = Store::default();
        (0..40).for_each(|i| _ = store.blow(&Gust { by: 0, mid: [12.0, 0.0], z: 2.0, wind: 1.0, passed: 0.05, now: 6000 + i * 50 }, 60_000));
        let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, 9000);
        s.draw_all(lines.iter().copied().chain([body]), &store.swept.into_values().collect::<Vec<_>>());
        let (plain, press) = (s.fine.clone(), s.press.clone());
        let all = said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines, 9000));
        let was = s.say(&all);
        assert!(s.press == press);
        let row = NEAR_SIDE / 4;
        let his = |i: usize| s.height[i / NEAR_SIDE / 4 * row + i % NEAR_SIDE / 4] & HIS != 0;
        let (mut others, mut count) = ([0; 2], [0; 2]);
        for i in 0..NEAR_SIDE * (NEAR_SIDE - ROWS) {
            if s.blown[i] < BLEW || his(i) {
                assert_eq!(s.fine[i], plain[i], "{i}");
                others[usize::from(his(i))] += 1;
            }
        }
        for l in &lines {
            let m = mid(l);
            let named = about(l).any(|p| read(&s.fine, s.from, p).iter().any(|r| is(r, p, l)));
            if named {
                assert!(about(l).filter(|p| inside(l, *p) > 0.0).all(|p| read(&s.fine, s.from, p).iter().any(|r| is(r, p, l))), "{m:?}");
            } else {
                let [x, y] = [(m[0] - s.from[0]) / STEP, (s.from[1] + super::super::NEAR_SPAN - m[1]) / STEP].map(|v| v as usize);
                assert!((0..9).map(|i| (y + i / 3 - 1) * NEAR_SIDE + x + i % 3 - 1).all(|i| s.fine[i] == plain[i]), "{m:?}");
            }
            count[usize::from(named)] += 1;
        }
        assert!(others[0] > 2000 && others[1] > 60 && count[0] > 30 && count[1] > 70, "{others:?} {count:?}");
        s.unsay(&all, was);
        assert!(s.fine == plain);
        // Next to who lies the pass takes the points below a block's first two for these, if others pressed them.
        let mut left = 0;
        for i in 0..40 {
            let [x, y] = spread(i).map(|v| v * 1.6 - 0.8);
            let other = Line { a: [x - 2.9, y + 0.2], b: [x - 2.7, y + 0.3], z: [high(2.0); 2], tread: [0; 2], ..body };
            let mut s = sheet([0.0; 2], &[&lines[..], &[body, other]].concat(), 9000);
            s.say(&all);
            let lies = |b: usize| (0..9).any(|k| s.height[b + k / 3 * row + k % 3 - row - 1] & HIS != 0);
            for n in all.prints.iter().flat_map(|p| &p.names).map(|n| n.0).filter(|n| n % 4 < 2 && n / NEAR_SIDE % 4 == 1) {
                if lies(n / NEAR_SIDE / 4 * row + n % NEAR_SIDE / 4) && (coats::EVEN..31).contains(&(s.fine[n - NEAR_SIDE] & 31)) {
                    assert!(s.fine[n] & 31 != coats::EVEN || s.fine[n] >> 11 < 31, "{i}");
                    left += 1;
                }
            }
        }
        assert!(left > 5, "{left}");
    }

    /// In slush a print near the camera is the one that is seen farther off, through to the ground: with its names about it no point there would say
    /// how dirty the snow is, and that would be clean. Where the snow is only a little dirty it is said.
    #[test]
    fn a_print_in_slush_is_not_said() {
        let (lines, row) = (walk(16, [-6.0, 0.0], 0.0, 1000), NEAR_SIDE / 4);
        let mut s = sheet([0.0; 2], &lines, 9000);
        for i in 0..s.dirt.len() {
            s.dirt[i] = if i % NEAR_SIDE < NEAR_SIDE / 2 { SLUSH - 1 } else { SLUSH | ALL_SLUSH };
        }
        (0..row * row).for_each(|i| _ = s.spread(i % row, i / row, false));
        let plain = s.fine.clone();
        let all = said(s.from, NEAR_SIDE, [0.0; 2], &soles(&lines, 9000));
        let was = s.say(&all);
        let (mut same, mut others, mut low) = ([0; 2], [0; 2], 0);
        for i in all.prints.iter().flat_map(|p| &p.names).map(|n| n.0) {
            let at = usize::from(s.dirt[i] >= ALL_SLUSH);
            *(if s.fine[i] == plain[i] { &mut same[at] } else { &mut others[at] }) += 1;
            low += usize::from(at > 0 && s.fine[i] >> 11 < 20);
        }
        s.unsay(&all, was);
        assert!(s.fine == plain);
        assert!(others[0] > 15 && others[1] == 0 && same[1] > 10 && low > 10, "{same:?} {others:?} {low}");
    }

    /// A print lies where it lay to the bit as the picture moves on, and as it is drawn anew.
    #[test]
    fn a_print_stays_where_it_is() {
        let mut store = Store::default();
        let lines: Vec<Line> = (0..6).flat_map(|i| walk(20, [-5326.0, 3474.0 + i as f32 * 0.8], 0.3 * i as f32, 1000)).collect();
        lines.iter().for_each(|l| store.add(*l));
        let mut s = None;
        let mut were: Vec<(Line, Read)> = Vec::new();
        let mut places = Vec::new();
        for i in 0..30 {
            let cam = [-5326.0 + i as f32 * 0.37, 3474.0 + i as f32 * 0.21];
            let at = [cam[0] - cam[0].rem_euclid(5.0), cam[1] - cam[1].rem_euclid(4.0)];
            Sheet::lay(&mut s, at, NEAR_SIDE, 0.0, 2000, &store.around([at[0] - 60.0, at[1] - 60.0], 120.0));
            let s = s.as_mut().unwrap();
            let all = said(s.from, NEAR_SIDE, cam, &store.soles(cam, FAR + REACHES, 2000));
            let was = s.say(&all);
            if places.is_empty() {
                places = lines.iter().filter(|l| (l.a[0] - cam[0]).hypot(l.a[1] - cam[1]) < 8.0).collect();
                assert!(places.len() > 40);
            }
            // (Those that are said from there.)
            places.retain(|l| Sole::of(l, 0.0).unwrap().is_said(cam));
            were.retain(|(l, _)| Sole::of(l, 0.0).unwrap().is_said(cam));
            let are: Vec<Read> = places.iter().map(|l| *read(&s.fine, s.from, mid(l)).iter().find(|r| is(r, mid(l), l)).unwrap()).collect();
            // But for what is lost as that is counted from another corner.
            let same = |(a, b): (&Read, &Read)| (a.1, a.2, a.3, a.4) == (b.1, b.2, b.3, b.4) && a.0.iter().zip(b.0).all(|(a, b)| (a - b).abs() < 1e-9);
            assert!(were.is_empty() || are.len() == were.len() && are.iter().zip(were.iter().map(|w| &w.1)).all(same), "{i}");
            were = places.iter().map(|l| **l).zip(are).collect();
            s.unsay(&all, was);
        }
        assert!(s.unwrap().from != [-5386.0, 3414.0]);
    }

    /// They are looked at again once he went on, new ones came or it is time; and are another picture only if
    /// they are others, or he went on.
    #[test]
    fn they_are_said_again_when_it_matters() {
        let lines = walk(10, [0.0; 2], 0.3, 1000);
        let (mut s, asked) = (Soles::default(), std::cell::Cell::new(0));
        let mut look = |cam: f32, new: bool, now: u64, lines: &[Line]| {
            asked.set(0);
            let other = s.look([cam, 0.0], new, now, |_, _| {
                asked.set(1);
                soles(lines, now)
            });
            (asked.get() == 1, other)
        };
        assert_eq!(look(0.0, false, 1000, &[]), (true, false));
        assert_eq!(look(0.0, false, 1100, &lines), (false, false));
        assert_eq!(look(0.0, true, 1110, &lines), (true, true));
        assert_eq!(look(0.5, true, 1120, &lines), (true, false)); // one farther off
        assert_eq!(look(0.6, false, 1500, &lines), (false, false));
        assert_eq!(look(0.7, false, 1530, &lines), (true, false));
        assert_eq!(look(0.8, false, 1540, &lines), (false, false));
        assert_eq!(look(1.0, true, 1550, &lines), (true, true)); // farther from where they were said
        assert_eq!(look(1.0, false, 40_000, &lines), (true, true)); // snow fell into them
        assert_eq!(look(1.0, false, 40_100, &lines), (false, false));
        assert_eq!(look(9.0, false, 40_110, &[]), (true, true));
        assert_eq!(look(20.0, false, 40_120, &[]), (true, false));
        // Of very many the nearest.
        let many: Vec<Line> = (0..80).flat_map(|i| walk(30, [-10.0, i as f32 * 0.3 - 12.0], 0.0, 41_000)).collect();
        assert_eq!(look(0.0, true, 41_100, &many), (true, true));
        let far = (s.all.len(), s.all.iter().map(|s| s.off([0.0; 2])).fold(0.0, f32::max));
        assert!((MOST..MOST + 4).contains(&far.0) && (10.0..14.5).contains(&far.1), "{far:?}");
        let from = [-60.0, -60.0].map(|v: f32| (v / STEP).round() * STEP);
        let blocks = &s.said(from, NEAR_SIDE).blocks;
        let off = |b: usize| ((b % 256) as f32 * 4.0 * STEP + from[0] + 0.23).hypot(from[1] + 120.0 - (b / 256) as f32 * 4.0 * STEP - 0.23);
        assert!(blocks.len() > 700 && blocks.iter().all(|b| off(*b) <= far.1 + 0.01));
        s.clear();
        assert!(s.said(from, NEAR_SIDE).prints.is_empty());
    }

    /// A new print takes the place of an older one where that hardly adds to it, or where very many lie: so there
    /// are never more about a place than can be said.
    #[test]
    fn a_new_print_is_kept_for_an_old_one() {
        let mut store = Store::default();
        let l = |x: f32, y: f32, at: u64| sole_at([x, y, 1.0], [1.0, 0.0], false, shoe(1, 6), 0.0, at, Player);
        (0..20).for_each(|i| store.add(l(1.0 + i as f32 * 0.7, 2.0, 1000 + i)));
        store.add(Line { tread: [0; 2], pressed: false, ..l(1.0, 2.0, 900) });
        assert!(store.makes_room(&l(0.6, 2.0, 3000), false) && !store.makes_room(&l(0.6, 2.0, 3000), true) && store.all() == 21);
        assert!(store.makes_room(&l(1.75, 2.0, 3000), true));
        store.add(l(1.75, 2.0, 3000));
        assert_eq!((store.all(), store.count[1]), (21, 21));
        let ahead = long(shoe(1, 6)) * 0.283;
        let found = store.soles([1.8, 2.0], 0.3, 3000);
        assert!(found.len() == 1 && (found[0].off([1.75 + ahead, 2.0])) < 0.001, "{found:?}");
        // The newest first, and none filled up while it is new.
        let all = store.soles([5.0, 2.0], 50.0, 1000 + stays().of(Player) * 3 / 4);
        assert!(all.len() == 20 && (all[0].off([1.75 + ahead, 2.0])) < 0.001 && all[0].full < all[1].full && all[1].full > 7, "{:?}", all.iter().map(|s| s.full).collect::<Vec<_>>());
        // His last two stay, if he treads on them again: he may stand there.
        assert!(!store.makes_room(&l(14.3, 2.1, 3100), true) && store.makes_room(&l(12.9, 2.1, 3100), true) && store.all() == 20);
        // Many walk there.
        for i in 0..3000u64 {
            let [x, y] = spread(i);
            let new = l(x * 4.0 + 18.0, y * 4.0 + 18.0, 4000 + i);
            assert!(store.makes_room(&new, false));
            store.add(new);
        }
        // Away from where they end there are as many as that about each.
        let all = store.soles([20.0; 2], 4.0, 8000);
        let many = |s: &Sole| all.iter().filter(|o| o.off(s.mid.map(|v| v as f32 * STEP)) < 0.95).count();
        let about: Vec<usize> = all.iter().filter(|s| s.off([20.0; 2]) < 1.0).map(many).collect();
        let mean = about.iter().sum::<usize>() / about.len();
        assert!((25..=40).contains(&mean) && about.iter().all(|n| *n < 60) && all.len() > 180, "{mean} {about:?} {}", all.len());
        // All of those have a name on each patch they reach.
        let s = said([-40.0 / STEP, -40.0 / STEP].map(|v: f32| v.round() * STEP), NEAR_SIDE, [20.0; 2], &all);
        let mut names = HashMap::new();
        s.words.iter().for_each(|w| *names.entry(w.0 % NEAR_SIDE / (NAMES * WORDS) + w.0 / NEAR_SIDE * 8).or_insert(0) += 1);
        assert!(names.len() > 8 && names.values().all(|n| *n < NAMES * WORDS), "{:?}", names.values());
    }

    /// Rows of prints that go away from the camera, for the pass: what is said of them near it has to look like the dents they are farther off. One of each shoe
    /// after the other, every half a metre, first those of people about and then, beyond a gap, those laid out.
    #[test]
    #[ignore = "writes pictures"]
    fn prints_near_and_far_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let now = 1_000_000;
        let lines: Vec<Line> = (0..7).flat_map(|row| (0..80u16).map(move |i| {
            let turn = if i % 2 == 0 { 0.0f32 } else { std::f32::consts::FRAC_PI_2 };
            sole_at([2.0 + f32::from(i) * 0.6, f32::from(row) * 0.9 - 2.7, 0.0], [turn.cos(), turn.sin()], i % 4 < 2, shoe((i + row) % 4, (i * 3 + row) % 8), 0.0, now, Others)
        })).collect();
        let write = |s: &Sheet, name: &str| std::fs::write(format!("{dir}/{name}.565"), s.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        // On soft ground, and on hard ground in thin snow.
        for (name, thin) in [("rows", 0), ("rows_thin", THIN[2])] {
            let mut s = Sheet { thin, ..Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, now) };
            s.sole.fill(if thin > 0 { 254 } else { 255 });
            s.draw_all(lines.iter().copied(), &[]);
            let mut words = super::super::tile_words(s.from, 0.0);
            words[11] |= thin << super::super::HOW_THIN.trailing_zeros();
            std::fs::write(format!("{dir}/{name}.txt"), words.map(|w| w.to_string()).join(" ")).unwrap();
            // First as if all were far off.
            write(&s, &format!("{name}_far"));
            let all: Vec<Sole> = soles(&lines, now).into_iter().map(|s| s.on(thin > 0)).collect();
            s.say(&said(s.from, NEAR_SIDE, [0.0; 2], &all));
            write(&s, name);
        }
        write(&sheet([0.0; 2], &[], now), "rows_none");
    }

    /// What is kept of the prints from look to look gives the same as if each were worked out anew, wherever the camera goes, also while they fill up and on a picture that has moved on.
    #[test]
    fn what_is_kept_of_the_prints_changes_nothing() {
        let all = |full: f32| -> Vec<Sole> {
            (0..300u64).map(|i| {
                let ([x, y], turn) = (spread(i), i as f32 * 1.7);
                let mid = [(x * 36.0 - 18.0) / STEP, (y * 30.0 - 15.0) / STEP].map(|v| f64::from(v) + 1000.0);
                let print = Sole::laid(mid, [turn.cos(), turn.sin()], i % 2 == 0, shoe(i as u16 % 4, i as u16 / 4 % 8), (full + (i % 7) as f32 / 9.0).min(1.0), (i % 11) as f32 / 11.0);
                if i % 5 == 0 { print.on(false) } else { print.worn((i % 3 == 0).then_some(i as u16 % 8)) }
            }).collect()
        };
        let mut shapes = Shapes::default();
        for (step, (cam, from)) in [([0.0f32, 0.0], [0i32, 0]), ([0.8, 0.1], [0, 0]), ([5.0, -3.0], [32, -64]), ([6.0, -3.0], [36, -64]), ([-14.0, 9.0], [-160, 32])].into_iter().enumerate() {
            let cam = cam.map(|v| v + 1000.0 * STEP);
            let from = [0, 1].map(|k| ((cam[k] / STEP - NEAR_SIDE as f32 * 0.5) / 32.0).floor() * 32.0 * STEP + (from[k] % 32) as f32 * STEP);
            let these = all(step as f32 * 0.1);
            let (kept, anew) = (shapes.said(from, NEAR_SIDE, cam, &these), said(from, NEAR_SIDE, cam, &these));
            assert!(kept.words.len() > 200 && format!("{kept:?}") == format!("{anew:?}"), "{step}");
        }
        assert!(shapes.of.len() < 1000);
    }

    /// Which prints there are about somebody on a busy pavement does not go by where the camera is: as it moves none comes there and none goes, whether they are said yet or dents.
    #[test]
    fn the_same_prints_are_there_wherever_the_camera_is() {
        use super::super::paths::made::along;
        use super::super::ruts::made::{left_at, paved, street};
        let walks = [along([-55.0, 4.0], [55.0, 4.0], 2.6, 0.1, 3), along([-55.0, 12.0], [55.0, 12.0], 2.6, 0.1, 7)].concat();
        let mut store = Store { ruts: paved(&[street([-300.0, -106.0], [300.0, -106.0], [1, 1], 9)], &walks, [0.0; 2], 260.0), ..Store::default() };
        store.ruts.left = left_at(12.0, [0.0; 2], 0.0);
        let (from, him) = ([-512.0 * STEP; 2], [0.0f32, 8.0]);
        // The points near him that name a print, each with its words.
        let named = |by: [f32; 2]| -> (HashMap<usize, [u16; 2]>, HashSet<(usize, usize)>) {
            let cam = [him[0] + by[0], him[1] + by[1]];
            let all = said(from, NEAR_SIDE, cam, &store.soles(cam, FAR + REACHES, 1000));
            let words: HashMap<usize, u16> = all.words.iter().copied().collect();
            let off = |i: usize| ((i % NEAR_SIDE) as f32 * STEP + from[0] - him[0]).hypot((NEAR_SIDE - i / NEAR_SIDE) as f32 * STEP + from[1] - him[1]);
            let names = all.prints.iter().flat_map(|p| &p.names).filter(|n| off(n.0) < 15.0);
            let names = names.map(|&(i, name, _)| {
                let patch = i / NEAR_SIDE / PATCH % PATCHES * PATCHES + i % NEAR_SIDE / PATCH % PATCHES;
                let to = (NEAR_SIDE - ROWS) * NEAR_SIDE + (patch * NAMES + usize::from(name >> 5 & 63)) * WORDS;
                (i, [words[&to], words[&(to + 1)]])
            }).collect();
            (names, all.prints.iter().filter(|p| !p.dent.is_empty()).map(|p| (p.dent[0], p.dent.len())).filter(|p| off(p.0) < 22.0).collect())
        };
        let (was, there) = named([0.0; 2]);
        assert!(was.len() > 1000 && there.len() > 800, "{} {}", was.len(), there.len());
        for by in [[0.9, 0.0], [3.0, 2.0], [-4.0, -1.0], [0.0, 4.5], [-2.0, -3.5]] {
            let (is, there_now) = named(by);
            let others = was.iter().filter(|(i, w)| is.get(i) != Some(w)).count() + is.keys().filter(|i| !was.contains_key(i)).count();
            assert_eq!((others, there.symmetric_difference(&there_now).count()), (0, 0), "{by:?}: of {} and {}, {} and {}", was.len(), is.len(), there.len(), there_now.len());
        }
    }

    /// How long it takes to say so many, as close as on a pavement where many walk, and to put that into the picture and take it out again.
    #[test]
    #[ignore = "tells times"]
    fn time_of_many_prints() {
        for (many, worn) in [(1, false), (50, false), (200, false), (900u64, false), (900, true), (2000, true)] {
            let all: Vec<Sole> = (0..many).map(|i| {
                let ([x, y], turn) = (spread(i), i as f32 * 1.7);
                Sole::laid([(x * 25.0 - 12.5) / STEP, (y * 5.0 - 2.5) / STEP].map(f64::from), [turn.cos(), turn.sin()], i % 2 == 0, shoe(i as u16 % 4, i as u16 / 4 % 8), i as f32 / many as f32, 0.0).worn((worn && i % 3 != 2).then_some(i as u16 % 8))
            }).collect();
            // (The least of them: others use the processor, too.)
            let (mut s, mut took, mut shapes) = (sheet([0.0; 2], &[], 2000), [f32::MAX; 3], Shapes::default());
            for _ in 0..100 {
                let from = std::time::Instant::now();
                let is = said(s.from, NEAR_SIDE, [0.0; 2], &all);
                let said = from.elapsed();
                let was = s.say(&is);
                s.unsay(&is, was);
                let in_and_out = from.elapsed() - said;
                let from = std::time::Instant::now();
                shapes.said(s.from, NEAR_SIDE, [0.0; 2], &all);
                took = [took[0].min(said.as_secs_f32() * 1000.0), took[1].min(in_and_out.as_secs_f32() * 1000.0), took[2].min(from.elapsed().as_secs_f32() * 1000.0)];
            }
            println!("{many}{}: said in {:.2} ms, with what is kept of them in {:.2} ms, in and out in {:.2} ms", if worn { ", many of them worn out" } else { "" }, took[0], took[2], took[1]);
        }
    }

    /// A picture of large and small prints, each fuller of new snow than the one before it, from none to nearly all, and
    /// between them paws of each size; to be run through the pass' program.
    #[test]
    #[ignore = "writes pictures"]
    fn prints_that_fill_up_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let (now, stay) = (1_000_000, stays().of(Others));
        let lines: Vec<Line> = (0..16u64).map(|i| {
            let (n, small) = (i % 8, i / 8);
            let at = [n as f32 * 0.42 - 1.47, 0.35 - small as f32 * 0.7, 0.0];
            let l = sole_at(at, [1.3f32.cos(), 1.3f32.sin()], n % 2 == 1, shoe(n as u16 % 4, if small == 0 { 6 } else { 3 }), 0.0, now, Others);
            // New snow is in it from the half of its time on.
            Line { at: now - stay / 2 - stay * n / 15, ..l }
        }).chain([0.2, 0.6, 1.0, 1.3].into_iter().zip(0u8..).map(|(hips, n)| paw_at([f32::from(n) * 0.42 - 0.63, 0.0, 0.0], [0.0, 1.0], hips, 0.0, now, Others))).collect();
        let mut s = sheet([0.0; 2], &lines, now);
        let all: Vec<Sole> = lines.iter().filter_map(|l| Sole::of(l, l.filled(now, Stay::from(stay)))).collect();
        println!("{:?}", all.iter().map(|s| s.full).collect::<Vec<_>>());
        s.say(&said(s.from, NEAR_SIDE, [0.0; 2], &all));
        std::fs::write(format!("{dir}/fills.565"), s.fine.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        std::fs::write(format!("{dir}/fills.txt"), super::super::tile_words(s.from, 0.0).iter().map(u32::to_string).collect::<Vec<_>>().join(" ")).unwrap();
    }

    /// What people leave, for the pass, as seen from places about (CAMERAS: "x,y x,y"), and with the dents alone: a
    /// man and a woman who go by each other, a runner, a car's track across them, one who stood about, prints that
    /// fill up, a trodden place and who lay there.
    #[test]
    #[ignore = "writes pictures"]
    fn shoes_to_look_at() {
        let dir = std::env::var("PICTURES").unwrap_or("/tmp".into());
        let now = 1_000_000;
        let mut lines = Vec::new();
        let mut goes = |n: usize, from: [f32; 2], turn: f32, stride: f32, shoe: u16, used: f32| {
            for i in 0..n {
                let (right, by) = (i % 2 == 1, i as f32 * stride + (i * 7 % 5) as f32 * 0.012);
                let (side, turned) = (if right { -0.085 } else { 0.085 }, turn + 0.05 * (i as f32 * 0.4).sin());
                let ankle = [from[0] + turn.cos() * by - turn.sin() * side, from[1] + turn.sin() * by + turn.cos() * side, 0.0];
                let out = turned + side * 1.5;
                let l = sole_at(ankle, [out.cos(), out.sin()], right, shoe, 0.0, now, Others);
                lines.push(Line { at: now - (stays().of(Others) as f32 * used) as u64, ..l });
            }
        };
        goes(20, [-6.0, 0.0], 0.12, 0.74, shoe(3, 6), 0.01);
        goes(20, [7.0, 1.3], 3.2, 0.62, shoe(0, 2), 0.01);
        goes(12, [-7.0, -1.6], -0.03, 1.25, shoe(2, 5), 0.01);
        for (y, used) in [(-3.0, 0.65), (-3.7, 0.8), (-4.4, 0.92)] {
            goes(18, [-6.0, y], 0.0, 0.72, shoe(1, 6), used);
        }
        for i in 0..90 {
            let [x, y] = spread(i);
            goes(1, [x * 3.0 - 5.0, y * 3.0 + 3.6], i as f32 * 1.7, 0.7, shoe(i as u16 % 4, i as u16 * 3 % 8), 0.01);
        }
        [0.0, 0.2, 0.9, 1.5].iter().for_each(|t| goes(2, [2.6 + t * 0.12, -0.7 + t * 0.2], *t, 0.05, shoe(1, 7), 0.01));
        goes(4, [2.9, 4.4], 0.5, 0.7, shoe(1, 7), 0.01);
        for y in [-0.75, 0.75] {
            let d = [0.35f32, 1.0];
            lines.push(Line { a: [0.6 + y - 9.0 * d[0], -9.0], b: [0.6 + y + 9.0 * d[0], 9.0], at: now, half: HALF, z: [0; 2], whose: Others, pressed: false, pass: Way::new(3).pass(), tread: [0, 32_900] });
        }
        let body = |a: [f32; 2], b: [f32; 2], half: f32| Line { a, b, at: now, half, z: [0; 2], whose: Others, pressed: true, pass: 0, tread: [0; 2] };
        lines.extend([body([4.0, 5.0], [4.5, 5.1], 0.2), body([4.0, 5.0], [3.1, 4.8], 0.09), body([4.0, 5.0], [3.1, 5.2], 0.09)]);
        let write = |s: &Sheet, name: &str| {
            let all: Vec<u8> = s.fine.iter().flat_map(|c| c.to_le_bytes()).collect();
            std::fs::write(format!("{dir}/{name}.565"), all).unwrap();
        };
        let mut s = sheet([0.0; 2], &lines, now);
        let words: Vec<String> = super::super::tile_words(s.from, 0.0).iter().map(u32::to_string).collect();
        std::fs::write(format!("{dir}/shoes.txt"), words.join(" ")).unwrap();
        // As they were till now: dents where the ankles are.
        let was = |l: &Line| if l.is_sole() {
            let d = [(l.b[0] - l.a[0]) / 0.14, (l.b[1] - l.a[1]) / 0.14];
            let back = super::long(l.tread[1]) * 0.283;
            let (m, at) = (mid(l), l.at);
            Line { at, ..print_at([m[0] - d[0] * back, m[1] - d[1] * back, 0.0], d, [-0.03, 0.11], 0.0, now, Others) }
        } else {
            *l
        };
        let were: Vec<Line> = lines.iter().map(was).collect();
        write(&sheet([0.0; 2], &were, now), "shoes_was");
        write(&s, "shoes_dents");
        // The same where a helicopter blew, and somebody lay on a bench.
        let mut store = Store::default();
        (0..40).for_each(|i| _ = store.blow(&Gust { by: 0, mid: [8.0, 2.0], z: 0.0, wind: 1.0, passed: 0.05, now: now - 2000 + i * 50 }, 60_000));
        let swept: Vec<_> = store.swept.into_values().collect();
        let lain = Line { z: [high(0.2); 2], tread: LAIN, ..body([-4.2, -2.6], [-3.9, -2.55], 0.15) };
        let blown = |lines: &[Line]| {
            let mut s = Sheet::new([0.0; 2], NEAR_SIDE, 0.0, 60_000, now);
            s.draw_all(lines.iter().copied().chain([lain]), &swept);
            s
        };
        write(&blown(&were), "blown_was");
        let (mut with, all) = (blown(&lines), soles(&lines, now));
        write(&with, "blown_dents");
        for (i, cam) in std::env::var("CAMERAS").unwrap_or("0,0".into()).split(' ').enumerate() {
            let cam: Vec<f32> = cam.split(',').map(|v| v.parse().unwrap()).collect();
            let said = said(s.from, NEAR_SIDE, [cam[0], cam[1]], &all);
            for (s, name) in [(&mut s, "shoes"), (&mut with, "blown")] {
                let had = s.say(&said);
                write(s, &format!("{name}_{i}"));
                s.unsay(&said, had);
            }
        }
    }
}
