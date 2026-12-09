use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use winnow::{
    error::{ContextError, ErrMode},
    BStr, ModalResult, Parser,
};

use crate::{
    content::{DefaultUser, Displayed, Font, FontId, Fonts, Matrix, PageText},
    extraction::{
        extract, Extract, FromRawDict, MaybeArray, Name, OptRef, RawDict, Rectangle, Reference,
        ReferenceId, Stream,
    },
    follow_refs::{build_via_extract, Build, Builder},
};

/// Page resources.
#[derive(Debug, PartialEq, Clone, FromRawDict)]
pub struct Resources {
    /// Font dictionary: the fonts the content streams select with `Tf`, by resource name.
    /// It may be written in place or as an indirect object. `None` when the resources have
    /// no `/Font` entry.
    pub font: Option<OptRef<FontMap>>,
}

/// A `/Font` resource dictionary, mapping resource names to font dictionaries.
pub type FontMap = HashMap<Name, Reference<Font>>;

build_via_extract!(Resources);

/// The clockwise rotation of a page when displayed or printed, from its `/Rotate` entry: a
/// multiple of 90 degrees (ISO 32000-2, 7.7.3.3, Table 31). Only 0, 90, 180 and 270 are
/// read; any other value is refused.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum RotationAngle {
    /// 0 degrees.
    #[default]
    Zero,
    /// 90 degrees.
    Quarter,
    /// 180 degrees.
    Half,
    /// 270 degrees.
    ThreeQuarters,
}

impl Extract<'_> for RotationAngle {
    fn extract(input: &mut &'_ BStr) -> ModalResult<Self> {
        extract
            .verify_map(|i: u16| match i {
                0 => Some(Self::Zero),
                90 => Some(Self::Quarter),
                180 => Some(Self::Half),
                270 => Some(Self::ThreeQuarters),
                _ => None,
            })
            .parse_next(input)
    }
}

build_via_extract!(RotationAngle);

/// Inheritable page properties. Each attribute shall be inherited as-is, without merging.
///
/// Due to their inheritable nature, every field is wrapped in an [`Option`], whether
/// they are optional or not in the final properties dictionary.
#[derive(Debug, PartialEq, Clone, FromRawDict)]
pub struct InheritablePageProperties {
    /// A dictionary containing any resources required by the page contents.
    pub resources: Option<OptRef<Resources>>,
    /// A rectangle expressed in default user space units, that shall define the boundaries
    /// of the physical medium on which the page shall be displayed or printed.
    pub media_box: Option<Rectangle>,
    /// A rectangle, expressed in default user space units, that shall define the visible
    /// region of default user space. When the page is displayed or printed, its contents
    /// shall be clipped (cropped) to this rectangle
    pub crop_box: Option<Rectangle>,
    /// The number of degrees by which the page shall be rotated clockwise
    /// when displayed or printed. The value shall be a multiple of 90.
    /// Default value: 0.
    pub rotate: Option<RotationAngle>,
}

impl InheritablePageProperties {
    /// Fill every property this node leaves unset from `parent_props`, the merged
    /// properties of its parent `/Pages` node: `/Resources`, `/MediaBox`, `/CropBox` and
    /// `/Rotate` are inheritable (ISO 32000-2, 7.7.3.4). Properties set here are kept.
    pub fn merge_with_parent(&mut self, parent_props: &InheritablePageProperties) {
        if let Some(resources) = &parent_props.resources {
            self.resources.get_or_insert_with(|| resources.clone());
        }
        if let Some(media_box) = parent_props.media_box {
            self.media_box.get_or_insert(media_box);
        }
        if let Some(crop_box) = parent_props.crop_box {
            self.crop_box.get_or_insert(crop_box);
        }
        if let Some(rotate) = parent_props.rotate {
            self.rotate.get_or_insert(rotate);
        }
    }
}

/// Intermediate page nodes, and the type of the `Pages` element in the document's
/// [`Catalog`](super::Catalog).
///
/// From the specification (ISO 32000-2, 7.7.3.1, NOTE):
///
/// > The simplest structure can consist of a single page tree node that references
/// > all of the document’s page objects directly. However, to optimise application performance,
/// > a PDF writer can construct trees of a particular form, known as balanced trees.
///
/// In Livre, the page tree is immediately transformed into a vector of [`Page`]s for simplicity.
/// Hence this type, along with other low-level types, are made public for reference only.
#[derive(Debug, FromRawDict, Clone, PartialEq)]
pub struct PageTreeNode {
    /// Properties that can be passed down to `Kids` pages.
    #[livre(flatten)]
    props: InheritablePageProperties,
    /// Array of indirect references other pages.
    #[livre(from = MaybeArray<Reference<PageElement>>)]
    kids: Vec<Reference<PageElement>>,
}

