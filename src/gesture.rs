//! Gesture session state and the math that turns cursor deltas into a window frame.

/// A window frame in screen coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Move,
    Resize,
}

/// Smallest frame a resize may produce.
pub const MIN_WIDTH: i32 = 160;
pub const MIN_HEIGHT: i32 = 100;

/// One drag in progress: what was grabbed and where it started.
#[derive(Clone, Copy, Debug)]
pub struct Session {
    pub mode: Mode,
    start_cursor: (i32, i32),
    start_rect: Rect,
    from_left: bool,
    from_top: bool,
}

impl Session {
    /// Starts a session. The press point picks the anchored corner for resizes.
    pub fn begin(mode: Mode, cursor: (i32, i32), rect: Rect) -> Self {
        Self {
            mode,
            start_cursor: cursor,
            start_rect: rect,
            from_left: cursor.0 < rect.left + rect.width() / 2,
            from_top: cursor.1 < rect.top + rect.height() / 2,
        }
    }

    /// The frame the window should have while the cursor is at `cursor`.
    pub fn frame(&self, cursor: (i32, i32)) -> Rect {
        let dx = cursor.0 - self.start_cursor.0;
        let dy = cursor.1 - self.start_cursor.1;
        let start = self.start_rect;
        match self.mode {
            Mode::Move => Rect {
                left: start.left + dx,
                top: start.top + dy,
                right: start.right + dx,
                bottom: start.bottom + dy,
            },
            Mode::Resize => {
                let mut frame = start;
                if self.from_left {
                    frame.left = (start.left + dx).min(start.right - MIN_WIDTH);
                } else {
                    frame.right = (start.right + dx).max(start.left + MIN_WIDTH);
                }
                if self.from_top {
                    frame.top = (start.top + dy).min(start.bottom - MIN_HEIGHT);
                } else {
                    frame.bottom = (start.bottom + dy).max(start.top + MIN_HEIGHT);
                }
                frame
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn move_follows_cursor_delta() {
        let session = Session::begin(Mode::Move, (200, 200), rect(100, 100, 500, 400));
        assert_eq!(session.frame((230, 250)), rect(130, 150, 530, 450));
    }

    #[test]
    fn resize_from_bottom_right_grows() {
        let session = Session::begin(Mode::Resize, (450, 350), rect(100, 100, 500, 400));
        assert_eq!(session.frame((500, 380)), rect(100, 100, 550, 430));
    }

    #[test]
    fn resize_from_top_left_moves_origin() {
        let session = Session::begin(Mode::Resize, (110, 110), rect(100, 100, 500, 400));
        assert_eq!(session.frame((150, 130)), rect(140, 120, 500, 400));
    }

    #[test]
    fn resize_from_bottom_right_clamps_to_min_size() {
        let session = Session::begin(Mode::Resize, (450, 350), rect(100, 100, 500, 400));
        assert_eq!(session.frame((-1000, -1000)), rect(100, 100, 260, 200));
    }

    #[test]
    fn resize_from_top_left_clamps_to_min_size() {
        let session = Session::begin(Mode::Resize, (110, 110), rect(100, 100, 500, 400));
        assert_eq!(session.frame((2000, 2000)), rect(340, 300, 500, 400));
    }

    #[test]
    fn resize_from_top_right_combines_edges() {
        let session = Session::begin(Mode::Resize, (450, 110), rect(100, 100, 500, 400));
        assert_eq!(session.frame((460, 120)), rect(100, 110, 510, 400));
    }

    #[test]
    fn corner_is_chosen_from_press_point() {
        let left_top = Session::begin(Mode::Resize, (299, 249), rect(100, 100, 500, 400));
        assert!(left_top.from_left && left_top.from_top);
        let right_bottom = Session::begin(Mode::Resize, (300, 250), rect(100, 100, 500, 400));
        assert!(!right_bottom.from_left && !right_bottom.from_top);
    }
}
