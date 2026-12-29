//! Where a controller's D-pad can put the cursor: every widget that asked for the pointer last frame. Windows
//! that read no keys of their own are walked this way, button by button, instead of with the stick.

use crate::frame::WidgetId;
use crate::rect::Rect;

/// The least a spot must lie ahead of the cursor, so rounding does not make one its own neighbour
const AHEAD: f32 = 2.0;
/// How much a spot off to the side counts as farther than one straight ahead
const ASIDE: f32 = 2.0;

#[derive(Debug, Clone, Copy)]
pub struct Spot {
    /// The window it was drawn in
    pub window: Option<WidgetId>,
    /// In a popup layer (a context menu, an open list), over every window
    pub popup: bool,
    pub rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heading {
    Up,
    Down,
    Left,
    Right,
}

fn center(r: &Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// The middle of the spot the cursor goes to from `from`: the nearest that way, or the nearest of all when the
/// cursor is on none yet. A spot around another one (a list's background) is not one to stop at
pub fn next_spot(spots: &[Rect], from: (f32, f32), heading: Heading) -> Option<(f32, f32)> {
    let around = |r: &Rect| {
        spots.iter().any(|other| {
            let (x, y) = center(other);
            other.w * other.h < r.w * r.h && r.contains(x, y)
        })
    };
    let stops: Vec<Rect> = spots
        .iter()
        .filter(|r| r.w > 0.0 && r.h > 0.0 && !around(r))
        .copied()
        .collect();
    let on_one = stops.iter().any(|r| r.contains(from.0, from.1));
    stops
        .iter()
        .filter_map(|r| {
            let (x, y) = center(r);
            let (dx, dy) = (x - from.0, y - from.1);
            if !on_one {
                return Some(((x, y), dx * dx + dy * dy));
            }
            let (ahead, aside) = match heading {
                Heading::Up => (-dy, dx),
                Heading::Down => (dy, dx),
                Heading::Left => (-dx, dy),
                Heading::Right => (dx, dy),
            };
            let here = r.contains(from.0, from.1);
            (ahead > AHEAD && !here).then(|| ((x, y), ahead + ASIDE * aside.abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(at, _)| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two rows of a list, on its background, and two buttons under it
    fn window() -> Vec<Rect> {
        vec![
            Rect::new(0.0, 0.0, 100.0, 60.0),
            Rect::new(5.0, 5.0, 90.0, 20.0),
            Rect::new(5.0, 30.0, 90.0, 20.0),
            Rect::new(0.0, 70.0, 40.0, 20.0),
            Rect::new(60.0, 70.0, 40.0, 20.0),
        ]
    }

    #[test]
    fn the_cursor_walks_the_rows_and_the_buttons() {
        let spots = window();
        let go = |from, heading| next_spot(&spots, from, heading);
        assert_eq!(go((50.0, 15.0), Heading::Down), Some((50.0, 40.0)));
        let button = go((50.0, 40.0), Heading::Down).unwrap();
        assert_eq!(button.1, 80.0);
        assert_eq!(go((20.0, 80.0), Heading::Right), Some((80.0, 80.0)));
        assert_eq!(go((80.0, 80.0), Heading::Left), Some((20.0, 80.0)));
        assert_eq!(go((20.0, 80.0), Heading::Up), Some((50.0, 40.0)));
        // nothing further: the cursor stays
        assert_eq!(go((50.0, 15.0), Heading::Up), None);
        assert_eq!(go((80.0, 80.0), Heading::Right), None);
    }

    #[test]
    fn from_outside_the_first_press_goes_to_the_nearest_spot() {
        // whichever way was pressed: the window may be on any side of the cursor
        assert_eq!(
            next_spot(&window(), (300.0, 90.0), Heading::Right),
            Some((80.0, 80.0))
        );
        assert_eq!(next_spot(&[], (0.0, 0.0), Heading::Up), None);
    }
}