build_via_extract!(PageTreeNode);

impl PageTreeNode {
    /// Flatten the tree into its pages, in document order, depth first. Each kid gets the
    /// inheritable properties of its parent before it is used.
    ///
    /// The walk keeps its path on the heap rather than recursing: the depth of the tree is
    /// the input's choice, and a long chain of nested `/Pages` nodes would otherwise
    /// overflow the stack. The references on the current path are also kept in a set, so a
    /// loop back to one is caught at a cost that does not grow with the depth. A node shared
    /// by two siblings is not a loop, and is listed once per occurrence.
    ///
    /// # Errors
    ///
    /// Any error building a kid, or a `/Kids` entry pointing back at one of its ancestors.
    pub fn list_pages<B>(&self, builder: &B) -> ModalResult<Vec<Page>>
    where
        B: Builder,
    {
        /// A node on the current path, and the position of its next kid to visit. `id` is
        /// `None` for the root, which no reference led to.
        struct Frame<'a> {
            node: Cow<'a, PageTreeNode>,
            next: usize,
            id: Option<ReferenceId>,
        }

        let mut result = Vec::new();
        let mut path = HashSet::new();
        let mut stack = vec![Frame {
            node: Cow::Borrowed(self),
            next: 0,
            id: None,
        }];

        while let Some(frame) = stack.last_mut() {
            let Some(&kid) = frame.node.kids.get(frame.next) else {
                if let Some(id) = frame.id {
                    path.remove(&id);
                }
                stack.pop();
                continue;
            };
            frame.next += 1;

            let mut element = builder.build_reference(kid)?;
            element.merge_props(&frame.node.props);

            match element {
                PageElement::Page(p) => result.push(p),
                PageElement::Node(n) => {
                    if !path.insert(kid.id) {
                        return Err(ErrMode::Cut(ContextError::new()));
                    }
                    stack.push(Frame {
                        node: Cow::Owned(n),
                        next: 0,
                        id: Some(kid.id),
                    });
                }
            }
        }

        Ok(result)
    }
}

#[derive(Debug, FromRawDict, Clone, PartialEq)]
pub struct Page {
    #[livre(flatten)]
    pub inheritable_props: InheritablePageProperties,
    /// From the specification (ISO 32000-2, 7.7.3.3, Table 31):
    ///
    /// > A content stream (see 7.8.2, "Content streams") that shall describe the contents of
    /// > this page. If this entry is absent, the page shall be empty.
    /// >
    /// > The value shall be either a single stream or an array of streams. If the value is an
    /// > array, the effect shall be as if all of the streams in the array were concatenated
    /// > with at least one white-space character added between the streams’ data, in order,
    /// > to form a single stream. PDF writers can create image objects and other resources as
    /// > they occur, even though they interrupt the content stream. The division between
    /// > streams may occur only at the boundaries between lexical tokens (see 7.2, "Lexical
    /// > conventions") but shall be unrelated to the page’s logical content or organisation.
    /// > Applications that consume or produce PDF files need not preserve the existing
    /// > structure of the Contents array. PDF writers shall not create a Contents array
    /// > containing no elements.
    #[livre(default, from = MaybeArray<Reference<Stream<()>>>)]
    pub contents: Vec<Reference<Stream<()>>>,
    /// A positive number that shall give the size of default user space units, in multiples
    /// of 1 ⁄ 72 inch. The range of supported values shall be implementation-dependent.
    ///
    /// Default value: 1.0 (user space unit is 1 ⁄ 72 inch).
    #[livre(default = 1.0)]
    pub user_unit: f32,
}

impl Page {
    pub fn build_content<B>(&self, builder: &B) -> ModalResult<Vec<u8>>
    where
        B: Builder,
    {
        let mut content = Vec::new();

        for (i, &reference) in self.contents.iter().enumerate() {
            if i > 0 {
                content.push(b'\n');
            }
            let stream: Stream<()> = builder.build_reference(reference)?;
            content.extend_from_slice(&stream.content);
        }

        Ok(content)
    }

    /// The page's decoded content together with its fonts: what reading its text takes.
    /// See [`PageText`] for the loop over its text objects.
    ///
    /// # Errors
    ///
    /// [`Error::Parse`](crate::Error::Parse) for any error of
    /// [`build_content`](Self::build_content) or [`fonts`](Self::fonts).
    pub fn text<B>(&self, builder: &B) -> crate::Result<PageText>
    where
        B: Builder,
    {
        Ok(PageText::new(
            self.build_content(builder)?,
            self.fonts(builder)?,
        ))
    }

