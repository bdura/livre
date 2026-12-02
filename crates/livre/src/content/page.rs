use super::{
    operators::Operators,
    state::{TextObjectStream, TextObjects},
    Fonts,
};
use crate::Error;

/// What a page needs to give its text: its decoded content and its fonts, both owned.
///
/// Built by [`Page::text`](crate::structure::Page::text). It does no parsing of its own:
/// [`text_objects`](Self::text_objects) and [`operators`](Self::operators) each start a new
/// pass over the content.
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
///     while let Some(text_object) = objects.next_object()? {
///         for run in text_object {
///             println!("({}, {}): {}", run.start().x, run.start().y, run.text());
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

    /// The content's text objects, from the top.
    pub fn text_objects(&self) -> PageTextObjects<'_> {
        PageTextObjects {
            objects: TextObjects::new(self.operators(), &self.fonts),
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
        match self.objects.advance() {
            Ok(Some(state)) => Ok(Some(self.objects.stream(state))),
            Ok(None) => {
                self.objects.ops_mut().finish()?;
                Ok(None)
            }
            Err(error) => {
                // An operator that failed to parse is the cause, not the text object it left open.
                self.objects.ops_mut().finish()?;
                Err(error.into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{
        font::tests::{fonts, HELVETICA},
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
}
