//! Definition of a [text object](TextObject), and its state parameters.
//!
//! From the specification (ISO 32000-2, 9.4.2):
//!
//! > At the beginning of a text object, $T_m$ shall be the identity matrix;
//! > therefore, the origin of text space shall be initially the same as that of
//! > user space. The text-positioning operators, described in
//! > "Table 106 — Text-positioning operators" alter $T_m$ and thereby control the
//! > placement of glyphs that are subsequently painted. Also, the text-showing
//! > operators, described in "Table 107 — Text-showing operators", update $T_m$
//! > (by altering its e and f translation components) to take into account
//! > the horizontal or vertical displacement of each glyph painted as well as
//! > any character or word-spacing parameters in the text state.

use std::collections::VecDeque;

use winnow::{
    error::{ContextError, ErrMode},
    BStr, ModalResult,
};

use crate::{
    content::{
        error::{ContentError, Result},
        font::{Code, Font, FontId, Fonts},
        operators::{
            graphics::GraphicsStateOperation,
            text::{TextArrayElement, TextOperator, TextShowingOperation, TextStateOperation},
            Operator,
        },
        state::{
            space::{DefaultUser, Displacement, Length, Point, Text, User},
            GraphicsState, Matrix,
        },
    },
    extraction::{Extract, Name, PDFString},
};

/// A font size, `Tfs`: the factor applied to a glyph's width once the font has mapped it
/// to text space (ISO 32000-2, 9.4.4).
///
/// A newtype so that a size is never passed where a width or a spacing is expected.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct FontSize(pub f32);

/// The font selected by the `Tf` operator, borrowed from the page's [`Fonts`].
#[derive(Debug, Clone, PartialEq)]
pub struct SelectedFont<'f> {
    /// The resource name `Tf` selected the font by.
    pub name: Name,
    /// The font's identity across the document, which the resource name is not.
    pub id: FontId,
    /// The font itself.
    pub font: &'f Font,
    /// The font size, a scaling factor applied to every glyph's size parameters.
    pub size: FontSize,
}

/// Text state parameters (ISO 32000-2, 9.3).
///
/// The selected font is borrowed from the page's [`Fonts`] for `'f`.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStateParameters<'f> {
    /// Font and font size. `None` until a `Tf` operator selects one.
    pub font: Option<SelectedFont<'f>>,
    /// Spacing between characters, in unscaled text space units. Added to the horizontal or
    /// vertical component of the glyph's displacement, depending on the writing mode.
    ///
    /// The actual spacing is multiplied by the [horizontal scaling](Self::horizontal_scaling)
    /// ratio should the writing mode be horizontal.
    ///
    /// Vertical coordinates increase upwards, so in vertical writing a positive value moves
    /// the following glyphs **up**, tightening the text; a negative value spreads it
    /// (ISO 32000-2, 9.3.2).
    pub character_spacing: Length<Text>,
    /// Spacing between words, in unscaled text space units. Works the same way as
    /// [character spacing](Self::character_spacing).
    ///
    /// From the specification (ISO 32000-2, 9.3.3):
    ///
    /// > Word spacing shall be applied to every occurrence of the single-byte character code 32
    /// > in a string when using a simple font (including Type 3) or a composite font that defines
    /// > code 32 as a single-byte code. It shall not apply to occurrences of the byte value 32
    /// > in multiple-byte codes.
    pub word_spacing: Length<Text>,
    /// Horizontal scaling: adjusts the width of glyphs by stretching or compressing them in the
    /// horizontal direction. A ratio to the normal width of the glyph, 1 being the normal
    /// width. `Tz` gives it as a percentage, so `50 Tz` sets 0.5 (ISO 32000-2, 9.3.4).
    pub horizontal_scaling: f32,
    /// Vertical distance between the baselines of two consecutive lines of text, in unscaled text
    /// space units (ISO 32000-2, 9.3.5).
    pub leading: Length<Text>,
    /// Text rendering mode.
    pub rendering_mode: RenderingMode,
    /// Distance to move the baseline up or down from its default location, in unscaled text
    /// space units: positive values move the baseline up, negative values move it down
    /// (ISO 32000-2, 9.3.7).
    pub rise: Length<Text>,
}

impl Default for TextStateParameters<'_> {
    fn default() -> Self {
        Self {
            font: None,
            character_spacing: Length::ZERO,
            word_spacing: Length::ZERO,
            horizontal_scaling: 1.0,
            leading: Length::ZERO,
            rendering_mode: RenderingMode::Fill,
            rise: Length::ZERO,
        }
    }
}

impl<'f> TextStateParameters<'f> {
    /// The displacement of the current point after the glyph of `code`, in text space
    /// (ISO 32000-2, 9.4.4). `Tw` applies to the one-byte code 32 only (ISO 32000-2, 9.3.3).
    /// Zero with no font
    /// selected.
    pub(crate) fn advance(&self, code: Code) -> Displacement<Text> {
        let Some(SelectedFont { font, size, .. }) = &self.font else {
            return Displacement::new(0.0, 0.0);
        };
        let spacing = if code.word_spacing_applies() {
            self.character_spacing + self.word_spacing
        } else {
            self.character_spacing
        };
        font.writing_mode().advance(
            font.glyph_displacement(code),
            *size,
            spacing,
            self.horizontal_scaling,
        )
    }

    /// The displacement of a number `n` of a `TJ` array, in text space. Zero with no font
    /// selected: the size is then zero, so the offset moves nothing.
    pub(crate) fn adjustment(&self, n: f32) -> Displacement<Text> {
        let Some(SelectedFont { font, size, .. }) = &self.font else {
            return Displacement::new(0.0, 0.0);
        };
        font.writing_mode()
            .adjustment(n, *size, self.horizontal_scaling)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RenderingMode {
    /// Fill text.
    Fill,
    /// Stroke text.
    Stroke,
    /// Fill, then stroke text.
    FillThenStroke,
    /// Neither fill nor stroke text (invisible).
    Invisible,
    /// Fill text and add to path for clipping.
    FillAndClip,
    /// Stroke text and add to path for clipping.
    StrokeAndClip,
    /// Fill, then stroke text and add to path for clipping.
    FillThenStrokeAndClip,
    /// Add text to path for clipping.
    AddTextAndClip,
}

impl Extract<'_> for RenderingMode {
    fn extract(input: &mut &'_ BStr) -> ModalResult<Self> {
        match u8::extract(input)? {
            0 => Ok(Self::Fill),
            1 => Ok(Self::Stroke),
            2 => Ok(Self::FillThenStroke),
            3 => Ok(Self::Invisible),
            4 => Ok(Self::FillAndClip),
            5 => Ok(Self::StrokeAndClip),
            6 => Ok(Self::FillThenStrokeAndClip),
            7 => Ok(Self::AddTextAndClip),
            _ => Err(ErrMode::Backtrack(ContextError::new())),
        }
    }
}

/// One character code of a shown string, as stored in its [`Run`]: read through a
/// [`Character`] view, which slices its text out of the run's.
#[derive(Debug, Clone, PartialEq)]
struct StoredCharacter {
    code: Code,
    start: Point<DefaultUser>,
    end: Point<DefaultUser>,
    /// The byte range of the code's text in [`Run::text`].
    text_start: u32,
    text_end: u32,
    /// Whether the font maps the code to text. The run's text holds U+FFFD for a code it
    /// does not map, so the range alone cannot tell that apart from a font mapping the code
    /// to U+FFFD itself.
    has_text: bool,
}

/// One character code of a shown string: the glyph it selected, where that glyph starts and
/// ends in default user space, and the text it stands for. A view into its [`Run`], yielded
/// by [`Run::characters`].
///
/// Named after the specification's "character", a numeric code representing an abstract
/// symbol (ISO 32000-2, 3.10);
/// [`Glyph`](super::space::Glyph) is the glyph space marker.
#[derive(Debug, Clone, Copy)]
pub struct Character<'a> {
    stored: &'a StoredCharacter,
    /// The text of the whole run, which the stored range indexes.
    run_text: &'a str,
}

// Compares what the accessors give, so that equal characters of two runs are equal
// wherever they sit in their runs' texts.
impl PartialEq for Character<'_> {
    fn eq(&self, other: &Self) -> bool {
        (self.code(), self.start(), self.end(), self.text())
            == (other.code(), other.start(), other.end(), other.text())
    }
}

impl<'a> Character<'a> {
    /// The code the font read from the string.
    pub fn code(&self) -> Code {
        self.stored.code
    }

    /// The text position before the glyph: the point `(0, rise)` of text space, mapped
    /// through the text matrix and the CTM in force at `BT`.
    pub fn start(&self) -> Point<DefaultUser> {
        self.stored.start
    }

    /// The same point as [`start`](Self::start) once the text matrix has advanced past the
    /// glyph, character and word spacing included.
    pub fn end(&self) -> Point<DefaultUser> {
        self.stored.end
    }

    /// What the code stands for, through the font's `/ToUnicode` or encoding. `None` when
    /// neither maps the code; [`Run::text`] has U+FFFD in its place.
    pub fn text(&self) -> Option<&'a str> {
        let StoredCharacter {
            text_start,
            text_end,
            has_text,
            ..
        } = *self.stored;
        if !has_text {
            return None;
        }
        // `TextObject::show` writes the range on character boundaries; `get` keeps a broken
        // invariant from panicking.
        self.run_text
            .get(usize::try_from(text_start).ok()?..usize::try_from(text_end).ok()?)
    }
}

/// The [`Character`]s of a [`Run`], in string order. Returned by [`Run::characters`].
#[derive(Debug, Clone)]
pub struct Characters<'a> {
    inner: std::slice::Iter<'a, StoredCharacter>,
    run_text: &'a str,
}

impl<'a> Iterator for Characters<'a> {
    type Item = Character<'a>;

