//! The mouse cursor of a controller's player: there when M1 or Select+R3 asks for it, by itself where nothing else
//! will do, else not at all. And who has the right stick, which only one thing may.

/// Whether the cursor stays on the screen. One the D-pad puts on a window's button is not this one
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum PadCursor {
    #[default]
    Off,
    On,
    /// Something waits for a click only a cursor can place; it goes when that is over
    Auto,
}

#[derive(Default)]
pub(super) struct CursorSwitch {
    state: PadCursor,
    /// The last frame's need: only its edges count, so M1 can send an Auto away
    needed: bool,
    /// The last frame was in the game, not on the account screens
    played: bool,
    /// Where it was, for its return after what hid it (logical px)
    pub at: Option<(f32, f32)>,
    /// Switched off and still on the screen: a button held over something keeps it until it is let go
    pub leaves: bool,
}

impl CursorSwitch {
    /// The right stick moves it, and walking or a closing window does not put it away
    pub fn kept(&self) -> bool {
        self.state != PadCursor::Off
    }

    fn go(&mut self, state: PadCursor) {
        self.state = state;
        self.leaves = !self.kept();
    }

    /// M1 or Select+R3
    pub fn toggle(&mut self) {
        self.go(match self.state {
            PadCursor::Off => PadCursor::On,
            PadCursor::On | PadCursor::Auto => PadCursor::Off,
        });
    }

    /// Once a frame; `now`: something waits for a cursor
    pub fn need(&mut self, now: bool) {
        let before = std::mem::replace(&mut self.needed, now);
        match (before, now, self.state) {
            (false, true, PadCursor::Off) => {
                self.at = None;
                self.go(PadCursor::Auto);
            }
            (true, false, PadCursor::Auto) => self.go(PadCursor::Off),
            _ => {}
        }
    }

    /// Once a frame. The account screens always have a cursor; it does not follow into the game
    pub fn plays(&mut self, in_game: bool) {
        let before = std::mem::replace(&mut self.played, in_game);
        self.leaves |= in_game && !before && !self.kept();
    }

