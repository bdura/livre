use std::iter::FusedIterator;

use super::{
    operators::Operators,
    state::{TextObjectState, TextObjectStream, TextObjects},
    Fonts, Run,
};
use crate::Error;

/// What a page needs to give its text: its decoded content and its fonts, both owned.
///
/// Built by [`Page::text`](crate::structure::Page::text). It does no parsing of its own:
/// [`runs`](Self::runs), [`text_objects`](Self::text_objects) and
/// [`operators`](Self::operators) each start a new pass over the content.
///
/// Every run of the page, in the order the content shows them:
///
/// ```
/// use livre::InMemoryDocument;
///
/// let bytes = std::fs::read("tests/resources/letter.pdf").unwrap();
/// let doc = InMemoryDocument::from_bytes(&bytes)?;
///
/// for page in doc.pages()? {
///     for run in page.text(&doc)?.runs() {
///         let run = run?;
///         println!("({}, {}): {}", run.start().x, run.start().y, run.text());
///     }
/// }
/// # Ok::<(), livre::Error>(())
/// ```
///
/// The same runs, text object by text object, for callers that read the text state in
/// force between runs through [`TextObjectStream::text_object`]:
///
/// ```
/// use livre::InMemoryDocument;
///
/// let bytes = std::fs::read("tests/resources/letter.pdf").unwrap();
/// let doc = InMemoryDocument::from_bytes(&bytes)?;
///
/// for page in doc.pages()? {
///     let text = page.text(&doc)?;
///     let mut objects = text.text_objects();
///
///     // One text object per `BT … ET`, one run per shown string.
///     while let Some(mut text_object) = objects.next_object()? {
///         while let Some(run) = text_object.next() {
///             let leading = text_object.text_object().parameters.leading.value;
///             println!("{}, leading {leading}", run.text());
///         }
///     }
/// }
/// # Ok::<(), livre::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct PageText {
    content: Vec<u8>,
    fonts: Fonts,
}

impl PageText {
    /// From a page's decoded content, as [`Page::build_content`] returns it, and the fonts
    /// its `Tf` operators select from, as [`Page::fonts`] returns them.
    ///
    /// [`Page::build_content`]: crate::structure::Page::build_content
    /// [`Page::fonts`]: crate::structure::Page::fonts
    pub fn new(content: Vec<u8>, fonts: Fonts) -> Self {
        Self { content, fonts }
    }

    /// The decoded content, every content stream of the page joined.
    pub fn content(&self) -> &[u8] {
        &self.content
    }

    /// The fonts the content selects from.
    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    /// The content's operators, from the top.
    pub fn operators(&self) -> Operators<'_> {
        Operators::new(&self.content)
    }

    /// The content's runs, from the top, across text objects. See [`PageRuns`].
    pub fn runs(&self) -> PageRuns<'_> {
        PageRuns {
            objects: TextObjects::new(self.operators(), &self.fonts),
            state: None,
            finished: false,
        }
    }

    /// The content's text objects, from the top.
    pub fn text_objects(&self) -> PageTextObjects<'_> {
        PageTextObjects {
            objects: TextObjects::new(self.operators(), &self.fonts),
        }
    }
}

/// Move `objects` to its next text object that shows text, mapping its errors to those of
/// [`PageTextObjects::next_object`].
fn advance(objects: &mut TextObjects<'_, Operators<'_>>) -> Result<Option<TextObjectState>, Error> {
    match objects.advance() {
        Ok(Some(state)) => Ok(Some(state)),
        Ok(None) => {
            objects.ops_mut().finish()?;
            Ok(None)
        }
        Err(error) => {
            // An operator that failed to parse is the cause, not the text object it left open.
            objects.ops_mut().finish()?;
            Err(error.into())
        }
    }
}

/// The text objects of a page, in order: a [`TextObjects`] over the page's own operators,
/// which also reports the operator that could not be parsed.
///
/// Not an [`Iterator`], since each item borrows it.
pub struct PageTextObjects<'a> {
    objects: TextObjects<'a, Operators<'a>>,
}

impl<'a> PageTextObjects<'a> {
    /// The next text object that shows text, or `None` at the end of the content. See
    /// [`TextObjects::next_object`], which this follows.
    ///
    /// # Errors
    ///
    /// - [`Error::Operators`] if the content stopped at an operator that cannot be parsed.
    ///   It is returned once every text object before that operator has been, and in place
    ///   of the [`IncompleteTextObject`](super::ContentError::IncompleteTextObject) it
    ///   causes when it cuts a text object short. The call after that is `Ok(None)`.
    /// - [`Error::Content`] for the errors of [`TextObjects::next_object`].
    pub fn next_object(
        &mut self,
    ) -> Result<Option<TextObjectStream<'_, 'a, Operators<'a>>>, Error> {
        Ok(advance(&mut self.objects)?.map(|state| self.objects.stream(state)))
    }
}

