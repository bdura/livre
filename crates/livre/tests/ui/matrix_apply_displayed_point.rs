//! The display matrix takes default user space points, not displayed ones.
use livre::content::{DefaultUser, Displayed, Matrix, Point};

fn main() {
    let to_display: Matrix<DefaultUser, Displayed> = Matrix::new(1.0, 0.0, 0.0, -1.0, 0.0, 792.0);
    let point: Point<Displayed> = Point::new(1.0, 2.0);

    let _ = to_display.apply(point);
}
