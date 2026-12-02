use enum_dispatch::enum_dispatch;

use crate::{
    content::{
        error::{ContentError, Result},
        state::{FontSize, Length, RenderingMode, SelectedFont, Text, TextStateParameters},
        Fonts,
    },
    extraction::{Extract, Name},
};

use super::TextStateOperation;

#[derive(Debug, Clone, PartialEq)]
#[enum_dispatch(TextStateOperation)]
pub enum TextStateOperator {
    SetCharacterSpacing(SetCharacterSpacing),
    SetWordSpacing(SetWordSpacing),
    SetHorizontalScaling(SetHorizontalScaling),
    SetTextLeading(SetTextLeading),
    SetFontAndFontSize(SetFontAndFontSize),
    SetTextRenderingMode(SetTextRenderingMode),
    SetTextRise(SetTextRise),
}

/// `Tc` operator.
/// Set the caracter spacing, $T_c$, to a number expressed in unscaled text space units.
///
/// ```raw
/// -0.024 Tc
/// 0.03 Tc
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Extract)]
pub struct SetCharacterSpacing(pub(crate) Length<Text>);

impl TextStateOperation for SetCharacterSpacing {
    fn apply<'f>(self, parameters: &mut TextStateParameters<'f>, _: &'f Fonts) -> Result<()> {
        parameters.character_spacing = self.0;
        Ok(())
    }
}

/// `Tw` operator.
/// Unscaled text space units.
#[derive(Debug, Clone, Copy, PartialEq, Extract)]
pub struct SetWordSpacing(pub(crate) Length<Text>);

impl TextStateOperation for SetWordSpacing {
    fn apply<'f>(self, parameters: &mut TextStateParameters<'f>, _: &'f Fonts) -> Result<()> {
        parameters.word_spacing = self.0;
        Ok(())
    }
}

/// `Tz` operator.
///
/// Its operand is a percentage of the normal glyph width; the text state holds the ratio,
/// so `50 Tz` sets the horizontal scaling to 0.5.
#[derive(Debug, Clone, Copy, PartialEq, Extract)]
pub struct SetHorizontalScaling(f32);

impl TextStateOperation for SetHorizontalScaling {
    fn apply<'f>(self, parameters: &mut TextStateParameters<'f>, _: &'f Fonts) -> Result<()> {
        parameters.horizontal_scaling = self.0 / 100.0;
        Ok(())
    }
}

/// `TL` operator.
#[derive(Debug, Clone, Copy, PartialEq, Extract)]
pub struct SetTextLeading(Length<Text>);

impl TextStateOperation for SetTextLeading {
    fn apply<'f>(self, parameters: &mut TextStateParameters<'f>, _: &'f Fonts) -> Result<()> {
        parameters.leading = self.0;
        Ok(())
    }
}

/// `Tf` operator.
///
/// Selects the font and font size. May appear any number of times within a text object;
/// each occurrence replaces the previous selection.
///
/// ```raw
/// /F6 9 Tf
/// /F4 14.666667 Tf
/// ```
#[derive(Debug, Clone, PartialEq, Extract)]
pub struct SetFontAndFontSize(pub(crate) Name, pub(crate) f32);

impl TextStateOperation for SetFontAndFontSize {
    /// Select the font named by the operator in `fonts`.
    ///
    /// # Errors
    ///
    /// [`ContentError::UnknownFont`] if `fonts` has no font under that name.
    fn apply<'f>(self, parameters: &mut TextStateParameters<'f>, fonts: &'f Fonts) -> Result<()> {
        let SetFontAndFontSize(name, size) = self;
        let (id, font) = fonts
            .id(&name)
            .and_then(|id| Some((id, fonts.font(id)?)))
            .ok_or_else(|| ContentError::UnknownFont(name.clone()))?;
        parameters.font = Some(SelectedFont {
            name,
            id,
            font,
            size: FontSize(size),
        });
        Ok(())
    }
}

/// `Tr` operator.
///
/// ```raw
/// 2 Tr
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Extract)]
pub struct SetTextRenderingMode(RenderingMode);

impl TextStateOperation for SetTextRenderingMode {
    fn apply<'f>(self, parameters: &mut TextStateParameters<'f>, _: &'f Fonts) -> Result<()> {
        parameters.rendering_mode = self.0;
        Ok(())
    }
}

/// `Ts` operator.
#[derive(Debug, Clone, Copy, PartialEq, Extract)]
pub struct SetTextRise(Length<Text>);

impl TextStateOperation for SetTextRise {
    fn apply<'f>(self, parameters: &mut TextStateParameters<'f>, _: &'f Fonts) -> Result<()> {
        parameters.rise = self.0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use winnow::{combinator::preceded, BStr};

    use crate::extraction::multicomment0;

    use super::*;
    use crate::content::{
        font::tests::{fonts, HELVETICA},
        operators::{text::TextOperator, Operator},
    };

    #[test]
    fn state_operators_apply_to_bare_parameters() {
        let fonts = fonts(&[("F1", HELVETICA)]);
        let mut input = BStr::new(b"/F1 12 Tf 2 Tc".as_slice());
        let mut it =
            winnow::combinator::iterator(&mut input, preceded(multicomment0, Operator::extract));
        let mut parameters = TextStateParameters::default();

        for operator in &mut it {
            let Operator::Text(TextOperator::TextStateOperator(op)) = operator else {
                panic!("not a text state operator: {operator:?}");
            };
            op.apply(&mut parameters, &fonts).unwrap();
        }
        it.finish().unwrap();

        assert_eq!(
            parameters,
            TextStateParameters {
                font: Some(SelectedFont {
                    name: Name(b"F1".to_vec()),
                    id: fonts.id(&Name(b"F1".to_vec())).unwrap(),
                    font: fonts.get(&Name(b"F1".to_vec())).unwrap(),
                    size: FontSize(12.0),
                }),
                character_spacing: Length::new(2.0),
                ..TextStateParameters::default()
            }
        );
    }

    #[test]
    fn tf_with_an_unknown_font_is_an_error() {
        let fonts = fonts(&[("F1", HELVETICA)]);
        let mut parameters = TextStateParameters::default();
        let result = SetFontAndFontSize(Name(b"F9".to_vec()), 12.0).apply(&mut parameters, &fonts);

        assert!(matches!(result, Err(ContentError::UnknownFont(Name(name))) if name == b"F9"));
        assert_eq!(parameters.font, None);
    }

    #[test]
    fn tz_stores_the_horizontal_scaling_as_a_ratio() {
        let fonts = Fonts::default();
        let mut parameters = TextStateParameters::default();

        SetHorizontalScaling(50.0)
            .apply(&mut parameters, &fonts)
            .unwrap();

        assert_eq!(parameters.horizontal_scaling, 0.5);
    }
}