    /// What it was needed for is left behind; the player's own stays
    pub fn map_changes(&mut self) {
        self.need(false);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum StickOwner {
    Cursor,
    /// The text shown: the menu's, a long talk's
    Scroll,
    Wheel,
    Aim,
    Camera,
    Nobody,
}

/// Who had the right stick when it left its rest. One still tilted after a cast or a pick from the wheel is not the
/// camera's yet: the view would swing off with every cast
#[derive(Default)]
pub(super) struct StickHold(Option<StickOwner>);

impl StickHold {
    /// Once a frame: who has the stick, of whose turn it is by [`StickUse::owner`]
    pub fn frame(&mut self, owner: StickOwner, tilted: bool) -> StickOwner {
        if !tilted {
            self.0 = None;
            return owner;
        }
        match *self.0.get_or_insert(owner) {
            first @ (StickOwner::Aim | StickOwner::Wheel) if owner != first => StickOwner::Nobody,
            _ => owner,
        }
    }
}

/// What could want the right stick this frame
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct StickUse {
    pub in_game: bool,
    pub menu: bool,
    /// A talk too long for its panel
    pub long_text: bool,
    /// A dialog, a popup or a shop, which the D-pad drives, or the world map's page
    pub keys: bool,
    pub aims: bool,
    /// Open, or Select held alone, about to open it
    pub wheel: bool,
    pub cursor: bool,
}

impl StickUse {
    pub fn owner(self) -> StickOwner {
        if !self.in_game {
            // the account screens are kRO's windows
            StickOwner::Cursor
        } else if self.menu || self.long_text {
            StickOwner::Scroll
        } else if self.keys {
            StickOwner::Nobody
        } else if self.aims {
            StickOwner::Aim
        } else if self.wheel {
            StickOwner::Wheel
        } else if self.cursor {
            StickOwner::Cursor
        } else {
            StickOwner::Camera
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switch(state: PadCursor) -> CursorSwitch {
        CursorSwitch {
            state,
            ..CursorSwitch::default()
        }
    }

    #[test]
    fn m1_shows_and_hides_the_cursor() {
        use PadCursor::*;
        for (from, to) in [(Off, On), (On, Off), (Auto, Off)] {
            let mut cursor = switch(from);
            cursor.toggle();
            assert_eq!(cursor.state, to, "from {from:?}");
            assert_eq!(cursor.leaves, to == Off);
        }
    }

    #[test]
    fn it_comes_by_itself_and_goes_when_done() {
        let mut cursor = switch(PadCursor::Off);
        let mut states = Vec::new();
        for need in [false, true, true, false, false] {
            cursor.need(need);
            states.push(cursor.state);
        }
        use PadCursor::*;
        assert_eq!(states, [Off, Auto, Auto, Off, Off]);
        assert!(cursor.leaves);
    }

    #[test]
    fn m1_sends_an_auto_away_until_the_next_need_and_brings_it_back() {
        let mut cursor = switch(PadCursor::Off);
        cursor.need(true);
        cursor.toggle();
        cursor.need(true);
        assert_eq!(cursor.state, PadCursor::Off, "still the same need");
        cursor.toggle();
        cursor.need(true);
        assert_eq!(cursor.state, PadCursor::On);
        cursor.toggle();
        cursor.need(false);
        cursor.need(true);
        assert_eq!(cursor.state, PadCursor::Auto);
    }

    #[test]
    fn the_players_own_outlives_a_need_and_a_warp() {
        let mut cursor = switch(PadCursor::On);
        cursor.at = Some((10.0, 20.0));
        for need in [true, true, false] {
            cursor.need(need);
            assert_eq!(cursor.state, PadCursor::On);
        }
        cursor.map_changes();
        assert_eq!(
            (cursor.state, cursor.at),
            (PadCursor::On, Some((10.0, 20.0)))
        );

        let mut auto = switch(PadCursor::Off);
        auto.need(true);
        auto.map_changes();
        assert_eq!(auto.state, PadCursor::Off);
    }

    #[test]
    fn the_account_screens_cursor_stays_behind() {
        let mut cursor = switch(PadCursor::Off);
        cursor.plays(false);
        assert!(!cursor.leaves);
        cursor.plays(true);
        assert!(std::mem::take(&mut cursor.leaves));
        cursor.plays(true);
        assert!(!cursor.leaves);
        let mut own = switch(PadCursor::On);
        own.plays(true);
        assert!(!own.leaves);
    }

    #[test]
    fn a_stick_that_aimed_turns_no_camera_until_it_was_let_go() {
        use StickOwner::*;
        for picks in [Aim, Wheel] {
            let mut hold = StickHold::default();
            let frames = [(picks, true), (Camera, true), (Cursor, true), (picks, true)];
            let owners = frames.map(|(owner, tilted)| hold.frame(owner, tilted));
            assert_eq!(owners, [picks, Nobody, Nobody, picks]);
            hold.frame(Camera, false);
            assert_eq!(hold.frame(Camera, true), Camera);
        }
        // a quick cast in the middle of a turn does not stop it
        let mut hold = StickHold::default();
        let owners = [Camera, Aim, Camera].map(|owner| hold.frame(owner, true));
        assert_eq!(owners, [Camera, Aim, Camera]);
    }

    /// Where the player may be, each with whatever else may be true at the time
    #[test]
    fn the_right_stick_has_one_owner() {
        let field = StickUse {
            in_game: true,
            ..StickUse::default()
        };
        let owner = |set: fn(&mut StickUse)| {
            let mut now = field;
            set(&mut now);
            now.owner()
        };
        assert_eq!(field.owner(), StickOwner::Camera, "an old window or none");
        assert_eq!(owner(|s| s.cursor = true), StickOwner::Cursor);
        assert_eq!(owner(|s| s.menu = true), StickOwner::Scroll);
        assert_eq!(owner(|s| s.keys = true), StickOwner::Nobody);
        assert_eq!(owner(|s| s.aims = true), StickOwner::Aim);
        assert_eq!(owner(|s| s.wheel = true), StickOwner::Wheel);
        assert_eq!(
            owner(|s| (s.keys, s.long_text) = (true, true)),
            StickOwner::Scroll
        );
        assert_eq!(
            owner(|s| (s.menu, s.aims, s.cursor) = (true, true, true)),
            StickOwner::Scroll
        );
        assert_eq!(
            owner(|s| (s.keys, s.aims, s.cursor) = (true, true, true)),
            StickOwner::Nobody,
            "a dialog over an armed skill"
        );
        assert_eq!(
            owner(|s| (s.wheel, s.cursor) = (true, true)),
            StickOwner::Wheel
        );
        // on the account screens always the cursor, switched on or not
        assert_eq!(StickUse::default().owner(), StickOwner::Cursor);
    }
}