/// Every run of a page, in stream order across its text objects, from
/// [`PageText::runs`].
///
/// The runs are those of the loop over [`PageText::text_objects`], flattened. The text
/// state in force between runs is not exposed: use that loop to read it.
///
/// # Errors
///
/// Those of [`PageTextObjects::next_object`], with the same precedence: an operator that
/// cannot be parsed is reported in place of the incomplete text object it causes. An
/// error comes after every run before it and is the last item: the iterator is finished
/// after it, even where [`PageTextObjects`] could resume at a later text object.
pub struct PageRuns<'a> {
    objects: TextObjects<'a, Operators<'a>>,
    /// The state of the text object being read, between two calls. `None` before the first
    /// text object and once one has ended.
    state: Option<TextObjectState>,
    /// Set at the end of the content or after an error.
    finished: bool,
}

impl Iterator for PageRuns<'_> {
    type Item = Result<Run, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        while !self.finished {
            if let Some(state) = self.state.take() {
                // A stream borrows the walk, so one is rebuilt for every run and its state
                // taken back; its status stays open meanwhile.
                let mut stream = self.objects.stream(state);
                if let Some(run) = stream.next() {
                    self.state = Some(stream.into_state());
                    return Some(Ok(run));
                }
            }

            match advance(&mut self.objects) {
                Ok(Some(state)) => self.state = Some(state),
                Ok(None) => self.finished = true,
                Err(error) => {
                    self.finished = true;
                    return Some(Err(error));
                }
            }
        }

        None
    }
}

