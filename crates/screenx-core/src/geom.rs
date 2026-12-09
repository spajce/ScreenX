use serde::{Deserialize, Serialize};

/// A point in physical pixels, global display coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// A size in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

/// An axis-aligned rectangle in physical pixels, global display coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Normalizes two drag corners into a rectangle. The result may be empty;
    /// callers that commit a capture decide their own minimum size.
    pub fn from_corners(ax: i32, ay: i32, bx: i32, by: i32) -> Self {
        Self {
            x: ax.min(bx),
            y: ay.min(by),
            width: ax.abs_diff(bx),
            height: ay.abs_diff(by),
        }
    }

    pub const fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    /// Right edge, exclusive, widened to `i64` so far-off monitors cannot overflow.
    pub fn right(&self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }

    /// Bottom edge, exclusive.
    pub fn bottom(&self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }

    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Half-open containment: right/bottom edges are outside.
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.x
            && i64::from(point.x) < self.right()
            && point.y >= self.y
            && i64::from(point.y) < self.bottom()
    }

    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= i64::from(left) || bottom <= i64::from(top) {
            return None;
        }
        Some(Rect::new(
            left,
            top,
            (right - i64::from(left)) as u32,
            (bottom - i64::from(top)) as u32,
        ))
    }

    /// Converts a logical rectangle (webview CSS pixels) to physical pixels.
    /// Never feed a global physical rectangle through this a second time.
    pub fn from_logical(x: f64, y: f64, width: f64, height: f64, scale: f64) -> Rect {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        Rect::new(
            (x * scale).round() as i32,
            (y * scale).round() as i32,
            (width * scale).round().max(0.0) as u32,
            (height * scale).round().max(0.0) as u32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_corners_normalizes_any_direction() {
        let rect = Rect::from_corners(100, 80, 20, 10);
        assert_eq!(rect, Rect::new(20, 10, 80, 70));
        let flipped = Rect::from_corners(20, 10, 100, 80);
        assert_eq!(rect, flipped);
    }

    #[test]
    fn degenerate_drag_is_empty() {
        let rect = Rect::from_corners(5, 5, 5, 5);
        assert!(rect.is_empty());
    }

    #[test]
    fn containment_is_half_open() {
        let rect = Rect::new(0, 0, 10, 10);
        assert!(rect.contains(Point::new(0, 0)));
        assert!(rect.contains(Point::new(9, 9)));
        assert!(!rect.contains(Point::new(10, 9)));
        assert!(!rect.contains(Point::new(-1, 0)));
    }

    #[test]
    fn intersect_returns_none_for_disjoint_or_touching() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(
            a.intersect(&Rect::new(5, 5, 10, 10)),
            Some(Rect::new(5, 5, 5, 5))
        );
        assert_eq!(a.intersect(&Rect::new(10, 0, 5, 5)), None);
        assert_eq!(a.intersect(&Rect::new(-5, -5, 5, 5)), None);
    }

    #[test]
    fn logical_scaling_rounds_to_nearest_pixel() {
        let rect = Rect::from_logical(10.0, 20.0, 100.0, 50.0, 2.0);
        assert_eq!(rect, Rect::new(20, 40, 200, 100));
        let odd = Rect::from_logical(0.0, 0.0, 10.5, 10.5, 1.5);
        assert_eq!(odd, Rect::new(0, 0, 16, 16));
    }

    #[test]
    fn right_edge_handles_large_origins() {
        let rect = Rect::new(i32::MAX, 0, 10, 10);
        assert_eq!(rect.right(), i64::from(i32::MAX) + 10);
    }
}