    fn next(&mut self) -> Option<Character<'a>> {
        let run_text = self.run_text;
        self.inner
            .next()
            .map(|stored| Character { stored, run_text })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl DoubleEndedIterator for Characters<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let run_text = self.run_text;
        self.inner
            .next_back()
            .map(|stored| Character { stored, run_text })
    }
}

impl ExactSizeIterator for Characters<'_> {}

impl std::iter::FusedIterator for Characters<'_> {}

/// A shown string, as yielded by a [`TextObjectStream`] or by
/// [`PageRuns`](crate::content::PageRuns).
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    start: Point<DefaultUser>,
    end: Point<DefaultUser>,
    up: Displacement<DefaultUser>,
    across: Displacement<DefaultUser>,
    font: FontId,
    font_size: FontSize,
    text_object: u32,
    characters: Vec<StoredCharacter>,
    text: String,
}

impl Run {
    /// The start of the shown string in default user space: the point `(0, rise)` of text
    /// space, mapped through the text matrix and the CTM in force at `BT`.
    pub fn start(&self) -> Point<DefaultUser> {
        self.start
    }

    /// The end of the shown string in default user space: the same point as
    /// [`start`](Self::start), after the text matrix has advanced past every glyph.
    pub fn end(&self) -> Point<DefaultUser> {
        self.end
    }

    /// The font size as drawn on the page, along the glyphs' vertical axis: the text space
    /// vector `(0, Tfs)` through the text matrix and the CTM, in default user space. Its
    /// length is the effective font size; its direction follows rotated and skewed text.
    ///
    /// Showing a string only translates the text matrix, so the vector holds for every
    /// glyph of the run. Neither the rise nor the horizontal scaling changes it.
    pub fn up(&self) -> Displacement<DefaultUser> {
        self.up
    }

    /// The font size as drawn on the page, along the glyphs' horizontal axis: the text space
    /// vector `(Tfs × Th, 0)` through the text matrix and the CTM, in default user space,
    /// `Th` being the horizontal scaling as a fraction. The text rendering matrix scales
    /// glyphs by `Tfs × Th` across and `Tfs` up (ISO 32000-2, 9.4.4).
    ///
    /// Not square with [`up`](Self::up) under a skewed matrix. It sizes a vertical run's
    /// box across its line, as `up` sizes a horizontal run's.
    pub fn across(&self) -> Displacement<DefaultUser> {
        self.across
    }

    /// The font selected when the string was shown. Look it up, or its resource names, in
    /// the page's [`Fonts`].
    pub fn font(&self) -> FontId {
        self.font
    }

    /// The font size `Tfs` as the `Tf` operator wrote it.
    ///
    /// Not the size drawn on the page, which is the length of [`up`](Self::up): producers
    /// often write `1 Tf` and put the real size in the text matrix.
    pub fn font_size(&self) -> FontSize {
        self.font_size
    }

    /// The ordinal of the run's text object among the page's, from 0. Only text objects that
    /// show text are counted, so ordinals are dense; the runs of one text object share
    /// theirs. The count stops at `u32::MAX`: later text objects share that ordinal.
    pub fn text_object(&self) -> u32 {
        self.text_object
    }

    /// The characters' texts concatenated, U+FFFD in place of each code with no text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The run's [`text`](Self::text), without copying it.
    pub fn into_text(self) -> String {
        self.text
    }

    /// One [`Character`] per character code, in string order.
    pub fn characters(&self) -> Characters<'_> {
        Characters {
            inner: self.characters.iter(),
            run_text: &self.text,
        }
    }
}

/// The part of a [`TextObject`] that does not borrow the graphics state. The text object
/// is opened under a short borrow and rebuilt from this under the stream's, once it is
/// known to show text.
pub(crate) struct TextObjectState {
    matrix: Matrix<Text, User>,
    line_matrix: Matrix<Text, User>,
    /// The strings and `TJ` offsets of the last showing operator not yet yielded, in order.
    /// `Tj`, `'` and `"` buffer a single string.
    buffer: Option<VecDeque<TextArrayElement>>,
    /// The text object's ordinal on the page, which its runs carry. Set by [`TextObjects`]
    /// once the object is known to show text.
    ordinal: u32,
}

impl TextObjectState {
    /// The state at `BT`: identity text and line matrices, nothing to show yet, ordinal 0.
    fn begin() -> Self {
        Self {
            matrix: Matrix::coincident(),
            line_matrix: Matrix::coincident(),
            buffer: None,
            ordinal: 0,
        }
    }
}

/// A text object: the state the text operators act on between `BT` and `ET`.
///
/// Its shown strings are read through the [`TextObjectStream`] that owns it.
pub struct TextObject<'a, 'f> {
    state: TextObjectState,
    /// The current transformation matrix in force at `BT`. Governs the transformation of
    /// user space to default user space. Constant for the whole text object, since `cm` is
    /// not allowed inside one, and a `q` … `Q` pair inside one must close before `ET`
    /// (ISO 32000-2, 8.2, 9.4.1). livre does not apply `q` and `Q` met inside a text object.
    pub ctm: Matrix<User, DefaultUser>,
    /// All text state parameters: font, leading, character spacing, word spacing, etc.
    ///
    /// Borrowed from the graphics state: the text state operators inside the object mutate
    /// it in place, so a `Tf` here is still in force in the next text object.
    pub parameters: &'a mut TextStateParameters<'f>,
    /// The page's fonts, which `Tf` selects from.
    pub fonts: &'f Fonts,
}

impl<'a, 'f> TextObject<'a, 'f> {
    /// The text object in `state`, under the CTM and text state in force at its `BT`.
    fn begin(
        state: TextObjectState,
        ctm: Matrix<User, DefaultUser>,
        parameters: &'a mut TextStateParameters<'f>,
        fonts: &'f Fonts,
    ) -> Self {
        Self {
            state,
            ctm,
            parameters,
            fonts,
        }
    }

    /// Text matrix, `Tm`. Governs the transformation of text space to user space. Showing
    /// operators and `TJ` offsets advance it; line moves reset it to the
    /// [line matrix](Self::line_matrix).
    pub fn matrix(&self) -> Matrix<Text, User> {
        self.state.matrix
    }

    /// Text line matrix, `Tlm`: the text matrix at the start of the current line. `Td`,
    /// `TD` and `T*` move from it rather than from the text matrix, so the advance along a
    /// line does not leak into the next one (ISO 32000-2, 9.4.2).
    pub fn line_matrix(&self) -> Matrix<Text, User> {
        self.state.line_matrix
    }

    /// The matrix mapping text space to default user space: `Tm × CTM`. Its translation is
    /// the current position at zero rise: [`Run::start`] maps `(0, rise)` through it.
    /// Its other components carry the orientation and scale of the text, before the font
    /// size is applied.
    pub fn transformation(&self) -> Matrix<Text, DefaultUser> {
        self.state.matrix.then(self.ctm)
    }

    /// Start a new line at `offset` from the start of the current one, expressed in text
    /// space (`Td`): translate the line matrix, and reset the text matrix to it.
    pub fn move_by(&mut self, offset: Displacement<Text>) {
        self.state.line_matrix.translate(offset);
        self.state.matrix = self.state.line_matrix;
    }
    /// Set both the text matrix and the line matrix (`Tm`).
    pub fn set_matrix(&mut self, matrix: Matrix<Text, User>) {
        self.state.matrix = matrix;
        self.state.line_matrix = matrix;
    }
    /// Start a new line, down by the leading from the start of the current one (`T*`).
    pub fn move_to_next_line(&mut self) {
        self.move_by(Displacement::new(0.0, -self.parameters.leading.value));
    }
    /// Buffer a shown string (`Tj`), to be yielded as the next run.
    pub fn add_text(&mut self, text: PDFString) {
        self.state.buffer = Some(VecDeque::from([TextArrayElement::Text(text)]));
    }
    /// Buffer the strings and offsets of a `TJ` array, to be yielded as runs in order, each
    /// offset moving the text matrix before the string that follows it.
    pub fn add_text_array(&mut self, array: Vec<TextArrayElement>) {
        self.state.buffer = Some(array.into());
    }

    /// The current text position in default user space: the point `(0, rise)` of text
    /// space through [`transformation`](Self::transformation). ISO 32000-2, 9.3.7: the rise
    /// shifts the baseline in text space.
    fn origin(&self) -> Point<DefaultUser> {
        let origin: Point<Text> = Point::new(0.0, self.parameters.rise.value);
        self.transformation().apply(origin)
    }