    /// The fonts the page's content streams can select, resolved through `builder`: every
    /// entry of the `/Font` map of the page's resources, inherited or its own. Empty if the
    /// page has no resources, or resources without `/Font`.
    ///
    /// Resolution is eager: font dictionaries are small, and the content layer then works
    /// on [`Fonts`] alone, without a document.
    ///
    /// # Errors
    ///
    /// Any error following the resources or a font reference, or parsing a font.
    pub fn fonts<B>(&self, builder: &B) -> ModalResult<Fonts>
    where
        B: Builder,
    {
        let Some(resources) = &self.inheritable_props.resources else {
            return Ok(Fonts::empty());
        };
        let resources = resolve(resources, builder)?;
        let Some(font) = &resources.font else {
            return Ok(Fonts::empty());
        };

        let map = resolve(font, builder)?;
        Fonts::try_build(
            map.iter()
                .map(|(name, &reference)| (name.clone(), FontId::from(reference.id), reference)),
            |reference| builder.build_reference(reference),
        )
    }

    /// How the page is displayed: its size and the matrix from [`DefaultUser`] space to
    /// [`Displayed`] space. This is what the PDF states about its display, from the page's
    /// `/MediaBox`, `/CropBox`, `/Rotate` and `/UserUnit`, inherited or its own; nothing is
    /// guessed.
    ///
    /// The displayed region is the `/CropBox` clipped to the `/MediaBox`, or the
    /// `/MediaBox` when there is no `/CropBox`. One tolerance: a `/CropBox` that does not
    /// meet the `/MediaBox`, or meets it on a line or a point, is ignored and the
    /// `/MediaBox` is displayed whole.
    ///
    /// A point outside that region, such as a run drawn off the crop box, maps outside
    /// `[0, width] × [0, height]`.
    ///
    /// `None` when the page has no `/MediaBox`.
    pub fn display(&self) -> Option<PageDisplay> {
        let props = &self.inheritable_props;
        let Rectangle {
            xmin: x0,
            ymin: y0,
            xmax: x1,
            ymax: y1,
        } = display_box(props.media_box?, props.crop_box);
        let u = self.user_unit;
        let (w, h) = ((x1 - x0) * u, (y1 - y0) * u);

        // `/Rotate` turns the page clockwise (ISO 32000-2, 7.7.3.3, Table 31).
        let (width, height, matrix) = match props.rotate.unwrap_or_default() {
            RotationAngle::Zero => (w, h, Matrix::new(u, 0.0, 0.0, -u, -x0 * u, y1 * u)),
            RotationAngle::Quarter => (h, w, Matrix::new(0.0, u, u, 0.0, -y0 * u, -x0 * u)),
            RotationAngle::Half => (w, h, Matrix::new(-u, 0.0, 0.0, u, x1 * u, -y0 * u)),
            RotationAngle::ThreeQuarters => (h, w, Matrix::new(0.0, -u, -u, 0.0, y1 * u, x1 * u)),
        };

        Some(PageDisplay {
            width,
            height,
            matrix,
        })
    }
}

/// How a page is displayed, from [`Page::display`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageDisplay {
    /// The displayed width, in units of 1/72 inch: after rotation and the user unit.
    pub width: f32,
    /// The displayed height, in units of 1/72 inch: after rotation and the user unit.
    pub height: f32,
    /// From default user space to the displayed page, origin top left and `y` down. The
    /// displayed region maps onto `[0, width] × [0, height]`.
    pub matrix: Matrix<DefaultUser, Displayed>,
}

/// The region of default user space a page displays: `crop_box` clipped to `media_box`,
/// both normalised first since a PDF may write a rectangle's corners in any order.
///
/// `media_box` when there is no `crop_box`, or when the clipped region has no area.
fn display_box(media_box: Rectangle, crop_box: Option<Rectangle>) -> Rectangle {
    let media_box = normalise(media_box);
    let Some(crop_box) = crop_box.map(normalise) else {
        return media_box;
    };

    let clipped = Rectangle {
        xmin: media_box.xmin.max(crop_box.xmin),
        ymin: media_box.ymin.max(crop_box.ymin),
        xmax: media_box.xmax.min(crop_box.xmax),
        ymax: media_box.ymax.min(crop_box.ymax),
    };

    if clipped.xmin < clipped.xmax && clipped.ymin < clipped.ymax {
        clipped
    } else {
        media_box
    }
}

/// `rectangle` with its corners ordered: `xmin ≤ xmax` and `ymin ≤ ymax`.
fn normalise(rectangle: Rectangle) -> Rectangle {
    let Rectangle {
        xmin,
        ymin,
        xmax,
        ymax,
    } = rectangle;
    Rectangle {
        xmin: xmin.min(xmax),
        ymin: ymin.min(ymax),
        xmax: xmin.max(xmax),
        ymax: ymin.max(ymax),
    }
}

