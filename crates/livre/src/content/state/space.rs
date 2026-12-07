//! Coordinate spaces (ISO 32000-2, 8.3.2), carried as type
//! parameters so that a value expressed in one space cannot be used in another.
//!
//! The markers carry no data. A [`Matrix<From, To>`](super::Matrix) maps points of `From`
//! into `To`; composing two matrices whose inner spaces differ, or applying a matrix to a
//! point of another space, does not compile.
//!
//! A content stream's spaces nest from [`Glyph`] out to [`DefaultUser`], where run
//! positions are reported. [`Displayed`] is the page as a viewer shows it, reached from
//! [`DefaultUser`] through [`Page::display`](crate::structure::Page::display).

use std::{
    fmt,
    marker::PhantomData,
    ops::{Add, Neg},
};

use winnow::{BStr, ModalResult};

use crate::extraction::Extract;

/// Glyph space: the space a font's glyphs and widths are described in. A font's matrix maps
/// it to [`Text`] space: a scale by 1/1000 for `Type1` and `TrueType`, the `/FontMatrix`
/// for `Type3` (ISO 32000-2, 9.2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph;

/// Unscaled text space: the space of the text matrix's source, in which `Td`, `TJ` offsets
/// and glyph advances are expressed. It is defined by the text matrix but not scaled by the
/// font size (ISO 32000-2, 9.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text;

/// User space: the space established by the current transformation matrix, in which `cm`
/// operands and the text matrix's image are expressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct User;

/// Default user space: the page's own space, that of the `MediaBox`, origin bottom left and
/// `y` up, before the page's `/CropBox`, `/Rotate` and `/UserUnit` apply. Run positions are
/// reported in it. For the page as shown, see [`Displayed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultUser;

/// Display space: the page as a viewer shows it, cropped, rotated and scaled by the user
/// unit, with its origin at the top left corner and `y` down, in units of 1/72 inch.
/// [`Page::display`](crate::structure::Page::display) gives the matrix from [`DefaultUser`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Displayed;

/// A location in the coordinate space `S`, such as the start of a run in [`DefaultUser`] space.
///
/// Its coordinates are in the units of `S`. Only a [`Matrix`](super::Matrix) whose source
/// space is `S` maps it into another space.
pub struct Point<S> {
    /// Horizontal coordinate, in units of `S`.
    pub x: f32,
    /// Vertical coordinate, in units of `S`.
    pub y: f32,
    // `fn` so the value owns no `S`: its auto traits and drop check stay independent of
    // the marker.
    space: PhantomData<fn() -> S>,
}

impl<S> Point<S> {
    /// The point `(x, y)` of `S`.
    pub const fn new(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            space: PhantomData,
        }
    }
}

/// A vector in the coordinate space `S`: the difference between two points, such as a `Td`
/// operand or a `TJ` offset in [`Text`] space.
///
/// Adding it to a [`Point`] of the same space moves that point by `(dx, dy)`.
pub struct Displacement<S> {
    /// Horizontal component, in units of `S`.
    pub dx: f32,
    /// Vertical component, in units of `S`.
    pub dy: f32,
    // `fn` so the value owns no `S`: its auto traits and drop check stay independent of
    // the marker.
    space: PhantomData<fn() -> S>,
}

impl<S> Displacement<S> {
    /// The displacement `(dx, dy)` in `S`.
    pub const fn new(dx: f32, dy: f32) -> Self {
        Self {
            dx,
            dy,
            space: PhantomData,
        }
    }
}

/// A distance in the units of the coordinate space `S`, with no direction of its own: the
/// character spacing, the leading or the rise, in [`Text`] space.
///
/// What it is measured along depends on its use: the rise is vertical, a spacing follows
/// the writing mode. A newtype so that a length is never passed where a ratio, such as the
/// horizontal scaling, or a length of another space is expected.
pub struct Length<S> {
    /// The distance, in units of `S`. May be negative.
    pub value: f32,
    // `fn` so the value owns no `S`: its auto traits and drop check stay independent of
    // the marker.
    space: PhantomData<fn() -> S>,
}

impl<S> Length<S> {
    /// No distance.
    pub const ZERO: Self = Self::new(0.0);

    /// The length `value`, in units of `S`.
    pub const fn new(value: f32) -> Self {
        Self {
            value,
            space: PhantomData,
        }
    }
}

impl<S> Add for Length<S> {
    type Output = Length<S>;

    fn add(self, other: Length<S>) -> Length<S> {
        Length::new(self.value + other.value)
    }
}

impl<S> Neg for Length<S> {
    type Output = Length<S>;

    fn neg(self) -> Length<S> {
        Length::new(-self.value)
    }
}

/// A number, read as a length of `S`: the operand of `Tc`, `Tw`, `TL` or `Ts`.
impl<S> Extract<'_> for Length<S> {
    fn extract(input: &mut &BStr) -> ModalResult<Self> {
        f32::extract(input).map(Length::new)
    }
}

impl<S> Add<Displacement<S>> for Point<S> {
    type Output = Point<S>;

    fn add(self, d: Displacement<S>) -> Point<S> {
        Point::new(self.x + d.dx, self.y + d.dy)
    }
}

// Hand-written rather than derived: a derive would bound each impl on `S` (`S: Clone`,
// `S: PartialEq`, ...) although `S` only appears in `PhantomData`. These impls hold for
// every `S`, so code generic over the space needs no such bounds.

impl<S> Clone for Point<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Point<S> {}

impl<S> PartialEq for Point<S> {
    fn eq(&self, other: &Self) -> bool {
        (self.x, self.y) == (other.x, other.y)
    }
}

impl<S> fmt::Debug for Point<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Point")
            .field("x", &self.x)
            .field("y", &self.y)
            .finish()
    }
}

impl<S> Clone for Displacement<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Displacement<S> {}

impl<S> PartialEq for Displacement<S> {
    fn eq(&self, other: &Self) -> bool {
        (self.dx, self.dy) == (other.dx, other.dy)
    }
}

impl<S> fmt::Debug for Displacement<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Displacement")
            .field("dx", &self.dx)
            .field("dy", &self.dy)
            .finish()
    }
}

impl<S> Clone for Length<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Length<S> {}

impl<S> PartialEq for Length<S> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<S> fmt::Debug for Length<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Length").field(&self.value).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_plus_displacement() {
        let p: Point<Text> = Point::new(1.0, 2.0) + Displacement::new(10.0, 20.0);
        assert_eq!(p, Point::new(11.0, 22.0));
    }

    #[test]
    fn lengths_add_and_negate() {
        let length: Length<Text> = Length::new(1.5) + -Length::new(2.0);
        assert_eq!(length, Length::new(-0.5));
    }

    #[test]
    fn a_number_extracts_as_a_length() {
        let mut input = BStr::new(b"-0.024 Tc".as_slice());
        let length: Length<Text> = Length::extract(&mut input).unwrap();
        assert_eq!(length, Length::new(-0.024));
    }
}
