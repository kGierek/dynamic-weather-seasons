//! The game goes on slower while the menu is open, if the menu is set to that.
//!
//! The game has one number for how fast it goes, and slows itself down by it, too: for Focus and the weapon wheel. So it is
//! slowed only from its ordinary speed, and set back only from the speed that was set here. What anybody else sets
//! meanwhile stays; once that is over and the speed set here is there again, it is set back as if nothing had been.

use std::sync::Mutex;

use crate::settings;
use crate::vh::Api;

/// The natives: how fast the game goes (1: as ever), and one that sets it.
const SPEED: u64 = 0xAC6F_A543_38A2_1472;
const SET_SPEED: u64 = 0xAF7A_B7A9_697D_509F;

const ORDINARY: f32 = 1.0;
/// For each choice in the menu; the first leaves the game alone.
const SPEEDS: [f32; 5] = [ORDINARY, 0.75, 0.5, 0.25, 0.1];

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.001
}

/// The speed set here, until the game goes at its ordinary one again.
struct Slowed(Option<f32>);

impl Slowed {
    /// The speed to set, if any: the game goes at `is`, and is to go at `to` (none: as ever).
    fn step(&mut self, is: f32, to: Option<f32>) -> Option<f32> {
        match self.0 {
            Some(_) if same(is, ORDINARY) => self.0 = None,
            Some(ours) if !same(is, ours) || to.is_some_and(|to| same(to, ours)) => return None,
            Some(_) => {
                self.0 = to;
                return Some(to.unwrap_or(ORDINARY));
            }
            None => {}
        }
        self.0 = to.filter(|_| same(is, ORDINARY));
        self.0
    }
}

static SLOWED: Mutex<Slowed> = Mutex::new(Slowed(None));

/// Each frame, from the script. `open`: the menu is, and nothing in it needs the game at its ordinary speed.
pub(crate) fn frame(api: &Api, open: bool) {
    let to = SPEEDS.get(usize::from(settings::value(settings::MENU_SLOW))).copied().filter(|to| open && *to < ORDINARY);
    let mut slowed = SLOWED.lock().unwrap_or_else(|e| e.into_inner());
    if to.is_none() && slowed.0.is_none() || !api.has_native(SPEED) || !api.has_native(SET_SPEED) {
        return;
    }
    let is = f32::from_bits(api.native(SPEED, &[]) as u32);
    if let Some(to) = slowed.step(is, to) {
        api.native(SET_SPEED, &[u64::from(to.to_bits())]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game that goes as fast as it is told, and the speeds it was told.
    fn goes(slowed: &mut Slowed, is: &mut f32, to: Option<f32>) -> Option<f32> {
        let set = slowed.step(*is, to);
        set.into_iter().for_each(|to| *is = to);
        set
    }

    #[test]
    fn the_game_is_slowed_and_set_back() {
        let (mut s, mut is) = (Slowed(None), 1.0);
        assert_eq!(goes(&mut s, &mut is, None), None, "the menu is closed");
        assert_eq!((goes(&mut s, &mut is, Some(0.1)), goes(&mut s, &mut is, Some(0.1))), (Some(0.1), None), "once");
        assert_eq!(goes(&mut s, &mut is, Some(0.5)), Some(0.5), "another choice in the menu");
        assert_eq!((goes(&mut s, &mut is, None), goes(&mut s, &mut is, None), is), (Some(1.0), None, 1.0));
    }

    /// Focus is on as the menu is opened, or begins while it is open: the game keeps its speed, and afterwards ends at its
    /// ordinary one in any case.
    #[test]
    fn the_games_own_speeds_stay() {
        let (mut s, mut is) = (Slowed(None), 0.3);
        assert_eq!((goes(&mut s, &mut is, Some(0.1)), is), (None, 0.3));
        is = 1.0;
        assert_eq!(goes(&mut s, &mut is, Some(0.1)), Some(0.1), "it is over, and the menu is still open");
        is = 0.3;
        assert_eq!((goes(&mut s, &mut is, Some(0.1)), goes(&mut s, &mut is, None), is), (None, None, 0.3), "the menu is closed before Focus ends");
        for back in [1.0, 0.1] {
            // The game goes back to its ordinary speed, or to what it was before.
            let (mut s, mut is) = (Slowed(Some(0.1)), back);
            goes(&mut s, &mut is, None);
            assert_eq!((is, s.0), (1.0, None));
        }
    }

    /// Without an answer of the game's nothing is set.
    #[test]
    fn a_speed_that_is_not_known_is_left_alone() {
        for is in [0.0, f32::NAN] {
            assert_eq!(Slowed(None).step(is, Some(0.1)), None);
        }
        assert_eq!(SPEEDS.len(), settings::CHOICES[settings::MENU_SLOW].choices.len());
    }
}