/// The value `optref` holds, built through `builder` when it is a reference.
fn resolve<'a, T, B>(optref: &'a OptRef<T>, builder: &B) -> ModalResult<Cow<'a, T>>
where
    T: Build + Clone,
    B: Builder,
{
    match optref {
        OptRef::Direct(value) => Ok(Cow::Borrowed(value)),
        OptRef::Ref(reference) => builder.build_reference(*reference).map(Cow::Owned),
    }
}

/// Element from the page tree node.
#[allow(
    clippy::large_enum_variant,
    reason = "This enumeration is meant to be transient."
)]
#[derive(Debug, Clone, PartialEq)]
enum PageElement {
    Page(Page),
    Node(PageTreeNode),
}

impl PageElement {
    fn merge_props(&mut self, props: &InheritablePageProperties) {
        match self {
            Self::Page(page) => page.inheritable_props.merge_with_parent(props),
            Self::Node(node) => node.props.merge_with_parent(props),
        }
    }
}

impl FromRawDict<'_> for PageElement {
    fn from_raw_dict(dict: &mut RawDict<'_>) -> ModalResult<Self> {
        let Name(page_type) = dict
            .pop_and_extract(&"Type".into())
            .ok_or(ErrMode::Cut(ContextError::new()))??;

        let res = match page_type.as_slice() {
            b"Page" => Self::Page(Page::from_raw_dict(dict)?),
            b"Pages" => Self::Node(PageTreeNode::from_raw_dict(dict)?),
            _ => return Err(ErrMode::Cut(ContextError::new())),
        };

        Ok(res)
    }
}

build_via_extract!(PageElement);

#[cfg(test)]
mod tests {

    use indoc::indoc;
    use rstest::rstest;

    use crate::{
        content::{Code, GlyphWidth, Point},
        extraction::{Extract, ReferenceId},
    };

    use super::*;

