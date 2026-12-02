//! Runs from a content stream, through `livre`'s public API, for the tests.

use livre::{
    content::{Font, FontId, Fonts, PageText, Run},
    extraction::{extract, Name, ReferenceId},
};

/// The font `/F1` selects: Helvetica, widths from the built-in metrics.
const HELVETICA: &[u8] = b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>";

/// The font `/F2` selects: Times-Roman, widths from the built-in metrics.
const TIMES: &[u8] = b"<</Type/Font/Subtype/Type1/BaseFont/Times-Roman>>";

/// The identifier of the font `/F1` selects.
pub(crate) fn f1() -> FontId {
    ReferenceId::first(1).into()
}

/// The identifier of the font `/F2` selects.
pub(crate) fn f2() -> FontId {
    ReferenceId::first(2).into()
}

/// The font in the dictionary literal `dictionary`.
fn font(dictionary: &[u8]) -> Font {
    extract(&mut dictionary.as_ref()).expect("the test font dictionary parses")
}

/// The fonts of the test pages: `/F1` and `/F2`.
pub(crate) fn fonts() -> Fonts {
    [
        (Name::from("F1"), f1(), font(HELVETICA)),
        (Name::from("F2"), f2(), font(TIMES)),
    ]
    .into_iter()
    .collect()
}

/// The runs of a page whose decoded content is `content`, over [`fonts`].
///
/// # Panics
///
/// On the first error the page's runs give.
pub(crate) fn runs(content: &[u8]) -> Vec<Run> {
    PageText::new(content.to_vec(), fonts())
        .runs()
        .collect::<Result<_, _>>()
        .expect("the test content stream extracts")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The drawn font size of `run`: the length of its `up` vector.
    fn drawn_size(run: &Run) -> f32 {
        let up = run.up();
        up.dx.hypot(up.dy)
    }

    #[test]
    fn runs_of_two_strings_on_one_line() {
        let runs = runs(b"BT /F1 12 Tf 72 700 Td (Hello) Tj 40 0 Td (World) Tj ET");

        let texts: Vec<&str> = runs.iter().map(Run::text).collect();
        assert_eq!(texts, ["Hello", "World"]);

        let starts: Vec<(f32, f32)> = runs.iter().map(|r| (r.start().x, r.start().y)).collect();
        assert_eq!(starts, [(72.0, 700.0), (112.0, 700.0)]);

        for run in &runs {
            assert!((drawn_size(run) - 12.0).abs() < 1e-4);
            assert_eq!(run.font(), f1());
            assert_eq!(run.text_object(), 0);
        }
    }

    #[test]
    fn runs_in_two_fonts_have_two_font_ids() {
        let runs = runs(b"BT /F1 12 Tf (Hello) Tj /F2 12 Tf (World) Tj ET");

        let fonts: Vec<FontId> = runs.iter().map(Run::font).collect();
        assert_eq!(fonts, [f1(), f2()]);
        assert_ne!(fonts[0], fonts[1]);
    }
}