    /// Show `string`: advance the text matrix past each of its glyphs and return the run,
    /// from the text position before the first glyph to the one after the last, with a
    /// [`Character`] per code.
    ///
    /// The selected font splits the string into codes. Each code advances the text matrix
    /// by the displacement of ISO 32000-2, 9.4.4, along its font's
    /// [writing mode](Font::writing_mode), from the code's
    /// [glyph displacement](Font::glyph_displacement); `Tw` applies to the one-byte code 32
    /// only (ISO 32000-2, 9.3.3). `None`, with nothing advanced, when no font is selected.
    fn show(&mut self, string: &PDFString) -> Option<Run> {
        let selected = self.parameters.font.as_ref()?;
        let (id, font, font_size): (FontId, &'f Font, FontSize) =
            (selected.id, selected.font, selected.size);
        let size = font_size.0;
        let start = self.origin();
        // Each glyph starts where the previous one ended: one `origin` per glyph.
        let mut position = start;
        let mut characters = Vec::new();
        let mut text = String::new();

        for code in font.codes(string) {
            let start = position;
            let shift = self.parameters.advance(code);
            self.state.matrix.translate(shift);
            position = self.origin();

            let text_start = text_offset(&text);
            let has_text = match font.decode(code) {
                Some(decoded) => {
                    text.push_str(&decoded);
                    true
                }
                None => {
                    tracing::debug!("No text for code {code:?}: U+FFFD in its place");
                    text.push(char::REPLACEMENT_CHARACTER);
                    false
                }
            };
            characters.push(StoredCharacter {
                code,
                start,
                end: position,
                text_start,
                text_end: text_offset(&text),
                has_text,
            });
        }

        let transformation = self.transformation();
        let up = transformation.apply_displacement(Displacement::new(0.0, size));
        let across = transformation.apply_displacement(Displacement::new(
            size * self.parameters.horizontal_scaling,
            0.0,
        ));

        Some(Run {
            start,
            end: position,
            up,
            across,
            font: id,
            font_size,
            text_object: self.state.ordinal,
            characters,
            text,
        })
    }

    /// The next run buffered by the last showing operator, if any. Consumes the `TJ`
    /// offsets met before it, moving the text matrix.
    fn next_run(&mut self) -> Option<Run> {
        loop {
            let buffer = self.state.buffer.as_mut()?;
            match buffer.pop_front()? {
                TextArrayElement::Text(text) => {
                    if let Some(run) = self.show(&text) {
                        return Some(run);
                    }
                }
                TextArrayElement::Offset(offset) => {
                    let shift = self.parameters.adjustment(offset);
                    self.state.matrix.translate(shift);
                }
            }
        }
    }
}

/// The length of `text` as a byte offset into a run's text. Saturates past `u32::MAX` bytes,
/// which no shown string reaches in practice; a character there reads as having no text.
fn text_offset(text: &str) -> u32 {
    u32::try_from(text.len()).unwrap_or(u32::MAX)
}

/// The text objects of a content stream, in order.
///
/// Owns the operator iterator and the graphics state it builds up: `q`, `Q`, `cm` and the
/// text state operators (`Tf`, `Tc`, ...) met outside `BT` update it, and each text object
/// starts from the CTM and text state then in force. Text positioning and showing
/// operators outside `BT` are illegal and skipped with a warning.
///
/// Borrows the page's [`Fonts`] for `'f`: `Tf` selects from them, and the text state keeps
/// a borrow of the selected font.
///
/// Not an [`Iterator`], since each item borrows it:
///
/// ```
/// # use livre::{content::{operators::Operator, FontId, Fonts, Run, TextObjects}, extraction::{extract, multicomment0, Extract, Name, ReferenceId}};
/// # use winnow::{combinator::{iterator, preceded}, BStr};
/// # let font = extract(&mut BStr::new(b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 32/LastChar 32/Widths[278]>>")).unwrap();
/// # let fonts: Fonts = [(Name::from("F1"), FontId::from(ReferenceId::first(1)), font)].into_iter().collect();
/// # let mut content = BStr::new(b"/F1 12 Tf BT 72 700 Td (Hello) Tj ET");
/// # let mut operators = iterator(&mut content, preceded(multicomment0, Operator::extract));
/// // `fonts` comes from `Page::fonts`.
/// let mut objects = TextObjects::new(&mut operators, &fonts);
/// while let Some(stream) = objects.next_object()? {
///     for run in stream {
/// #       assert_eq!((run.start().x, run.start().y, run.text()), (72.0, 700.0, "Hello"));
///         /* ... */
///     }
/// }
/// # Ok::<(), livre::content::ContentError>(())
/// ```
pub struct TextObjects<'f, Ops> {
    ops: Ops,
    fonts: &'f Fonts,
    graphics_state: GraphicsState<'f>,
    status: ObjectStatus,
    /// The number of text objects handed out so far: the ordinal of the next one.
    handed_out: u32,
}

/// Where a [`TextObjects`] stands relative to its text objects, shared with the
/// [`TextObjectStream`] it lends.
enum ObjectStatus {
    /// Outside any text object.
    Closed,
    /// Inside a text object whose `ET` has not been read yet: its stream was dropped before
    /// the end, or opening it failed.
    Open,
    /// Inside a text object whose stream ended on this error, returned by the next
    /// [`TextObjects::next_object`].
    Failed(ContentError),
}

impl<'f, Ops> TextObjects<'f, Ops>
where
    Ops: Iterator<Item = Operator>,
{
    /// Start at the top of a content stream, with the default graphics state. `Tf` selects
    /// from `fonts`, the fonts of the page the content stream belongs to.
    pub fn new(ops: Ops, fonts: &'f Fonts) -> Self {
        Self {
            ops,
            fonts,
            graphics_state: GraphicsState::default(),
            status: ObjectStatus::Closed,
            handed_out: 0,
        }
    }

    /// The next text object that shows text, or `None` at the end of the content stream.
    /// Text objects closed by `ET` before showing anything are skipped.
    ///
    /// If the previous stream was dropped before its `ET`, the rest of its text object is
    /// skipped first, its text state operators still applied.
    ///
    /// # Errors
    ///
    /// - [`ContentError::NoFontSelected`] if the text object shows text while no `Tf`
    ///   selected a font, in it or earlier in the content stream.
    /// - [`ContentError::IncompleteTextObject`] if the content stream ends inside `BT`
    ///   before any text is shown, or after the previous text object without its `ET`.
    /// - [`ContentError::UnknownFont`] if a `Tf` names a font absent from the fonts. Met
    ///   outside a stream, it is returned at once. Met by a stream, it ends the stream, whose
    ///   items are infallible [`Run`]s: the error is kept and returned by the next call,
    ///   the way winnow's `iterator` reports its error through `finish` after the loop. The
    ///   call after that resumes past the text object's `ET`.
    pub fn next_object(&mut self) -> Result<Option<TextObjectStream<'_, 'f, Ops>>> {
        Ok(self.advance()?.map(|state| self.stream(state)))
    }

    /// The operator iterator, for callers that know how to ask it why it stopped.
    pub(crate) fn ops_mut(&mut self) -> &mut Ops {
        &mut self.ops
    }

    /// Move to the next text object that shows text and return its state, for
    /// [`stream`](Self::stream) to lend out. Split from it so that a caller can look at the
    /// operators after an error or the end, which the borrow of a returned stream forbids.
    pub(crate) fn advance(&mut self) -> Result<Option<TextObjectState>> {
        match std::mem::replace(&mut self.status, ObjectStatus::Closed) {
            ObjectStatus::Failed(error) => {
                // Still inside the failed text object: the next call skips to its `ET`.
                self.status = ObjectStatus::Open;
                return Err(error);
            }
            ObjectStatus::Open => self.skip_to_end()?,
            ObjectStatus::Closed => {}
        }

        loop {
            match self.ops.next() {
                None => return Ok(None),
                Some(Operator::BeginText(_)) => {
                    self.status = ObjectStatus::Open;
                    if let Some(state) = self.start()? {
                        return Ok(Some(state));
                    }
                }
                Some(Operator::GraphicsState(op)) => op.apply(&mut self.graphics_state),
                Some(Operator::Text(TextOperator::TextStateOperator(op))) => {
                    op.apply(self.graphics_state.text_state_mut(), self.fonts)?
                }
                Some(Operator::Text(op)) => {
                    tracing::warn!("Text operator outside `BT`: skipped: {:?}", op);
                }
                Some(Operator::EndText(_)) => {
                    tracing::warn!("`ET` without a matching `BT`: skipped");
                }
                Some(op) => {
                    tracing::debug!("Skipping operator: {:?}", op);
                }
            }
        }
    }

    /// The stream of the text object [`advance`](Self::advance) just reached.
    pub(crate) fn stream(&mut self, state: TextObjectState) -> TextObjectStream<'_, 'f, Ops> {
        let text_object = TextObject::begin(
            state,
            self.graphics_state.ctm(),
            self.graphics_state.text_state_mut(),
            self.fonts,
        );
        TextObjectStream {
            text_object,
            ops: &mut self.ops,
            status: &mut self.status,
        }
    }

    /// Apply the operators following a `BT` until the first showing operator, and return
    /// the text object's state as it shows it. `None` if `ET` comes first: the object is
    /// empty.
    fn start(&mut self) -> Result<Option<TextObjectState>> {
        let mut text_object = TextObject::begin(
            TextObjectState::begin(),
            self.graphics_state.ctm(),
            self.graphics_state.text_state_mut(),
            self.fonts,
        );

        for operator in &mut self.ops {
            match operator {
                Operator::EndText(_) => {
                    self.status = ObjectStatus::Closed;
                    return Ok(None);
                }
                Operator::Text(TextOperator::TextShowingOperator(op)) => {
                    if text_object.parameters.font.is_none() {
                        return Err(ContentError::NoFontSelected);
                    }
                    op.apply(&mut text_object);
                    let mut state = text_object.state;
                    // Counted once it shows text, so that an empty object takes no ordinal.
                    state.ordinal = self.handed_out;
                    self.handed_out = self.handed_out.saturating_add(1);
                    return Ok(Some(state));
                }
                Operator::Text(op) => op.apply(&mut text_object)?,
                _ => {
                    tracing::debug!("Skipping operator: {:?}", operator);
                }
            }
        }

        self.status = ObjectStatus::Closed;
        Err(ContentError::IncompleteTextObject)
    }

    /// Skip to the `ET` of a text object left open, applying its text state operators: they
    /// stay in force after it.
    fn skip_to_end(&mut self) -> Result<()> {
        self.status = ObjectStatus::Closed;

        for operator in &mut self.ops {
            match operator {
                Operator::EndText(_) => return Ok(()),
                Operator::Text(TextOperator::TextStateOperator(op)) => {
                    op.apply(self.graphics_state.text_state_mut(), self.fonts)?
                }
                _ => {}
            }
        }

        Err(ContentError::IncompleteTextObject)
    }
}

/// A [`TextObject`] and the operators that apply to it, up to its `ET`.
///
/// Iterates over the object's shown strings as [`Run`]s: each carries its start position in
/// default user space, its characters, its decoded text and its font. The other text state
/// parameters in force for the run just yielded are read from
/// [`text_object`](Self::text_object).
///
/// Borrows the [`TextObjects`] it comes from: its operators, and the graphics state's text
/// state through the text object. A `Tf` naming an unknown font ends the stream; the
/// error is returned by the next [`TextObjects::next_object`].
pub struct TextObjectStream<'a, 'f, Ops> {
    text_object: TextObject<'a, 'f>,
    ops: &'a mut Ops,
    /// The owning [`TextObjects`]'s status: closed on `ET`, failed on an operator error.
    status: &'a mut ObjectStatus,
}