impl FusedIterator for PageRuns<'_> {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{
        font::tests::{fonts, HELVETICA, HELVETICA_STANDARD},
        ContentError, Run,
    };

    fn page_text(content: &[u8]) -> PageText {
        PageText::new(content.to_vec(), fonts(&[("F1", HELVETICA)]))
    }

    /// The text of every run, one `Vec` per text object, and the error that ended the walk.
    fn walk(text: &PageText) -> (Vec<Vec<String>>, Option<Error>) {
        let mut objects = text.text_objects();
        let mut out = Vec::new();
        loop {
            match objects.next_object() {
                Ok(Some(stream)) => out.push(stream.map(Run::into_text).collect()),
                Ok(None) => return (out, None),
                Err(error) => return (out, Some(error)),
            }
        }
    }

    #[test]
    fn text_objects_come_in_order() {
        let text = page_text(b"/F1 12 Tf BT (a) Tj (b) Tj ET % between\nBT (c) Tj ET\n");
        let (objects, error) = walk(&text);
        assert_eq!(objects, vec![vec!["a", "b"], vec!["c"]]);
        assert!(error.is_none(), "{error:?}");
    }

    #[test]
    fn each_call_starts_from_the_top() {
        let text = page_text(b"/F1 12 Tf BT (a) Tj ET");
        assert_eq!(walk(&text).0, walk(&text).0);
        assert_eq!(text.operators().count(), 4);
    }

    /// The text object ordinal of every run of `text`.
    fn ordinals(text: &PageText) -> Vec<u32> {
        let mut objects = text.text_objects();
        let mut ordinals = Vec::new();
        while let Some(stream) = objects.next_object().unwrap() {
            ordinals.extend(stream.map(|run| run.text_object()));
        }
        ordinals
    }

    #[test]
    fn text_object_ordinals_restart_for_another_page() {
        let first = page_text(b"/F1 12 Tf BT (a) Tj ET BT (b) Tj ET");
        let second = page_text(b"/F1 12 Tf BT (c) Tj ET BT (d) Tj ET");
        assert_eq!(ordinals(&first), [0, 1]);
        assert_eq!(ordinals(&second), [0, 1]);
    }

    #[test]
    fn unparsable_operator_between_text_objects_is_reported_after_them() {
        let content = b"/F1 12 Tf BT (a) Tj ET ) BT (b) Tj ET";
        let text = page_text(content);
        let (objects, error) = walk(&text);

        assert_eq!(objects, vec![vec!["a"]]);
        let Some(Error::Operators { offset, .. }) = error else {
            panic!("expected an operator error, got {error:?}");
        };
        assert_eq!(&content[offset..], b") BT (b) Tj ET");
    }

    #[test]
    fn unparsable_operator_inside_a_text_object_is_the_error_reported() {
        let content = b"/F1 12 Tf BT (a) Tj ) (b) Tj ET";
        let text = page_text(content);
        let mut objects = text.text_objects();

        let runs: Vec<_> = objects.next_object().unwrap().unwrap().collect();
        assert_eq!(runs.len(), 1);

        let Err(Error::Operators { offset, .. }) = objects.next_object() else {
            panic!("expected an operator error");
        };
        assert_eq!(&content[offset..], b") (b) Tj ET");
        assert!(objects.next_object().unwrap().is_none());
    }

    #[test]
    fn content_errors_pass_through() {
        let text = page_text(b"BT (a) Tj ET");
        let (objects, error) = walk(&text);
        assert!(objects.is_empty());
        assert!(matches!(
            error,
            Some(Error::Content(ContentError::NoFontSelected))
        ));
    }

    /// The text of every run `runs()` yields, and the error it ends on. Asserts that the
    /// iterator is finished after it.
    fn flat(text: &PageText) -> (Vec<String>, Option<Error>) {
        let mut runs = text.runs();
        let mut out = Vec::new();
        let error = loop {
            match runs.next() {
                Some(Ok(run)) => out.push(run.into_text()),
                Some(Err(error)) => break Some(error),
                None => break None,
            }
        };
        assert!(runs.next().is_none(), "an item after the end");
        assert!(runs.next().is_none(), "an item after the end");
        (out, error)
    }

    #[test]
    fn runs_of_two_text_objects_come_in_order() {
        let text = page_text(b"/F1 12 Tf BT (a) Tj (b) Tj ET BT (c) Tj ET");
        let runs: Vec<Run> = text.runs().collect::<Result<_, _>>().unwrap();

        let summary: Vec<_> = runs
            .iter()
            .map(|run| (run.text(), run.text_object()))
            .collect();
        assert_eq!(summary, [("a", 0), ("b", 0), ("c", 1)]);
    }

    /// The first line of `kerned.pdf`: one `TJ` array, its offsets between the strings.
    #[test]
    fn runs_split_a_tj_array_one_string_per_call() {
        let text = PageText::new(
            b"/F1 12 Tf BT 72 700 Td [(l) 3 (e) -2 (s) ( ) (p) 5 (at) -10 (es)] TJ ET".to_vec(),
            fonts(&[("F1", HELVETICA_STANDARD)]),
        );
        let expected = [
            ("l", 72.0),
            ("e", 74.628),
            ("s", 81.324),
            (" ", 87.324),
            ("p", 90.660),
            ("at", 97.272),
            ("es", 107.400),
        ];

        let mut runs = text.runs();
        for (text, x) in expected {
            let run = runs.next().unwrap().unwrap();
            assert_eq!(run.text(), text);
            assert!(
                (run.start().x - x).abs() < 1e-2 && (run.start().y - 700.0).abs() < 1e-2,
                "{text:?}: expected ({x}, 700), got {:?}",
                run.start()
            );
        }
        assert!(runs.next().is_none());
    }

    #[test]
    fn runs_stop_at_an_unparsable_operator() {
        let content = b"/F1 12 Tf BT (a) Tj ET BT (b) Tj ) (c) Tj ET BT (d) Tj ET";
        let (runs, error) = flat(&page_text(content));

        assert_eq!(runs, ["a", "b"]);
        let Some(Error::Operators { offset, .. }) = error else {
            panic!("expected an operator error, got {error:?}");
        };
        assert_eq!(&content[offset..], b") (c) Tj ET BT (d) Tj ET");
    }

    #[test]
    fn runs_stop_at_an_unknown_font() {
        let (runs, error) = flat(&page_text(
            b"/F1 12 Tf BT (a) Tj /F9 12 Tf (b) Tj ET BT (c) Tj ET",
        ));

        assert_eq!(runs, ["a"]);
        assert!(
            matches!(error, Some(Error::Content(ContentError::UnknownFont(_)))),
            "{error:?}"
        );
    }

    #[test]
    fn runs_stop_at_a_content_ending_before_et() {
        let (runs, error) = flat(&page_text(b"/F1 12 Tf BT (a) Tj ET BT (b) Tj (c) Tj"));

        assert_eq!(runs, ["a", "b", "c"]);
        assert!(
            matches!(
                error,
                Some(Error::Content(ContentError::IncompleteTextObject))
            ),
            "{error:?}"
        );
    }

    #[test]
    fn runs_keep_the_text_state_across_text_objects() {
        let text = page_text(b"BT /F1 12 Tf (a) Tj ET BT (b) Tj ET");
        let runs: Vec<Run> = text.runs().collect::<Result<_, _>>().unwrap();

        let summary: Vec<_> = runs
            .iter()
            .map(|run| (run.text(), run.font_size().0, run.text_object()))
            .collect();
        assert_eq!(summary, [("a", 12.0, 0), ("b", 12.0, 1)]);
    }

    #[test]
    fn runs_of_an_empty_content_are_none() {
        assert!(page_text(b"").runs().next().is_none());
    }
}
