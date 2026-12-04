//! Vector arithmetic in default user space, which `livre`'s point and displacement types
//! leave to their users.

use livre::content::{DefaultUser, Displacement, Point, Run};

/// The largest angle, in degrees, between two advance directions for them to count as
/// parallel. Rounding in the text matrix leaves runs of one line a hair apart, never more.
const MAX_ANGLE_DEGREES: f32 = 1.0;

/// The displacement from `from` to `to`.
pub(crate) fn difference(
    from: Point<DefaultUser>,
    to: Point<DefaultUser>,
) -> Displacement<DefaultUser> {
    Displacement::new(to.x - from.x, to.y - from.y)
}

pub(crate) fn dot(a: Displacement<DefaultUser>, b: Displacement<DefaultUser>) -> f32 {
    a.dx * b.dx + a.dy * b.dy
}

pub(crate) fn length(v: Displacement<DefaultUser>) -> f32 {
    v.dx.hypot(v.dy)
}

/// `v` scaled to length one, or `None` when it has no direction: zero, or not finite.
pub(crate) fn unit(v: Displacement<DefaultUser>) -> Option<Displacement<DefaultUser>> {
    let length = length(v);
    (length.is_finite() && length > 0.0).then(|| Displacement::new(v.dx / length, v.dy / length))
}

/// The frame a run is measured in: its advance direction, its normal and its drawn size.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frame {
    /// Unit vector from the run's start to its end, or along the `fallback` given to
    /// [`Frame::new`] when the two coincide.
    pub(crate) advance: Displacement<DefaultUser>,
    /// Unit vector of `up`.
    pub(crate) normal: Displacement<DefaultUser>,
    /// The length of `up`, positive and finite.
    pub(crate) size: f32,
}

impl Frame {
    /// The frame of `run`, or `None` when it cannot be measured against: no drawn size, or
    /// no advance direction.
    pub(crate) fn of(run: &Run) -> Option<Self> {
        Self::new(run.start(), run.end(), run.up(), run.across())
    }

    /// The frame of text drawn from `start` to `end` with vector `up`, its advance direction
    /// taken along `fallback` when `start` and `end` coincide; `None` when it has no drawn
    /// size or no advance direction.
    pub(crate) fn new(
        start: Point<DefaultUser>,
        end: Point<DefaultUser>,
        up: Displacement<DefaultUser>,
        fallback: Displacement<DefaultUser>,
    ) -> Option<Self> {
        let normal = unit(up)?;
        let size = length(up);
        let advance = unit(difference(start, end)).or_else(|| unit(fallback))?;
        Some(Self {
            advance,
            normal,
            size,
        })
    }

    /// Whether the advance directions of `self` and `other` point the same way, within about
    /// a degree.
    pub(crate) fn parallel(&self, other: &Self) -> bool {
        dot(self.advance, other.advance) >= MAX_ANGLE_DEGREES.to_radians().cos()
    }
}