impl<'a, 'f, Ops> TextObjectStream<'a, 'f, Ops> {
    /// The text object in its current state: the font and parameters that applied to the
    /// last run yielded, and the text matrix advanced past it, at that run's [`Run::end`].
    pub fn text_object(&self) -> &TextObject<'a, 'f> {
        &self.text_object
    }

    /// Give the text object's state back, for [`TextObjects::stream`] to resume it later.
    ///
    /// The owning [`TextObjects`]'s status is left as the stream set it: still open if the
    /// stream has not reported its end. [`TextObjects::advance`] must not be called before
    /// the resumed stream does, or it skips the rest of the object.
    pub(crate) fn into_state(self) -> TextObjectState {
        self.text_object.state
    }
}

impl<Ops> Iterator for TextObjectStream<'_, '_, Ops>
where
    Ops: Iterator<Item = Operator>,
{
    type Item = Run;

    /// The next shown string, applying the text operators before it. Ends at `ET`, with
    /// the operators, or at an operator that fails to apply.
    fn next(&mut self) -> Option<Run> {
        if let ObjectStatus::Failed(_) = self.status {
            return None;
        }

        loop {
            if let Some(run) = self.text_object.next_run() {
                return Some(run);
            }

            let op = self.ops.next()?;
            match op {
                Operator::EndText(_) => {
                    *self.status = ObjectStatus::Closed;
                    return None;
                }
                Operator::Text(op) => {
                    if let Err(error) = op.apply(&mut self.text_object) {
                        *self.status = ObjectStatus::Failed(error);
                        return None;
                    }
                }
                _ => {
                    tracing::debug!("Skipping operator: {:?}", op);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use winnow::{combinator::preceded, BStr};

    use crate::extraction::multicomment0;

    use std::sync::LazyLock;

    use super::*;
    use crate::content::font::tests::{fonts, HELVETICA, HELVETICA_STANDARD};

    /// Parse a content stream into its operators.
    pub(super) fn operators(input: &[u8]) -> Vec<Operator> {
        let mut stream = BStr::new(input);
        let mut it =
            winnow::combinator::iterator(&mut stream, preceded(multicomment0, Operator::extract));
        let ops: Vec<Operator> = (&mut it).collect();
        it.finish().unwrap();
        ops
    }

    /// The characters of `run`, collected for indexing and slice patterns.
    pub(super) fn characters(run: &Run) -> Vec<Character<'_>> {
        run.characters().collect()
    }

    /// The fonts the tests' content streams select: `F1`, `F2` and `F4`.
    pub(super) static PAGE_FONTS: LazyLock<Fonts> =
        LazyLock::new(|| fonts(&[("F1", HELVETICA), ("F2", HELVETICA), ("F4", HELVETICA)]));

    /// The text objects of a content stream, selecting from `fonts`.
    fn objects_with<'f>(
        input: &[u8],
        fonts: &'f Fonts,
    ) -> TextObjects<'f, std::vec::IntoIter<Operator>> {
        TextObjects::new(operators(input).into_iter(), fonts)
    }

    /// The text objects of a content stream, selecting from [`PAGE_FONTS`].
    fn objects(input: &[u8]) -> TextObjects<'static, std::vec::IntoIter<Operator>> {
        objects_with(input, &PAGE_FONTS)
    }

    /// The resource name and size of a selected font.
    type Selected = (Name, FontSize);

    /// A shown string, decoded, with the font in force when it was yielded.
    type Shown = (String, Option<Selected>);

    fn selected(parameters: &TextStateParameters) -> Option<Selected> {
        parameters.font.as_ref().map(|f| (f.name.clone(), f.size))
    }

    /// Every text object of a content stream, as the runs it yields, each with the font in
    /// force when it was yielded.
    fn runs(input: &[u8]) -> Result<Vec<Vec<Shown>>> {
        let mut objects = objects(input);
        let mut out = Vec::new();

        while let Some(mut stream) = objects.next_object()? {
            let mut runs = Vec::new();
            while let Some(run) = stream.next() {
                runs.push((run.into_text(), selected(stream.text_object().parameters)));
            }
            out.push(runs);
        }

        Ok(out)
    }

    fn font(name: &str, size: f32) -> Selected {
        (Name::from(name), FontSize(size))
    }

    fn run(text: &str, name: &str, size: f32) -> Shown {
        (text.to_string(), Some(font(name, size)))
    }

    #[test]
    fn tf_selects_the_font_from_the_page_fonts() {
        let fonts = fonts(&[("F1", HELVETICA)]);
        let mut objects = objects_with(b"/F1 12 Tf BT (a) Tj ET", &fonts);
        let mut stream = objects.next_object().unwrap().unwrap();

        stream.next().unwrap();
        let selected = stream.text_object().parameters.font.as_ref().unwrap();
        assert_eq!(selected.name, Name::from("F1"));
        assert_eq!(Some(selected.id), fonts.id(&"F1".into()));
        assert!(std::ptr::eq(
            selected.font,
            fonts.get(&"F1".into()).unwrap()
        ));
        assert_eq!(selected.size, FontSize(12.0));
    }

    #[test]
    fn tf_selects_the_id_the_name_maps_to() {
        let fonts = fonts(&[("F1", HELVETICA), ("F2", HELVETICA)]);
        let mut objects = objects_with(b"/F2 12 Tf BT (a) Tj ET", &fonts);
        let mut stream = objects.next_object().unwrap().unwrap();

        stream.next().unwrap();
        let selected = stream.text_object().parameters.font.as_ref().unwrap();
        assert_eq!(Some(selected.id), fonts.id(&"F2".into()));
        assert_ne!(Some(selected.id), fonts.id(&"F1".into()));
    }

    #[test]
    fn tf_with_an_unknown_font_outside_bt_is_an_error() {
        let fonts = fonts(&[("F1", HELVETICA)]);
        let mut objects = objects_with(b"/F9 12 Tf", &fonts);

        assert!(matches!(
            objects.next_object(),
            Err(ContentError::UnknownFont(name)) if name == Name::from("F9")
        ));
    }

    #[test]
    fn tf_with_an_unknown_font_inside_bt_ends_the_stream_then_errors() {
        let fonts = fonts(&[("F1", HELVETICA)]);
        let mut objects = objects_with(b"BT /F1 12 Tf (a) Tj /F9 10 Tf (b) Tj ET", &fonts);

        let stream = objects.next_object().unwrap().unwrap();
        let texts: Vec<String> = stream.map(Run::into_text).collect();
        assert_eq!(texts, ["a"]);

        assert!(matches!(
            objects.next_object(),
            Err(ContentError::UnknownFont(name)) if name == Name::from("F9")
        ));
    }

    #[test]
    fn tf_with_an_unknown_font_before_the_first_run_is_an_error() {
        let fonts = fonts(&[("F1", HELVETICA)]);
        let mut objects = objects_with(b"BT /F9 10 Tf (b) Tj ET", &fonts);

        assert!(matches!(
            objects.next_object(),
            Err(ContentError::UnknownFont(name)) if name == Name::from("F9")
        ));
    }

    #[test]
    fn tf_before_bt_selects_the_font() {
        assert_eq!(
            runs(b"/F1 12 Tf BT (a) Tj ET").unwrap(),
            [vec![run("a", "F1", 12.0)]]
        );
    }

    #[test]
    fn tf_carries_over_to_the_next_text_object() {
        assert_eq!(
            runs(b"BT /F1 12 Tf (a) Tj ET BT (b) Tj ET").unwrap(),
            [vec![run("a", "F1", 12.0)], vec![run("b", "F1", 12.0)]]
        );
    }

    #[test]
    fn big_q_restores_the_text_state() {
        assert_eq!(
            runs(b"/F1 12 Tf q /F2 8 Tf BT (a) Tj ET Q BT (b) Tj ET").unwrap(),
            [vec![run("a", "F2", 8.0)], vec![run("b", "F1", 12.0)]]
        );
    }

    #[test]
    fn big_q_restores_the_ctm_and_the_text_state_together() {
        let mut objects = objects(b"q 2 0 0 2 0 0 cm /F1 12 Tf Q BT (a) Tj ET");
        assert_eq!(objects.graphics_state.ctm(), Matrix::coincident());
        assert!(matches!(
            objects.next_object(),
            Err(ContentError::NoFontSelected)
        ));
        assert_eq!(objects.graphics_state.ctm(), Matrix::coincident());
    }

    #[test]
    fn showing_text_with_no_font_anywhere_is_an_error() {
        assert!(matches!(
            objects(b"BT (a) Tj ET").next_object(),
            Err(ContentError::NoFontSelected)
        ));
    }

    #[test]
    fn showing_text_outside_bt_is_skipped() {
        assert_eq!(
            runs(b"(a) Tj BT /F1 12 Tf (b) Tj ET").unwrap(),
            [vec![run("b", "F1", 12.0)]]
        );
    }

    #[test]
    fn empty_text_object_is_skipped() {
        assert_eq!(
            runs(b"BT ET BT /F1 12 Tf (a) Tj ET").unwrap(),
            [vec![run("a", "F1", 12.0)]]
        );
    }

    #[test]
    fn empty_text_object_does_not_leak_its_position() {
        // Without the skip, the `Td` of the empty object would leak into the next one.
        let mut objects = objects(b"BT 0 10 Td ET BT /F1 12 Tf (a) Tj ET");
        let mut stream = objects.next_object().unwrap().unwrap();

        let run = stream.next().unwrap();
        assert_eq!((run.start(), run.text()), (Point::new(0.0, 0.0), "a"));
        assert!(stream.next().is_none());
    }

    #[test]
    fn trailing_empty_text_object_ends_the_content() {
        assert!(objects(b"BT ET").next_object().unwrap().is_none());
    }

    #[test]
    fn missing_et_is_an_incomplete_text_object() {
        let mut objects = objects(b"BT /F1 12 Tf (a) Tj");

        let stream = objects.next_object().unwrap().unwrap();
        let texts: Vec<String> = stream.map(Run::into_text).collect();
        assert_eq!(texts, ["a"]);

        assert!(matches!(
            objects.next_object(),
            Err(ContentError::IncompleteTextObject)
        ));
    }

    #[test]
    fn content_ending_right_after_bt_is_an_incomplete_text_object() {
        assert!(matches!(
            objects(b"BT /F1 12 Tf").next_object(),
            Err(ContentError::IncompleteTextObject)
        ));
    }

    #[test]
    fn dropped_stream_still_applies_the_rest_of_its_text_state() {
        let mut objects = objects(b"BT /F1 12 Tf (a) Tj /F2 8 Tf (b) Tj ET BT (c) Tj ET");

        drop(objects.next_object().unwrap().unwrap());
        let mut stream = objects.next_object().unwrap().unwrap();

        let run = stream.next().unwrap();
        assert_eq!(run.text(), "c");
        assert_eq!(
            selected(stream.text_object().parameters),
            Some(font("F2", 8.0))
        );
    }

    #[test]
    fn second_tf_updates_the_font() {
        assert_eq!(
            runs(b"BT /F1 12 Tf (a) Tj /F2 10 Tf (b) Tj ET").unwrap(),
            [vec![run("a", "F1", 12.0), run("b", "F2", 10.0)]]
        );
    }

    #[test]
    fn tj_offset_scales_with_font_size_and_horizontal_scaling() {
        // tx = -n/1000 · Tfs · Th: 500/1000 · 10 · 2. `A` is zero wide in `F1`, so
        // only the offset moves `(B)`.
        let mut objects = objects(b"BT /F1 10 Tf 200 Tz [(A) -500 (B)] TJ ET");
        let stream = objects.next_object().unwrap().unwrap();
        let positions: Vec<Point<DefaultUser>> = stream.map(|run| run.start()).collect();
        assert_eq!(positions, [Point::new(0.0, 0.0), Point::new(10.0, 0.0)]);
    }

    #[test]
    fn big_td_sets_the_leading_used_by_t_star() {
        let mut objects = objects(b"BT /F1 12 Tf 0 -14 TD (a) Tj T* (b) Tj ET");
        let mut stream = objects.next_object().unwrap().unwrap();

        let run = stream.next().unwrap();
        assert_eq!((run.start(), run.text()), (Point::new(0.0, -14.0), "a"));
        assert_eq!(stream.text_object().parameters.leading, Length::new(14.0));
        let run = stream.next().unwrap();
        assert_eq!((run.start(), run.text()), (Point::new(0.0, -28.0), "b"));
    }

    #[test]
    fn double_quote_moves_to_the_next_line_and_sets_the_spacing() {
        let mut objects = objects(b"BT /F1 12 Tf 14 TL 3 1 (a) \" ET");
        let mut stream = objects.next_object().unwrap().unwrap();

        let run = stream.next().unwrap();
        assert_eq!((run.start(), run.text()), (Point::new(0.0, -14.0), "a"));
        assert_eq!(
            stream.text_object().parameters.word_spacing,
            Length::new(3.0)
        );
        assert_eq!(
            stream.text_object().parameters.character_spacing,
            Length::new(1.0)
        );
    }

    #[test]
    fn text_object_exposes_its_matrices() {
        // The standard-14 widths, so that `a` and `b` advance the text matrix.
        let fonts = fonts(&[("F1", HELVETICA_STANDARD)]);
        let mut objects = objects_with(b"/F1 10 Tf BT 10 20 Td (ab) Tj ET", &fonts);
        let mut stream = objects.next_object().unwrap().unwrap();
        let end = stream.next().unwrap().end();

        let text_object = stream.text_object();
        assert_eq!(
            text_object.line_matrix().translation(),
            Point::new(10.0, 20.0)
        );
        // Identity CTM and zero rise: the text matrix's translation is the run's end.
        let Point { x, y, .. } = text_object.matrix().translation();
        assert!(
            (x - end.x).abs() < 1e-3 && (y - end.y).abs() < 1e-3,
            "expected ({}, {}), got ({x}, {y})",
            end.x,
            end.y
        );
        assert!(x > 10.0, "the text matrix did not advance past the run");
    }
}

