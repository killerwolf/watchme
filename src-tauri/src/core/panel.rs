//! Where the panel goes, and what a click on the menu bar item does to it.

use std::time::{Duration, Instant};

/// In points, from the top left of the main screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn scaled(self, factor: f64) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            width: self.width * factor,
            height: self.height * factor,
        }
    }

    fn center_x(self) -> f64 {
        self.x + self.width / 2.0
    }

    fn contains_center_of(self, other: Self) -> bool {
        self.contains((other.center_x(), other.y + other.height / 2.0))
    }

    fn contains(self, (x, y): (f64, f64)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

const GAP: f64 = 5.0;
const MARGIN: f64 = 8.0;

/// The icon and the screen it is on, among the icon as each screen would place
/// it. Screens of different scales can both claim it; the pointer that clicked
/// it settles that.
pub fn screen_of(candidates: &[(Rect, Rect)], pointer: Option<(f64, f64)>) -> Option<(Rect, Rect)> {
    let mut claims = candidates
        .iter()
        .filter(|(icon, screen)| screen.contains_center_of(*icon));
    let first = claims.clone().next();
    claims
        .find(|(_, screen)| pointer.is_some_and(|pointer| screen.contains(pointer)))
        .or(first)
        .copied()
}

/// Centered under the icon, kept inside the screen that icon is on.
pub fn position(icon: Rect, screen: Rect, width: f64) -> (f64, f64) {
    let leftmost = screen.x + MARGIN;
    let rightmost = (screen.x + screen.width - MARGIN - width).max(leftmost);
    let x = (icon.center_x() - width / 2.0).clamp(leftmost, rightmost);
    (x.round(), (icon.y + icon.height + GAP).round())
}

/// The panel hides when it loses focus, which pressing the icon can cause
/// before the click is reported. Without memory of that, the click meant to
/// close the panel would open it again.
#[derive(Default)]
pub struct Clicks {
    blurred: Option<Instant>,
    open_when_pressed: Option<bool>,
}

const SAME_GESTURE: Duration = Duration::from_millis(300);

impl Clicks {
    pub fn blur(&mut self, now: Instant) {
        self.blurred = Some(now);
    }

    pub fn press(&mut self, visible: bool, now: Instant) {
        let just_blurred = self
            .blurred
            .is_some_and(|blurred| now.saturating_duration_since(blurred) < SAME_GESTURE);
        self.open_when_pressed = Some(visible || just_blurred);
    }

    /// Whether the panel has to be open once the button is released.
    pub fn release(&mut self, visible: bool) -> bool {
        self.blurred = None;
        !self.open_when_pressed.take().unwrap_or(visible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 1440.0,
        height: 900.0,
    };

    fn icon(x: f64) -> Rect {
        Rect {
            x,
            y: 0.0,
            width: 40.0,
            height: 24.0,
        }
    }

    #[test]
    fn the_panel_is_centered_under_the_icon() {
        assert_eq!(position(icon(800.0), SCREEN, 460.0), (590.0, 29.0));
    }

    #[test]
    fn it_never_leaves_the_screen() {
        assert_eq!(position(icon(1400.0), SCREEN, 460.0).0, 972.0);
        assert_eq!(position(icon(0.0), SCREEN, 460.0).0, 8.0);
        assert_eq!(position(icon(800.0), SCREEN, 2000.0).0, 8.0);
    }

    #[test]
    fn it_opens_on_the_screen_of_the_icon() {
        let left = Rect {
            x: -1920.0,
            width: 1920.0,
            height: 1080.0,
            ..SCREEN
        };
        let candidates = [(icon(-100.0), SCREEN), (icon(-100.0), left)];
        assert_eq!(screen_of(&candidates, None), Some(candidates[1]));
        assert_eq!(screen_of(&candidates[..1], None), None);
        assert_eq!(position(icon(-100.0), left, 460.0).0, -468.0);
    }

    /// The icon is at 2670 points on a 1x screen right of a 2x one, where the
    /// same pixels would be at 1335.
    #[test]
    fn the_pointer_settles_between_screens_of_different_scales() {
        let right = Rect {
            x: 1440.0,
            width: 1920.0,
            ..SCREEN
        };
        let candidates = [(icon(1335.0), SCREEN), (icon(2670.0), right)];
        assert_eq!(
            screen_of(&candidates, Some((2680.0, 10.0))),
            Some(candidates[1])
        );
        assert_eq!(
            screen_of(&candidates, Some((1340.0, 10.0))),
            Some(candidates[0])
        );
        assert_eq!(screen_of(&candidates, None), Some(candidates[0]));
    }

    #[test]
    fn a_click_opens_then_closes() {
        let now = Instant::now();
        let mut clicks = Clicks::default();
        clicks.press(false, now);
        assert!(clicks.release(false));
        clicks.press(true, now);
        assert!(!clicks.release(true));
    }

    #[test]
    fn the_click_that_blurs_the_panel_closes_it() {
        let now = Instant::now();
        for blur_first in [true, false] {
            let mut clicks = Clicks::default();
            if blur_first {
                clicks.blur(now);
                clicks.press(false, now + Duration::from_millis(20));
            } else {
                clicks.press(true, now);
                clicks.blur(now + Duration::from_millis(20));
            }
            assert!(!clicks.release(false));
        }
    }

    #[test]
    fn a_blur_from_long_ago_does_not_eat_a_click() {
        let now = Instant::now();
        let mut clicks = Clicks::default();
        clicks.blur(now);
        clicks.press(false, now + Duration::from_secs(1));
        assert!(clicks.release(false));
    }

    #[test]
    fn a_release_without_a_press_toggles() {
        let mut clicks = Clicks::default();
        assert!(clicks.release(false));
        assert!(!clicks.release(true));
    }
}
