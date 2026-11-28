//! Graphics state operators `q`, `Q` and `cm` (ISO 32000-2, 8.4.4, Table 56).
//!
//! `cm` is a special graphics state operator, allowed only at the content stream level,
//! outside text objects (ISO 32000-2, 8.2, Table 50), so the current transformation matrix
//! is constant within a text object. `q` and `Q` are general graphics state operators: they
//! may appear inside a text object if properly nested (ISO 32000-2, 9.4.1), which livre does
//! not handle yet.

use enum_dispatch::enum_dispatch;

use crate::{
    content::state::{GraphicsState, Matrix, User},
    extraction::Extract,
};

use super::Operator;

/// Abstraction over the graphics state operators `q`, `Q` and `cm` (ISO 32000-2, 8.4.4).
/// Defines operations that act on the graphics state, which only
/// [`TextObjects`](crate::content::TextObjects) holds.
#[enum_dispatch]
pub(crate) trait GraphicsStateOperation: Sized {
    fn apply(self, state: &mut GraphicsState);
}

#[derive(Debug, Clone, PartialEq)]
#[enum_dispatch(GraphicsStateOperation)]
pub enum GraphicsStateOperator {
    /// The `q` operator. Save the current graphics state on the graphics state stack.
    SaveGraphicsState(SaveGraphicsState),
    /// The `Q` operator. Restore the graphics state from the graphics state stack.
    RestoreGraphicsState(RestoreGraphicsState),
    /// The `cm` operator. Concatenate a matrix to the current transformation matrix.
    ConcatenateMatrix(ConcatenateMatrix),
}

/// `q` operator.
///
/// > Save the current graphics state on the graphics state stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Extract)]
pub struct SaveGraphicsState;

impl GraphicsStateOperation for SaveGraphicsState {
    fn apply(self, state: &mut GraphicsState) {
        state.save();
    }
}

/// `Q` operator.
///
/// > Restore the graphics state by removing the most recently saved state from the stack
/// > and making it the current state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Extract)]
pub struct RestoreGraphicsState;

impl GraphicsStateOperation for RestoreGraphicsState {
    fn apply(self, state: &mut GraphicsState) {
        state.restore();
    }
}

/// `cm` operator.
///
/// > Modify the current transformation matrix (CTM) by concatenating the specified matrix.
/// > Although the operands specify a matrix, they shall be written as six separate numbers,
/// > not as an array.
///
/// ```raw
/// 1 0 0 -1 0 792 cm
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Extract)]
pub struct ConcatenateMatrix(pub Matrix<User, User>);

impl GraphicsStateOperation for ConcatenateMatrix {
    fn apply(self, state: &mut GraphicsState) {
        state.concatenate(self.0);
    }
}

impl From<GraphicsStateOperator> for Operator {
    fn from(op: GraphicsStateOperator) -> Self {
        Operator::GraphicsState(op)
    }
}

macro_rules! impl_from {
    ($($t:ident,)+) => {
        $(
            impl From<$t> for Operator {
                fn from(op: $t) -> Self {
                    Operator::GraphicsState(GraphicsStateOperator::$t(op))
                }
            }
        )+
    };
}

impl_from!(SaveGraphicsState, RestoreGraphicsState, ConcatenateMatrix,);