#[cfg(test)]
mod run_font_tests {
    use super::tests::{operators, PAGE_FONTS};
    use super::*;

    /// Every run of a content stream, selecting from [`PAGE_FONTS`].
    fn runs(input: &[u8]) -> Vec<Run> {
        let mut objects = TextObjects::new(operators(input).into_iter(), &PAGE_FONTS);
        let mut runs = Vec::new();
        while let Some(stream) = objects.next_object().unwrap() {
            runs.extend(stream);
        }
        runs
    }

    fn id(name: &str) -> FontId {
        PAGE_FONTS.id(&Name::from(name)).unwrap()
    }

    fn fonts(runs: &[Run]) -> Vec<FontId> {
        runs.iter().map(Run::font).collect()
    }

    fn ordinals(runs: &[Run]) -> Vec<u32> {
        runs.iter().map(Run::text_object).collect()
    }

    #[test]
    fn strings_under_one_tf_share_a_font() {
        let runs = runs(b"BT /F1 12 Tf (a) Tj (b) Tj ET");
        assert_eq!(fonts(&runs), [id("F1"), id("F1")]);
    }

    #[test]
    fn tf_between_two_strings_changes_the_font() {
        let runs = runs(b"BT /F1 12 Tf (a) Tj /F2 12 Tf (b) Tj ET");
        assert_eq!(fonts(&runs), [id("F1"), id("F2")]);
        assert_ne!(id("F1"), id("F2"));
    }

    #[test]
    fn tf_before_bt_gives_the_font() {
        let runs = runs(b"/F2 12 Tf BT (a) Tj ET");
        assert_eq!(fonts(&runs), [id("F2")]);
    }

    #[test]
    fn tf_in_an_earlier_text_object_gives_the_font() {
        let runs = runs(b"BT /F4 12 Tf (a) Tj ET BT (b) Tj ET");
        assert_eq!(fonts(&runs), [id("F4"), id("F4")]);
    }

    #[test]
    fn font_size_is_the_tf_operand() {
        let runs = runs(b"BT /F1 9 Tf (a) Tj /F2 1 Tf 26 0 0 26 100 700 Tm (b) Tj ET");
        let sizes: Vec<FontSize> = runs.iter().map(Run::font_size).collect();
        assert_eq!(sizes, [FontSize(9.0), FontSize(1.0)]);
        // The text matrix scales the drawn size, not the nominal one.
        assert_eq!(runs[1].up(), Displacement::new(0.0, 26.0));
    }

    #[test]
    fn text_objects_are_numbered_from_zero() {
        let runs = runs(b"/F1 12 Tf BT (a) Tj ET BT (b) Tj (c) Tj ET BT (d) Tj ET");
        assert_eq!(ordinals(&runs), [0, 1, 1, 2]);
    }

    #[test]
    fn runs_of_a_tj_array_share_their_text_object() {
        let runs = runs(b"/F1 12 Tf BT (a) Tj ET BT [(b) -500 (c) 200 (d)] TJ ET");
        assert_eq!(ordinals(&runs), [0, 1, 1, 1]);
    }

    #[test]
    fn an_empty_text_object_takes_no_ordinal() {
        let runs = runs(b"/F1 12 Tf BT (a) Tj ET BT 0 10 Td ET BT (b) Tj ET");
        assert_eq!(ordinals(&runs), [0, 1]);
    }

    #[test]
    fn a_text_object_failing_to_open_takes_no_ordinal() {
        let mut objects = TextObjects::new(
            operators(b"/F1 12 Tf BT (a) Tj ET BT /F9 12 Tf (b) Tj ET BT /F1 12 Tf (c) Tj ET")
                .into_iter(),
            &PAGE_FONTS,
        );
        let first: Vec<u32> = objects
            .next_object()
            .unwrap()
            .unwrap()
            .map(|run| run.text_object())
            .collect();
        assert!(matches!(
            objects.next_object(),
            Err(ContentError::UnknownFont(_))
        ));
        let mut objects_after = Vec::new();
        while let Ok(Some(stream)) = objects.next_object() {
            objects_after.extend(stream.map(|run| run.text_object()));
        }
        assert_eq!((first, objects_after), (vec![0], vec![1]));
    }
}

#[cfg(test)]
mod graphics_state_tests {
    use winnow::{combinator::preceded, BStr};

    use crate::extraction::multicomment0;

    use super::*;

