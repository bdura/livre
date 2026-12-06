//! What precedes a line or a paragraph: the break before it, and what was measured there.

/// What precedes a line or a paragraph, and so why it starts one.
///
/// `M` is the measure the grouping step takes at its boundaries, such as
/// [`RunGap`](crate::RunGap) for lines. Like the grouping itself, it is inferred from the
/// runs' geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Boundary<M> {
    /// Nothing: the first of the page.
    First,
    /// The previous run or line, or this one, has no drawn size or no direction: nothing can
    /// be measured, and the break is forced.
    Unmeasurable,
    /// A break, with what was measured: at least one condition of the rule failed on it.
    Measured(M),
}
