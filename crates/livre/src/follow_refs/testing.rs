//! Builders for tests that exercise the decryption hooks.

use std::{borrow::Cow, cell::RefCell, collections::HashMap};

use winnow::{
    error::{ContextError, ErrMode},
    BStr, ModalResult,
};

use crate::extraction::{Indirect, Name, Reference, ReferenceId};

use super::{Build, Builder, BuilderParser, StreamCrypt};

/// A stream as [`XorBuilder::decrypt_stream`] saw it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SeenStream {
    /// The bytes handed to the hook, before XOR.
    pub bytes: Vec<u8>,
    /// [`StreamCrypt::filter`], owned.
    pub filter: Option<Name>,
    /// [`StreamCrypt::metadata`].
    pub metadata: bool,
}

/// Follows references like the `HashMap` builder, and "decrypts" by XORing every byte of
/// streams and strings with [`KEY`](Self::KEY).
///
/// Each stream that reaches the hook is recorded in [`streams`](Self::streams), in order.
#[derive(Debug, Default)]
pub(crate) struct XorBuilder<'de> {
    pub objects: HashMap<ReferenceId, &'de BStr>,
    pub streams: RefCell<Vec<SeenStream>>,
}

impl<'de> XorBuilder<'de> {
    pub const KEY: u8 = 0x5A;

    pub fn new(objects: impl IntoIterator<Item = (ReferenceId, &'de [u8])>) -> Self {
        Self {
            objects: objects
                .into_iter()
                .map(|(id, bytes)| (id, bytes.into()))
                .collect(),
            streams: RefCell::default(),
        }
    }

    /// `bytes` with every byte XORed with [`KEY`](Self::KEY); its own inverse.
    pub fn xor(bytes: &[u8]) -> Vec<u8> {
        bytes.iter().map(|b| b ^ Self::KEY).collect()
    }
}

impl Builder for XorBuilder<'_> {
    fn build_reference<T>(&self, Reference { id, .. }: Reference<T>) -> ModalResult<T>
    where
        T: Build,
    {
        let input = &mut self
            .objects
            .get(&id)
            .copied()
            .ok_or(ErrMode::Cut(ContextError::new()))?;

        // Parsed with `self`, not the map, so the hooks run inside the referenced object.
        let Indirect {
            id: reference_id,
            inner,
        } = Indirect::parse(input, self.as_parser())?;

        if reference_id != id {
            return Err(ErrMode::Cut(ContextError::new()));
        }

        Ok(inner)
    }

    fn decrypt_stream<'a>(
        &self,
        bytes: &'a [u8],
        stream: StreamCrypt<'_>,
    ) -> ModalResult<Cow<'a, [u8]>> {
        self.streams.borrow_mut().push(SeenStream {
            bytes: bytes.to_vec(),
            filter: stream.filter.cloned(),
            metadata: stream.metadata,
        });
        Ok(Cow::Owned(Self::xor(bytes)))
    }

    fn decrypt_string(&self, bytes: Vec<u8>) -> ModalResult<Vec<u8>> {
        Ok(Self::xor(&bytes))
    }
}