    /// The text objects of a content stream, selecting `F1` and `F4` from the page fonts.
    fn objects(input: &[u8]) -> TextObjects<'static, std::vec::IntoIter<Operator>> {
        let mut stream = BStr::new(input);
        let mut it =
            winnow::combinator::iterator(&mut stream, preceded(multicomment0, Operator::extract));
        let ops: Vec<Operator> = (&mut it).collect();
        it.finish().unwrap();
        TextObjects::new(ops.into_iter(), &super::tests::PAGE_FONTS)
    }

    /// Every run start of a content stream.
    fn positions(input: &[u8]) -> Vec<Point<DefaultUser>> {
        let mut objects = objects(input);
        let mut positions = Vec::new();

        while let Some(stream) = objects.next_object().unwrap() {
            positions.extend(stream.map(|run| run.start()));
        }

        positions
    }

    fn assert_close(Point { x, y, .. }: Point<DefaultUser>, (ex, ey): (f32, f32)) {
        assert!(
            (x - ex).abs() < 1e-3 && (y - ey).abs() < 1e-3,
            "expected ({ex}, {ey}), got ({x}, {y})"
        );
    }

    #[test]
    fn cm_before_bt_transforms_the_run_position() {
        // (5, 7) in text space, scaled by 2 and moved by (10, 20).
        let positions = positions(b"2 0 0 2 10 20 cm BT /F1 12 Tf 5 7 Td (a) Tj ET");
        assert_eq!(positions, vec![Point::new(20.0, 34.0)]);
    }

    #[test]
    fn q_and_big_q_restore_the_ctm_between_text_objects() {
        let positions =
            positions(b"q 1 0 0 1 100 0 cm BT /F1 12 Tf (a) Tj ET Q BT /F1 12 Tf (b) Tj ET");
        assert_eq!(
            positions,
            vec![Point::new(100.0, 0.0), Point::new(0.0, 0.0)]
        );
    }

    #[test]
    fn unbalanced_big_q_is_ignored() {
        let positions = positions(b"/F1 12 Tf Q 1 0 0 1 3 4 cm BT (a) Tj ET");
        assert_eq!(positions, vec![Point::new(3.0, 4.0)]);
    }

    /// The first line of `tests/resources/text.pdf` (Skia output): the page is flipped once,
    /// then each line is wrapped in `q … Q` and positioned by its own `cm`. The expected
    /// value is `(0.75·x + 72, 792 − (0.75·(0.4798 + 13.2773) + 86.546))`.
    const SKIA_LINE: &[u8] = b"1 0 0 -1 0 792 cm
q
.75 0 0 .75 72 86.546265 cm
BT
/F4 14.666667 Tf
1 0 0 -1 80.65947 .47981739 Tm
0 -13.2773438 Td
<004D> Tj
ET
Q";

    #[test]
    fn skia_line_lands_in_the_text_column() {
        let positions = positions(SKIA_LINE);
        assert_eq!(positions.len(), 1);
        assert_close(positions[0], (132.4946, 695.1359));
    }

    #[test]
    fn td_after_tj_starts_from_the_line_matrix() {
        // `Td` moves from the line matrix, which the `TJ` offset of -500 · 10 / 1000 = 5
        // does not shift: `(C)` is at (0, -12), not (5, -12).
        let positions = positions(b"BT /F1 10 Tf [(A) -500 (B)] TJ 0 -12 Td (C) Tj ET");
        assert_eq!(positions[2], Point::new(0.0, -12.0));
    }

    #[test]
    fn td_after_tm_starts_from_the_set_matrix() {
        let positions = positions(b"BT /F1 10 Tf 1 0 0 1 10 10 Tm 5 0 Td (a) Tj ET");
        assert_eq!(positions, vec![Point::new(15.0, 10.0)]);
    }

    #[test]
    fn td_after_tm_ignores_the_tj_offsets_between_them() {
        let positions =
            positions(b"BT /F1 10 Tf 1 0 0 1 10 10 Tm [(a) -500 (b)] TJ 5 0 Td (c) Tj ET");
        assert_eq!(positions[2], Point::new(15.0, 10.0));
    }

    #[test]
    fn t_star_starts_from_the_line_matrix() {
        // `TD` sets the leading to 14; the `TJ` offset moves the text matrix by 5 but not
        // the line matrix, which `T*` moves from.
        let positions =
            positions(b"BT /F1 10 Tf 1 0 0 1 10 100 Tm 0 -14 TD [(a) -500 (b)] TJ T* (c) Tj ET");
        assert_eq!(
            positions,
            vec![
                Point::new(10.0, 86.0),
                Point::new(15.0, 86.0),
                Point::new(10.0, 72.0)
            ]
        );
    }

    #[test]
    fn rise_offsets_the_reported_position() {
        let positions = positions(b"BT /F1 10 Tf 3 Ts (a) Tj ET");
        assert_eq!(positions, vec![Point::new(0.0, 3.0)]);
    }

    #[test]
    fn rise_is_in_text_space() {
        let positions = positions(b"BT /F1 10 Tf 2 0 0 2 0 0 Tm 3 Ts (a) Tj ET");
        assert_eq!(positions, vec![Point::new(0.0, 6.0)]);
    }

    #[test]
    fn transformation_is_the_text_matrix_times_the_ctm() {
        let mut objects = objects(SKIA_LINE);
        let mut stream = objects.next_object().unwrap().unwrap();
        stream.next().unwrap();

        let transformation = stream.text_object().transformation();

        // The `Tm` flip and the page flip cancel: text-space "up" is page "up", scaled by 0.75.
        assert_close(Point::new(transformation.a, transformation.d), (0.75, 0.75));
        assert_close(Point::new(transformation.b, transformation.c), (0.0, 0.0));
        assert_close(transformation.translation(), (132.4946, 695.1359));
    }

    /// Every run of a content stream, as its text and its start.
    fn shown(input: &[u8]) -> (Vec<String>, Vec<Point<DefaultUser>>) {
        let mut objects = objects(input);
        let mut shown = (Vec::new(), Vec::new());

        while let Some(stream) = objects.next_object().unwrap() {
            for run in stream {
                shown.1.push(run.start());
                shown.0.push(run.into_text());
            }
        }

        shown
    }

    #[test]
    fn bracket_in_a_shown_string_does_not_end_the_text_object() {
        // pdfTeX shows a lone bracket this way: the `[` in the string opens nothing.
        let (texts, _) = shown(b"BT /F1 10 Tf [([)]TJ [([0)]TJ (a) Tj ET");
        assert_eq!(texts, ["[", "[0", "a"]);
    }

    #[test]
    fn bracket_in_a_shown_string_does_not_swallow_the_operators_up_to_the_next_bracket() {
        // Page 2 of arXiv 2201.00037v1, with the fonts of the tests. The `]` closing the
        // next array must not be taken for the end of the first: the `Tf`, the two `Td`
        // and the name in between are operators, and the last `Td` undoes the first two.
        let (texts, starts) = shown(
            b"BT /F1 10 Tf 100 700 Td [(plane)-333([)]TJ /F2 10 Tf 403.71 0 Td \
              [(Colomb)51(o)]TJ /F1 10 Tf 37.8 0 Td [(,)]TJ -441.51 -13.151 Td [(1966;)]TJ ET",
        );

        assert_eq!(texts, ["plane", "[", "Colomb", "o", ",", "1966;"]);
        // 100 + 403.71, then + 37.8, then - 441.51 and a line down.
        assert_close(starts[2], (503.71, 700.0));
        assert_close(starts[4], (541.51, 700.0));
        assert_close(starts[5], (100.0, 686.849));
    }
}

#[cfg(test)]
mod advance_tests {
    use winnow::{combinator::preceded, BStr};

    use crate::extraction::multicomment0;

    use super::*;
    use crate::content::font::tests::fonts;

    /// Helvetica from code 32 to 66: space is 278, `A` and `B` are 667, the codes between
    /// them are zero wide.
    fn helvetica() -> Vec<u8> {
        let mut widths = vec!["278"];
        widths.extend(std::iter::repeat_n("0", 32));
        widths.extend(["667", "667"]);
        format!(
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 32/LastChar 66/Widths[{}]>>",
            widths.join(" ")
        )
        .into_bytes()
    }

    /// `F1` is [`helvetica`]; `F2` an `Identity-H` `Type0` font whose `A`
    /// (CID 65) is 500 wide and every other CID zero; `F3` a `Type3` font whose `a` is
    /// 50 units of a 1/100 glyph space; `F4` a font whose only width is `a`'s, with a
    /// `/MissingWidth` of 250.
    static FONTS: std::sync::LazyLock<Fonts> = std::sync::LazyLock::new(|| {
        fonts(&[
            ("F1", &helvetica()),
            (
                "F2",
                b"<</Type/Font/Subtype/Type0/BaseFont/Calibri/Encoding/Identity-H\
                  /DescendantFonts[<</Type/Font/Subtype/CIDFontType2/BaseFont/Calibri/DW 0/W[65[500]]>>]>>",
            ),
            (
                "F3",
                b"<</Type/Font/Subtype/Type3/FontMatrix[0.01 0 0 0.01 0 0]/FirstChar 97/LastChar 97/Widths[50]>>",
            ),
            (
                "F4",
                b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 97/LastChar 97/Widths[500]/FontDescriptor<</MissingWidth 250>>>>",
            ),
        ])
    });

    /// Every run of a content stream, selecting from [`FONTS`].
    fn runs(input: &[u8]) -> Vec<Run> {
        let mut stream = BStr::new(input);
        let mut it =
            winnow::combinator::iterator(&mut stream, preceded(multicomment0, Operator::extract));
        let ops: Vec<Operator> = (&mut it).collect();
        it.finish().unwrap();

        let mut objects = TextObjects::new(ops.into_iter(), &FONTS);
        let mut runs = Vec::new();
        while let Some(stream) = objects.next_object().unwrap() {
            runs.extend(stream);
        }
        runs
    }

    /// The single run of a content stream.
    fn run(input: &[u8]) -> Run {
        let runs = runs(input);
        assert_eq!(runs.len(), 1, "{runs:?}");
        runs.into_iter().next().unwrap()
    }

    fn assert_close(Point { x, y, .. }: Point<DefaultUser>, (ex, ey): (f32, f32)) {
        assert!(
            (x - ex).abs() < 1e-4 && (y - ey).abs() < 1e-4,
            "expected ({ex}, {ey}), got ({x}, {y})"
        );
    }

    #[test]
    fn width_advances_by_the_font_size() {
        // 667/1000 · 10.
        let run = run(b"BT /F1 10 Tf (A) Tj ET");
        assert_close(run.start(), (0.0, 0.0));
        assert_close(run.end(), (6.67, 0.0));
    }

    #[test]
    fn tj_offset_comes_after_the_advance() {
        // `A`: 667/1000 · 10 = 6.67; offset: 500/1000 · 10 = 5; `B` from 11.67 to
        // 11.67 + 6.67 = 18.34.
        let runs = runs(b"BT /F1 10 Tf [(A) -500 (B)] TJ ET");
        assert_close(runs[0].end(), (6.67, 0.0));
        assert_close(runs[1].start(), (11.67, 0.0));
        assert_close(runs[1].end(), (18.34, 0.0));
    }