    #[rstest]
    #[case(
        indoc! {b"
            <<
                /Type /Page
                /Parent 4 0 R
                /MediaBox [0 0 612 792]
                /Resources  <<
                    /Font <<
                        /F3 7 0 R
                        /F5 9 0 R
                        /F7 11 0 R 
                    >>
                >>
                /Contents 12 0 R
                /Annots [23 0 R
                24 0 R
                ]
            >>
        "},
        Rectangle::from((0.0, 0.0, 612., 792.))
    )]
    #[case(
        indoc! {b"
            <<
                /Type/Page
                /Parent 2 0 R
                /Resources<<
                    /XObject<<
                        /Image5 5 0 R
                        /Image18 18 0 R
                    >>
                    /ExtGState<<
                        /GS6 6 0 R
                        /GS9 9 0 R
                    >>
                    /Font<<
                        /F1 7 0 R
                        /F2 10 0 R
                        /F3 12 0 R
                        /F4 14 0 R
                        /F5 16 0 R
                        /F6 19 0 R
                        /F7 24 0 R
                        /F8 29 0 R
                        /F9 34 0 R
                    >>
                    /ProcSet[/PDF/Text/ImageB/ImageC/ImageI] 
                >>
                /MediaBox[ 0 0 595.32 841.92] 
                /Contents 4 0 R
                /Group<<
                    /Type/Group
                    /S/Transparency
                    /CS/DeviceRGB
                >>
                /Tabs/S
                /StructParents 0
            >>
        "},
        Rectangle::from((0.0, 0.0, 595.32, 841.92))
    )]
    #[case(
        indoc!{b"
            <<
                /Type/Page
                /Parent 2 0 R
                /Resources<<
                    /XObject<</Image5 5 0 R/Image18 18 0 R>>
                    /ExtGState<</GS6 6 0 R/GS9 9 0 R>>
                    /Font<</F1 7 0 R/F2 10 0 R/F3 12 0 R/F4 14 0 R/F5 16 0 R/F6 19 0 R/F7 24 0 R/F8 29 0 R/F9 34 0 R>>
                    /ProcSet[/PDF/Text/ImageB/ImageC/ImageI]
                >>
                /MediaBox[ 0 0 595.32 841.92] 
                /Contents 4 0 R
                /Group<</Type/Group/S/Transparency/CS/DeviceRGB>>
                /Tabs/S
                /StructParents 0
            >>
        "},
        Rectangle::from((0.0, 0.0, 595.32, 841.92))
    )]
    fn page(#[case] input: &[u8], #[case] expected: Rectangle) {
        let page = Page::extract(&mut input.as_ref()).unwrap();
        let InheritablePageProperties { media_box, .. } = page.inheritable_props;
        assert_eq!(media_box, Some(expected));
    }

    #[rstest]
    #[case(b"<</Rotate 0>>", Some(RotationAngle::Zero))]
    #[case(b"<</Rotate 90>>", Some(RotationAngle::Quarter))]
    #[case(b"<</Rotate 180>>", Some(RotationAngle::Half))]
    #[case(b"<</Rotate 270>>", Some(RotationAngle::ThreeQuarters))]
    #[case(b"<<>>", None)]
    fn rotate(#[case] input: &[u8], #[case] expected: Option<RotationAngle>) {
        let props = InheritablePageProperties::extract(&mut input.as_ref()).unwrap();
        assert_eq!(props.rotate, expected);
    }

    #[test]
    fn rotation_not_a_multiple_of_90_is_refused() {
        assert!(
            InheritablePageProperties::extract(&mut b"<</Rotate 45>>".as_slice().as_ref()).is_err()
        );
    }

    #[test]
    fn resources_without_font_have_no_fonts() {
        let resources = Resources::extract(&mut b"<</ProcSet[/PDF]>>".as_slice().as_ref()).unwrap();
        assert_eq!(resources.font, None);
    }

    #[test]
    fn resources_read_typed_font_references() {
        let resources =
            Resources::extract(&mut b"<</Font<</F1 7 0 R>>>>".as_slice().as_ref()).unwrap();
        let expected: Reference<Font> = (7, 0).into();
        assert_eq!(
            resources.font,
            Some(OptRef::Direct(HashMap::from([(
                Name::from("F1"),
                expected
            )])))
        );
    }

    #[test]
    fn resources_read_an_indirect_font_dictionary() {
        let resources = Resources::extract(&mut b"<</Font 5 0 R>>".as_slice().as_ref()).unwrap();
        assert_eq!(resources.font, Some(OptRef::Ref((5, 0).into())));
    }

    #[test]
    fn page_fonts_resolve_an_indirect_font_dictionary() {
        let objects: HashMap<ReferenceId, &BStr> = [
            (
                (5, 0).into(),
                b"5 0 obj\n<</F1 7 0 R>>\nendobj".as_slice().as_ref(),
            ),
            (
                (7, 0).into(),
                b"7 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 65/LastChar 65/Widths[667]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
        ]
        .into();
        let page = Page::extract(
            &mut b"<</Type/Page/Resources<</Font 5 0 R>>>>"
                .as_slice()
                .as_ref(),
        )
        .unwrap();

        let fonts = page.fonts(&objects).unwrap();

        let width = fonts.get(&"F1".into()).unwrap().width(Code::one_byte(65));
        assert_eq!(width, GlyphWidth(667.0));
    }

    #[test]
    fn page_fonts_resolve_every_reference() {
        let objects: HashMap<ReferenceId, &BStr> = [
            (
                (7, 0).into(),
                b"7 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 65/LastChar 65/Widths[667]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (9, 0).into(),
                b"9 0 obj\n<</Type/Font/Subtype/TrueType/BaseFont/Arial/FirstChar 65/LastChar 65/Widths[722]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
        ]
        .into();
        let page = Page::extract(
            &mut b"<</Type/Page/Resources<</Font<</F1 7 0 R/F2 9 0 R>>>>>>"
                .as_slice()
                .as_ref(),
        )
        .unwrap();

        let fonts = page.fonts(&objects).unwrap();

        let width = |name: &str| fonts.get(&name.into()).unwrap().width(Code::one_byte(65));
        assert_eq!(width("F1"), GlyphWidth(667.0));
        assert_eq!(width("F2"), GlyphWidth(722.0));
    }

    /// Objects 7 and 9 hold the same font dictionary.
    fn twin_fonts() -> HashMap<ReferenceId, &'static BStr> {
        [
            (
                (7, 0).into(),
                b"7 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 65/LastChar 65/Widths[667]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (9, 0).into(),
                b"9 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 65/LastChar 65/Widths[667]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
        ]
        .into()
    }

    #[test]
    fn pages_naming_one_font_object_give_one_font_id() {
        let objects = twin_fonts();
        let first = Page::extract(
            &mut b"<</Type/Page/Resources<</Font<</F1 7 0 R>>>>>>"
                .as_slice()
                .as_ref(),
        )
        .unwrap();
        let second = Page::extract(
            &mut b"<</Type/Page/Resources<</Font<</TT3 7 0 R>>>>>>"
                .as_slice()
                .as_ref(),
        )
        .unwrap();

        let first = first.fonts(&objects).unwrap().id(&"F1".into()).unwrap();
        let second = second.fonts(&objects).unwrap().id(&"TT3".into()).unwrap();

        assert_eq!(first, second);
    }

    #[test]
    fn identical_dictionaries_in_two_objects_give_two_font_ids() {
        let objects = twin_fonts();
        let page = Page::extract(
            &mut b"<</Type/Page/Resources<</Font<</F1 7 0 R/F2 9 0 R>>>>>>"
                .as_slice()
                .as_ref(),
        )
        .unwrap();

        let fonts = page.fonts(&objects).unwrap();

        assert_eq!(fonts.get(&"F1".into()), fonts.get(&"F2".into()));
        assert_ne!(fonts.id(&"F1".into()), fonts.id(&"F2".into()));
    }

    #[test]
    fn page_fonts_share_the_id_of_a_reference_under_two_names() {
        let objects = twin_fonts();
        let page = Page::extract(
            &mut b"<</Type/Page/Resources<</Font<</F2 7 0 R/F1 7 0 R>>>>>>"
                .as_slice()
                .as_ref(),
        )
        .unwrap();

        let fonts = page.fonts(&objects).unwrap();

        let id = fonts.id(&"F1".into()).unwrap();
        assert_eq!(fonts.id(&"F2".into()), Some(id));
        assert_eq!(fonts.names(id), [&Name::from("F1"), &Name::from("F2")]);
    }

    #[test]
    fn content_streams_are_separated_by_whitespace() {
        let objects: HashMap<ReferenceId, &BStr> = [
            (
                (4, 0).into(),
                b"4 0 obj\n<</Length 22>>\nstream\nBT /F1 12 Tf (a) Tj ET\nendstream\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (5, 0).into(),
                b"5 0 obj\n<</Length 12>>\nstream\nBT (b) Tj ET\nendstream\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
        ]
        .into();
        let page = Page::extract(&mut b"<</Type/Page/Contents[4 0 R 5 0 R]>>".as_slice().as_ref())
            .unwrap();

        let content = page.build_content(&objects).unwrap();

        assert_eq!(content, b"BT /F1 12 Tf (a) Tj ET\nBT (b) Tj ET");
    }

    #[test]
    fn page_tree_cycle_is_an_error() {
        let objects: HashMap<ReferenceId, &BStr> = [(
            (2, 0).into(),
            b"2 0 obj\n<</Type/Pages/Kids[2 0 R]>>\nendobj"
                .as_slice()
                .as_ref(),
        )]
        .into();
        let root = PageTreeNode::extract(&mut b"<</Kids[2 0 R]>>".as_slice().as_ref()).unwrap();

        assert!(root.list_pages(&objects).is_err());
    }

    #[test]
    fn page_tree_lists_a_node_shared_by_siblings_twice() {
        let objects: HashMap<ReferenceId, &BStr> = [
            (
                (2, 0).into(),
                b"2 0 obj\n<</Type/Pages/Kids[3 0 R]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (3, 0).into(),
                b"3 0 obj\n<</Type/Page>>\nendobj".as_slice().as_ref(),
            ),
        ]
        .into();
        let root =
            PageTreeNode::extract(&mut b"<</Kids[2 0 R 2 0 R]>>".as_slice().as_ref()).unwrap();

        assert_eq!(root.list_pages(&objects).unwrap().len(), 2);
    }

    #[test]
    fn page_tree_lists_pages_depth_first_in_document_order() {
        let objects: HashMap<ReferenceId, &BStr> = [
            (
                (2, 0).into(),
                b"2 0 obj\n<</Type/Pages/Kids[3 0 R 4 0 R]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (3, 0).into(),
                b"3 0 obj\n<</Type/Page/UserUnit 1>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (4, 0).into(),
                b"4 0 obj\n<</Type/Page/UserUnit 2>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (5, 0).into(),
                b"5 0 obj\n<</Type/Page/UserUnit 3>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
        ]
        .into();
        let root =
            PageTreeNode::extract(&mut b"<</Kids[2 0 R 5 0 R]>>".as_slice().as_ref()).unwrap();

        let units: Vec<f32> = root
            .list_pages(&objects)
            .unwrap()
            .iter()
            .map(|page| page.user_unit)
            .collect();

        assert_eq!(units, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn page_tree_properties_reach_the_bottom_and_the_nearest_wins() {
        let objects: HashMap<ReferenceId, &BStr> = [
            (
                (2, 0).into(),
                b"2 0 obj\n<</Type/Pages/MediaBox[0 0 20 20]/Kids[3 0 R]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (3, 0).into(),
                b"3 0 obj\n<</Type/Pages/Kids[4 0 R]>>\nendobj"
                    .as_slice()
                    .as_ref(),
            ),
            (
                (4, 0).into(),
                b"4 0 obj\n<</Type/Page>>\nendobj".as_slice().as_ref(),
            ),
        ]
        .into();
        let root = PageTreeNode::extract(
            &mut b"<</Rotate 90/MediaBox[0 0 10 10]/Kids[2 0 R]>>"
                .as_slice()
                .as_ref(),
        )
        .unwrap();

        let pages = root.list_pages(&objects).unwrap();

        let [page] = pages.as_slice() else {
            panic!("expected one page, got {}", pages.len());
        };
        assert_eq!(page.inheritable_props.rotate, Some(RotationAngle::Quarter));
        assert_eq!(
            page.inheritable_props.media_box,
            Some(Rectangle::from((0.0, 0.0, 20.0, 20.0)))
        );
    }

    const CHAIN_DEPTH: usize = 100_000;

    /// `/Pages` nodes 1 to [`CHAIN_DEPTH`], each the only kid of the previous one. The last
    /// one's only kid is `bottom`.
    fn chain(bottom: &str) -> Vec<Vec<u8>> {
        (1..=CHAIN_DEPTH)
            .map(|i| {
                let kid = if i == CHAIN_DEPTH {
                    bottom.to_string()
                } else {
                    format!("{} 0 R", i + 1)
                };
                format!("{i} 0 obj\n<</Type/Pages/Kids[{kid}]>>\nendobj").into_bytes()
            })
            .collect()
    }

    fn chain_objects(chain: &[Vec<u8>]) -> HashMap<ReferenceId, &BStr> {
        chain
            .iter()
            .enumerate()
            .map(|(i, object)| ((i + 1, 0).into(), object.as_slice().as_ref()))
            .collect()
    }

    #[test]
    fn page_tree_lists_the_page_at_the_bottom_of_a_deep_chain() {
        let page = format!("{} 0 obj\n<</Type/Page>>\nendobj", CHAIN_DEPTH + 1).into_bytes();
        let chain = chain(&format!("{} 0 R", CHAIN_DEPTH + 1));
        let mut objects = chain_objects(&chain);
        objects.insert((CHAIN_DEPTH + 1, 0).into(), page.as_slice().as_ref());
        let root = PageTreeNode::extract(&mut b"<</Kids[1 0 R]>>".as_slice().as_ref()).unwrap();

        assert_eq!(root.list_pages(&objects).unwrap().len(), 1);
    }

    #[test]
    fn page_tree_deep_chain_closed_into_a_loop_is_an_error() {
        let chain = chain("1 0 R");
        let objects = chain_objects(&chain);
        let root = PageTreeNode::extract(&mut b"<</Kids[1 0 R]>>".as_slice().as_ref()).unwrap();

        assert!(root.list_pages(&objects).is_err());
    }

    #[test]
    fn page_without_resources_has_no_fonts() {
        let page = Page::extract(&mut b"<</Type/Page>>".as_slice().as_ref()).unwrap();
        assert_eq!(page.fonts(&()).unwrap(), Fonts::empty());
    }

    #[test]
    fn page_inherits_the_resources_of_its_parent() {
        let parent = InheritablePageProperties::extract(
            &mut b"<</Resources<</Font<</F1 7 0 R>>>>>>".as_slice().as_ref(),
        )
        .unwrap();
        let mut page = Page::extract(&mut b"<</Type/Page>>".as_slice().as_ref()).unwrap();

        page.inheritable_props.merge_with_parent(&parent);

        assert_eq!(page.inheritable_props.resources, parent.resources);
    }

    fn page_from(input: &[u8]) -> Page {
        Page::extract(&mut input.as_ref()).unwrap()
    }

    #[rstest]
    #[case::no_crop_box(b"<</MediaBox[10 20 310 420]>>", (10.0, 20.0, 310.0, 420.0))]
    #[case::crop_box_inside(
        b"<</MediaBox[0 0 612 792]/CropBox[10 20 310 420]>>",
        (10.0, 20.0, 310.0, 420.0)
    )]
    #[case::crop_box_larger(
        b"<</MediaBox[10 20 310 420]/CropBox[0 0 612 792]>>",
        (10.0, 20.0, 310.0, 420.0)
    )]
    #[case::crop_box_overlapping(
        b"<</MediaBox[10 20 310 420]/CropBox[100 0 612 300]>>",
        (100.0, 20.0, 310.0, 300.0)
    )]
    #[case::crop_box_corners_swapped(
        b"<</MediaBox[0 0 612 792]/CropBox[310 420 10 20]>>",
        (10.0, 20.0, 310.0, 420.0)
    )]
    #[case::media_box_corners_swapped(
        b"<</MediaBox[310 420 10 20]>>",
        (10.0, 20.0, 310.0, 420.0)
    )]
    #[case::crop_box_apart(
        b"<</MediaBox[10 20 310 420]/CropBox[400 500 600 700]>>",
        (10.0, 20.0, 310.0, 420.0)
    )]
    #[case::crop_box_touching_on_an_edge(
        b"<</MediaBox[10 20 310 420]/CropBox[310 20 400 420]>>",
        (10.0, 20.0, 310.0, 420.0)
    )]
    fn display_box_rule(#[case] input: &[u8], #[case] expected: (f32, f32, f32, f32)) {
        let props = page_from(input).inheritable_props;
        let media_box = props.media_box.unwrap();

        assert_eq!(
            display_box(media_box, props.crop_box),
            Rectangle::from(expected)
        );
    }

    #[test]
    fn a_page_without_media_box_has_no_display() {
        let page = page_from(b"<</Type/Page/CropBox[10 20 310 420]>>");
        assert_eq!(page.display(), None);
    }

    #[test]
    fn display_reads_an_inherited_media_box() {
        let parent = InheritablePageProperties::extract(
            &mut b"<</MediaBox[10 20 310 420]>>".as_slice().as_ref(),
        )
        .unwrap();
        let mut page = page_from(b"<</Type/Page>>");
        page.inheritable_props.merge_with_parent(&parent);

        let display = page.display().unwrap();
        assert_eq!((display.width, display.height), (300.0, 400.0));
    }

    /// The corners of the box `[10 20 310 420]`, then the point one unit above its bottom
    /// left corner.
    const PROBES: [(f32, f32); 5] = [
        (10.0, 20.0),
        (310.0, 20.0),
        (10.0, 420.0),
        (310.0, 420.0),
        (10.0, 21.0),
    ];

    /// Display `[10 20 310 420]`, cropped from a larger media box, rotated by `rotate`.
    #[rstest]
    #[case::rotate_0(
        b"<</MediaBox[0 0 612 792]/CropBox[10 20 310 420]/Rotate 0>>",
        (300.0, 400.0),
        // Bottom left, bottom right, top left, top right; one unit up is one unit up.
        [(0.0, 400.0), (300.0, 400.0), (0.0, 0.0), (300.0, 0.0), (0.0, 399.0)]
    )]
    #[case::rotate_90(
        b"<</MediaBox[0 0 612 792]/CropBox[10 20 310 420]/Rotate 90>>",
        (400.0, 300.0),
        // Turned clockwise: the bottom left goes to the top left, up goes right.
        [(0.0, 0.0), (0.0, 300.0), (400.0, 0.0), (400.0, 300.0), (1.0, 0.0)]
    )]
    #[case::rotate_180(
        b"<</MediaBox[0 0 612 792]/CropBox[10 20 310 420]/Rotate 180>>",
        (300.0, 400.0),
        // Upside down: the bottom left goes to the top right, up goes down.
        [(300.0, 0.0), (0.0, 0.0), (300.0, 400.0), (0.0, 400.0), (300.0, 1.0)]
    )]
    #[case::rotate_270(
        b"<</MediaBox[0 0 612 792]/CropBox[10 20 310 420]/Rotate 270>>",
        (400.0, 300.0),
        // Turned counterclockwise: the bottom left goes to the bottom right, up goes left.
        [(400.0, 300.0), (400.0, 0.0), (0.0, 300.0), (0.0, 0.0), (399.0, 300.0)]
    )]
    #[case::no_rotate(
        b"<</MediaBox[0 0 612 792]/CropBox[10 20 310 420]>>",
        (300.0, 400.0),
        [(0.0, 400.0), (300.0, 400.0), (0.0, 0.0), (300.0, 0.0), (0.0, 399.0)]
    )]
    #[case::user_unit_2_rotate_0(
        b"<</MediaBox[0 0 612 792]/CropBox[10 20 310 420]/UserUnit 2>>",
        (600.0, 800.0),
        [(0.0, 800.0), (600.0, 800.0), (0.0, 0.0), (600.0, 0.0), (0.0, 798.0)]
    )]
    #[case::user_unit_2_rotate_90(
        b"<</MediaBox[0 0 612 792]/CropBox[10 20 310 420]/Rotate 90/UserUnit 2>>",
        (800.0, 600.0),
        [(0.0, 0.0), (0.0, 600.0), (800.0, 0.0), (800.0, 600.0), (2.0, 0.0)]
    )]
    fn display(#[case] input: &[u8], #[case] size: (f32, f32), #[case] expected: [(f32, f32); 5]) {
        let display = page_from(input).display().unwrap();

        assert_eq!((display.width, display.height), size);
        let mapped = PROBES.map(|(x, y)| {
            let Point { x, y, .. } = display.matrix.apply(Point::new(x, y));
            (x, y)
        });
        assert_eq!(mapped, expected);
    }
}