    #[test]
    fn character_spacing_applies_to_every_glyph() {
        // (667/1000 · 10 + 1) · 2 = 13.34 + 2.
        let run = run(b"BT /F1 10 Tf 1 Tc (AB) Tj ET");
        assert_close(run.end(), (13.34 + 2.0, 0.0));
    }

    #[test]
    fn word_spacing_applies_to_the_one_byte_space() {
        // 667/1000 · 10 + (278/1000 · 10 + 2) + 667/1000 · 10.
        let run = run(b"BT /F1 10 Tf 2 Tw (A B) Tj ET");
        assert_close(run.end(), (6.67 + 2.78 + 2.0 + 6.67, 0.0));
    }

    #[test]
    fn word_spacing_skips_two_byte_codes() {
        // `A ` is the two-byte code 0x4120 and the odd `B` is dropped; `<0020>` is the
        // two-byte code 32. Both take `/DW` 0, and `Tw` applies to neither: 0.
        let runs = runs(b"BT /F2 10 Tf 2 Tw (A B) Tj <0020> Tj ET");
        assert_close(runs[0].end(), (0.0, 0.0));
        assert_close(runs[1].end(), (0.0, 0.0));
    }

    #[test]
    fn horizontal_scaling_scales_the_advance() {
        // 667/1000 · 10 · 50/100.
        let run = run(b"BT /F1 10 Tf 50 Tz (A) Tj ET");
        assert_close(run.end(), (3.335, 0.0));
    }

    #[test]
    fn type3_widths_go_through_the_font_matrix() {
        // 50 · 0.01 · 10.
        let run = run(b"BT /F3 10 Tf (a) Tj ET");
        assert_close(run.end(), (5.0, 0.0));
    }

    #[test]
    fn codes_outside_the_table_get_the_missing_width() {
        // `b` is past `/LastChar`: 250/1000 · 10.
        let run = run(b"BT /F4 10 Tf (b) Tj ET");
        assert_close(run.end(), (2.5, 0.0));
    }

    #[test]
    #[tracing_test::traced_test]
    fn composite_fonts_advance_by_their_cid_widths() {
        // `A` is 500/1000 · 10, `B` past `/W` gets `/DW` 0; plus 1 Tc each.
        let run = run(b"BT /F2 10 Tf 1 Tc 3 0 Td (\\000A\\000B) Tj ET");
        assert_close(run.start(), (3.0, 0.0));
        assert_close(run.end(), (3.0 + 5.0 + 1.0 + 1.0, 0.0));
        // `FONTS` may be built in this test, so the `Type3` font's own warning can show.
        logs_assert(|lines: &[&str]| {
            match lines.iter().find(|line| {
                line.contains(" WARN ") && !line.contains("livre::content::font::type3")
            }) {
                Some(line) => Err(format!("unexpected warning: {line}")),
                None => Ok(()),
            }
        });
    }

    #[test]
    fn rise_offsets_start_and_end_but_not_the_advance() {
        // Both at y = 3; x as without the rise, 667/1000 · 10.
        let run = run(b"BT /F1 10 Tf 3 Ts (A) Tj ET");
        assert_close(run.start(), (0.0, 3.0));
        assert_close(run.end(), (6.67, 3.0));
    }

    #[test]
    fn advance_carries_to_the_next_string() {
        // `'` moves to the next line; `Tj` after a `Tj` starts at the end of the first.
        let runs = runs(b"BT /F1 10 Tf 12 TL (A) Tj (B) Tj (A) ' ET");
        assert_close(runs[1].start(), (6.67, 0.0));
        assert_close(runs[1].end(), (13.34, 0.0));
        assert_close(runs[2].start(), (0.0, -12.0));
        assert_close(runs[2].end(), (6.67, -12.0));
    }

    #[test]
    fn advance_and_adjustment_are_zero_without_a_font() {
        let parameters = TextStateParameters {
            character_spacing: Length::new(2.0),
            ..TextStateParameters::default()
        };
        let zero = Displacement::new(0.0, 0.0);
        assert_eq!(parameters.advance(Code::one_byte(65)), zero);
        assert_eq!(parameters.adjustment(-500.0), zero);
    }

    fn assert_displacement_close(
        Displacement { dx, dy, .. }: Displacement<DefaultUser>,
        (ex, ey): (f32, f32),
    ) {
        assert!(
            (dx - ex).abs() < 1e-4 && (dy - ey).abs() < 1e-4,
            "expected ({ex}, {ey}), got ({dx}, {dy})"
        );
    }

    #[test]
    fn up_is_the_font_size_scaled_by_the_text_matrix() {
        // `1 Tf` scaled by `Tm`: the glyphs are 26 tall on the page.
        let run = run(b"BT /F1 1 Tf 26 0 0 26 100 700 Tm (A) Tj ET");
        assert_displacement_close(run.up(), (0.0, 26.0));
    }

    #[test]
    fn up_is_scaled_by_the_ctm() {
        let run = run(b"2 0 0 2 0 0 cm BT /F1 1 Tf 26 0 0 26 100 700 Tm (A) Tj ET");
        assert_displacement_close(run.up(), (0.0, 52.0));
    }

    #[test]
    fn up_turns_with_the_text_matrix() {
        // A quarter turn anticlockwise: text space "up" points to the page's left.
        let run = run(b"BT /F1 1 Tf 0 26 -26 0 100 700 Tm (A) Tj ET");
        assert_displacement_close(run.up(), (-26.0, 0.0));
    }

    #[test]
    fn up_ignores_the_rise_and_the_horizontal_scaling() {
        let run = run(b"BT /F1 10 Tf 3 Ts 50 Tz (A) Tj ET");
        assert_displacement_close(run.up(), (0.0, 10.0));
    }

    #[test]
    fn across_is_the_font_size_scaled_by_the_text_matrix() {
        let run = run(b"BT /F1 1 Tf 26 0 0 26 100 700 Tm (A) Tj ET");
        assert_displacement_close(run.across(), (26.0, 0.0));
    }

    #[test]
    fn across_turns_with_the_text_matrix() {
        let run = run(b"2 0 0 2 0 0 cm BT /F1 1 Tf 0 26 -26 0 100 700 Tm (A) Tj ET");
        assert_displacement_close(run.across(), (0.0, 52.0));
    }

    #[test]
    fn across_is_scaled_by_the_horizontal_scaling() {
        // The text rendering matrix scales glyphs by `Tfs × Th` across (ISO 32000-2, 9.4.4).
        let run = run(b"BT /F1 10 Tf 50 Tz 3 Ts (A) Tj ET");
        assert_displacement_close(run.across(), (5.0, 0.0));
    }

    #[test]
    fn skewed_text_has_up_and_across_out_of_square() {
        // An italic-like skew: up leans right, across stays on the baseline.
        let run = run(b"BT /F1 1 Tf 26 0 13 26 100 700 Tm (A) Tj ET");
        assert_displacement_close(run.up(), (13.0, 26.0));
        assert_displacement_close(run.across(), (26.0, 0.0));
    }
}

#[cfg(test)]
mod character_tests {
    use super::tests::characters;
    use super::*;
    use crate::content::font::tests::fonts;

    /// `F1` is Helvetica from code 65 to 66 with `/Widths`: `A` and `B` are 667. Its codes
    /// decode through `StandardEncoding`.
    static FONTS: std::sync::LazyLock<Fonts> = std::sync::LazyLock::new(|| {
        fonts(&[(
            "F1",
            b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 65/LastChar 66/Widths[667 667]>>",
        )])
    });

    /// Every run of a content stream, selecting from [`FONTS`].
    fn runs(input: &[u8]) -> Vec<Run> {
        let mut objects = TextObjects::new(super::tests::operators(input).into_iter(), &FONTS);
        let mut runs = Vec::new();
        while let Some(stream) = objects.next_object().unwrap() {
            runs.extend(stream);
        }
        runs
    }

    /// The single run of a content stream.
    fn run(input: &[u8]) -> Run {
        let runs = runs(input);
        assert_eq!(runs.len(), 1, "{runs:?}");
        runs.into_iter().next().unwrap()
    }

    fn assert_close(Point { x, y, .. }: Point<DefaultUser>, (ex, ey): (f32, f32)) {
        assert!(
            (x - ex).abs() < 1e-4 && (y - ey).abs() < 1e-4,
            "expected ({ex}, {ey}), got ({x}, {y})"
        );
    }

    #[test]
    fn each_code_is_a_character_from_its_start_to_its_end() {
        // 667/1000 · 12 = 8.004 per glyph.
        let run = run(b"/F1 12 Tf BT 72 700 Td (AB) Tj ET");

        let [a, b] = characters(&run)[..] else {
            panic!("expected two characters, got {:?}", run.characters());
        };
        assert_eq!(
            (a.code(), b.code()),
            (Code::one_byte(65), Code::one_byte(66))
        );
        assert_close(a.start(), (72.0, 700.0));
        assert_close(a.end(), (80.004, 700.0));
        assert_eq!(a.end(), b.start());
        assert_close(b.end(), (88.008, 700.0));
        assert_eq!((a.text(), b.text()), (Some("A"), Some("B")));
        assert_eq!(run.text(), "AB");
        assert_eq!(run.start(), a.start());
        assert_eq!(run.end(), b.end());
    }

    #[test]
    fn character_end_includes_the_character_spacing() {
        // 8.004 + 1 per glyph.
        let run = run(b"/F1 12 Tf BT 72 700 Td 1 Tc (AB) Tj ET");
        assert_close(characters(&run)[0].end(), (81.004, 700.0));
        assert_close(characters(&run)[1].start(), (81.004, 700.0));
        assert_close(characters(&run)[1].end(), (90.008, 700.0));
    }

    #[test]
    fn a_code_with_no_text_is_a_replacement_character() {
        // `StandardEncoding` leaves 0xFE, 0xFF and 0x00 undefined.
        let run = run(b"/F1 12 Tf BT <FEFF0041> Tj ET");
        assert_eq!(run.characters().len(), 4);
        assert_eq!(characters(&run)[0].text(), None);
        assert_eq!(characters(&run)[3].text(), Some("A"));
        assert_eq!(run.text(), "\u{FFFD}\u{FFFD}\u{FFFD}A");
    }

    #[test]
    fn into_text_is_the_shown_text() {
        let run = run(b"/F1 12 Tf BT <FE4142> Tj ET");
        let text = run.text().to_owned();
        assert_eq!(run.into_text(), text);
        assert_eq!(text, "\u{FFFD}AB");
    }

    #[test]
    fn showing_with_no_font_selected_is_no_run() {
        let mut parameters = TextStateParameters::default();
        let mut text_object = TextObject::begin(
            TextObjectState::begin(),
            Matrix::coincident(),
            &mut parameters,
            &FONTS,
        );
        assert_eq!(text_object.show(&PDFString::from("AB")), None);
        assert_eq!(text_object.matrix(), Matrix::coincident());
    }

    #[test]
    fn tj_offset_moves_the_next_run_first_character() {
        // `A` ends at 8.004; the offset adds 500/1000 · 12 = 6.
        let runs = runs(b"/F1 12 Tf BT [(A) -500 (B)] TJ ET");
        assert_close(characters(&runs[1])[0].start(), (14.004, 0.0));
        assert_close(characters(&runs[1])[0].end(), (22.008, 0.0));
    }

    #[test]
    fn character_starts_carry_the_rise() {
        let run = run(b"/F1 12 Tf BT 5 Ts (AB) Tj ET");
        assert_close(characters(&run)[0].start(), (0.0, 5.0));
        assert_close(characters(&run)[1].start(), (8.004, 5.0));
        assert_close(characters(&run)[1].end(), (16.008, 5.0));
    }

    #[test]
    fn character_positions_are_in_default_user_space() {
        let run = run(b"q 2 0 0 2 0 0 cm /F1 12 Tf BT 10 20 Td (AB) Tj ET Q");
        assert_close(characters(&run)[0].start(), (20.0, 40.0));
        assert_close(characters(&run)[0].end(), (36.008, 40.0));
        assert_close(characters(&run)[1].end(), (52.016, 40.0));
    }

    #[test]
    fn each_glyph_starts_where_the_previous_ended() {
        let run = run(b"q 0.5 0.25 -0.25 0.5 7 11 cm /F1 12 Tf BT 3 Ts 10 20 Td (ABA) Tj ET Q");
        let [a, b, c] = characters(&run)[..] else {
            panic!("expected three characters, got {:?}", run.characters());
        };
        // Exact equality: both ends of a boundary are the same point, not two close ones.
        assert_eq!(b.start(), a.end());
        assert_eq!(c.start(), b.end());
        assert_eq!(run.start(), a.start());
        assert_eq!(run.end(), c.end());
    }

    /// `F1` is Helvetica with a `/ToUnicode` mapping `f` to the two characters `fi`, `e` to
    /// the two-byte UTF-8 `é` and `x` to U+FFFD itself. Other codes go through
    /// `StandardEncoding`, which leaves 0xFE undefined.
    static TO_UNICODE: std::sync::LazyLock<Fonts> = std::sync::LazyLock::new(|| {
        let font = crate::content::font::tests::font_with_stream(
            b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/ToUnicode 9 0 R>>",
            b"begincmap\n1 begincodespacerange <00> <FF> endcodespacerange\n\
              3 beginbfchar <66> <00660069> <65> <00E9> <78> <FFFD> endbfchar\nendcmap",
        );
        [(Name::from("F1"), crate::content::font::tests::id(1), font)]
            .into_iter()
            .collect()
    });

    /// The single run of a content stream, selecting from [`TO_UNICODE`].
    fn mapped(input: &[u8]) -> Run {
        let mut objects = TextObjects::new(super::tests::operators(input).into_iter(), &TO_UNICODE);
        let mut runs = Vec::new();
        while let Some(stream) = objects.next_object().unwrap() {
            runs.extend(stream);
        }
        assert_eq!(runs.len(), 1, "{runs:?}");
        runs.into_iter().next().unwrap()
    }

    fn texts(run: &Run) -> Vec<Option<&str>> {
        run.characters().map(|character| character.text()).collect()
    }

    #[test]
    fn a_ligature_gives_its_whole_text_and_the_next_starts_after_it() {
        let run = mapped(b"/F1 12 Tf BT (AfA) Tj ET");
        assert_eq!(texts(&run), [Some("A"), Some("fi"), Some("A")]);
        assert_eq!(run.text(), "AfiA");
    }

    #[test]
    fn a_multi_byte_character_slices_on_its_boundary() {
        let run = mapped(b"/F1 12 Tf BT (eAe) Tj ET");
        assert_eq!(texts(&run), [Some("é"), Some("A"), Some("é")]);
        assert_eq!(run.text(), "éAé");
    }

    #[test]
    fn a_code_without_text_leaves_its_neighbours_alone() {
        let run = mapped(b"/F1 12 Tf BT <65FE66> Tj ET");
        assert_eq!(texts(&run), [Some("é"), None, Some("fi")]);
        assert_eq!(run.text(), "é\u{FFFD}fi");
    }

    #[test]
    fn a_code_mapped_to_the_replacement_character_has_text() {
        let run = mapped(b"/F1 12 Tf BT <78FE> Tj ET");
        assert_eq!(texts(&run), [Some("\u{FFFD}"), None]);
        assert_eq!(run.text(), "\u{FFFD}\u{FFFD}");
    }

    #[test]
    fn runs_from_the_same_content_are_equal() {
        let content = b"/F1 12 Tf BT 72 700 Td <65FE66417878> Tj ET";
        assert_eq!(mapped(content), mapped(content));
        assert_eq!(characters(&mapped(content)), characters(&mapped(content)));
        assert_ne!(
            mapped(content),
            mapped(b"/F1 12 Tf BT 72 700 Td <65FE66417879> Tj ET")
        );
    }
}

#[cfg(test)]
mod vertical_tests {
    use super::tests::characters;
    use super::*;
    use crate::content::font::tests::{composite_f3, id};

    /// `F3` is `/F3` of `composite.pdf`: `Identity-V`, `X` (CID 1) advancing by `-500` and
    /// `Y` (CID 2) by the default `/DW2` `-1000`.
    static FONTS: std::sync::LazyLock<Fonts> = std::sync::LazyLock::new(|| {
        [(Name::from("F3"), id(1), composite_f3())]
            .into_iter()
            .collect()
    });

    /// Every run of a content stream, selecting from [`FONTS`].
    fn runs(input: &[u8]) -> Vec<Run> {
        let mut objects = TextObjects::new(super::tests::operators(input).into_iter(), &FONTS);
        let mut runs = Vec::new();
        while let Some(stream) = objects.next_object().unwrap() {
            runs.extend(stream);
        }
        runs
    }

    /// The single run of a content stream.
    fn run(input: &[u8]) -> Run {
        let runs = runs(input);
        assert_eq!(runs.len(), 1, "{runs:?}");
        runs.into_iter().next().unwrap()
    }

    fn assert_close(Point { x, y, .. }: Point<DefaultUser>, (ex, ey): (f32, f32)) {
        assert!(
            (x - ex).abs() < 1e-4 && (y - ey).abs() < 1e-4,
            "expected ({ex}, {ey}), got ({x}, {y})"
        );
    }

    #[test]
    fn vertical_glyphs_advance_down_by_their_w1() {
        // `X`: -500/1000 · 12 = -6; `Y`: -1000/1000 · 12 = -12.
        let run = run(b"BT /F3 12 Tf 300 700 Td <00010002> Tj ET");
        assert_eq!(run.text(), "XY");
        let [x, y] = characters(&run)[..] else {
            panic!("expected two characters, got {:?}", run.characters());
        };
        assert_eq!(x.text(), Some("X"));
        assert_close(x.start(), (300.0, 700.0));
        assert_close(x.end(), (300.0, 694.0));
        assert_eq!(y.text(), Some("Y"));
        assert_close(y.start(), (300.0, 694.0));
        assert_close(y.end(), (300.0, 682.0));
        assert_close(run.start(), (300.0, 700.0));
        assert_close(run.end(), (300.0, 682.0));
    }

    #[test]
    fn character_spacing_moves_vertical_glyphs_up() {
        // Each `Y`: -12 + 1 = -11.
        let run = run(b"BT /F3 12 Tf 1 Tc 300 600 Td <00020002> Tj ET");
        assert_close(run.start(), (300.0, 600.0));
        assert_close(run.end(), (300.0, 578.0));
    }

    #[test]
    fn horizontal_scaling_leaves_vertical_runs_alone() {
        let runs = runs(
            b"BT /F3 12 Tf 50 Tz 300 700 Td <00010002> Tj ET \
              BT /F3 12 Tf 1 Tc 300 600 Td <00020002> Tj ET",
        );
        assert_close(runs[0].end(), (300.0, 682.0));
        assert_close(runs[1].end(), (300.0, 578.0));
    }

    #[test]
    fn tj_offset_moves_along_y() {
        // `X` ends at 694; a positive offset moves down (ISO 32000-2, Table 107):
        // 500/1000 · 12 = 6, unscaled by `Tz`.
        let down = runs(b"BT /F3 12 Tf 50 Tz 300 700 Td [<0001> 500 <0002>] TJ ET");
        assert_close(down[0].end(), (300.0, 694.0));
        assert_close(down[1].start(), (300.0, 688.0));
        // And a negative one up: back to 700.
        let up = runs(b"BT /F3 12 Tf 300 700 Td [<0001> -500 <0002>] TJ ET");
        assert_close(up[1].start(), (300.0, 700.0));
    }
}
