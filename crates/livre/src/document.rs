use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fmt,
    sync::{Arc, Mutex, MutexGuard},
    thread::{self, ThreadId},
};

use winnow::{
    error::{ContextError, ErrMode, StrContext},
    BStr, ModalResult,
};

use crate::{
    encryption::Encryption,
    extraction::{extract, Extract, Indirect, OptRef, Reference, ReferenceId},
    follow_refs::{Build, Builder, BuilderParser, StreamCrypt},
    structure::{Catalog, ObjectStream, Page, RefLocation, StartXRef, Trailer, XRefTrailerBlock},
    EncryptionError, Permissions,
};

impl Builder for HashMap<ReferenceId, &BStr> {
    fn build_reference<T>(&self, Reference { id, .. }: Reference<T>) -> ModalResult<T>
    where
        T: Build,
    {
        let input = &mut self
            .get(&id)
            .copied()
            .ok_or(ErrMode::Cut(ContextError::new()))?;

        let Indirect {
            id: reference_id,
            inner,
        } = Indirect::parse(input, self.as_parser())?;

        if reference_id != id {
            return Err(ErrMode::Cut(ContextError::new()));
        }

        Ok(inner)
    }
}

/// Decoded object streams, keyed by the object number of the stream.
///
/// All the objects of an object stream share one compressed stream: without the cache, each
/// of them would inflate the stream and parse its header again.
///
/// The cache is derived from the input, so it is not part of a builder's value: `Clone`
/// returns an empty cache and `PartialEq` is always true, which lets [`InMemoryBuilder`] keep
/// its derives and two builders over the same bytes compare equal.
#[derive(Default)]
struct ObjectStreamCache {
    streams: Mutex<HashMap<usize, Arc<ObjectStream>>>,
    /// The streams being decoded, each with the thread decoding it.
    building: Mutex<HashSet<(usize, ThreadId)>>,
}

/// Marks an object stream as being decoded by the current thread, until dropped.
struct Building<'a> {
    cache: &'a ObjectStreamCache,
    key: (usize, ThreadId),
}

impl Drop for Building<'_> {
    fn drop(&mut self) {
        self.cache.building().remove(&self.key);
    }
}

impl ObjectStreamCache {
    /// Locks the map. A poisoned lock is recovered: the map only ever holds finished streams,
    /// so a panic elsewhere cannot leave it half-written.
    fn lock(&self) -> MutexGuard<'_, HashMap<usize, Arc<ObjectStream>>> {
        self.streams
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn building(&self) -> MutexGuard<'_, HashSet<(usize, ThreadId)>> {
        self.building
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts decoding a stream, or returns `None` if the current thread is already
    /// decoding it: its dictionary then depends on one of its own objects.
    ///
    /// Another thread decoding the same stream is not a cycle, and is let through.
    fn start_building(&self, stream_id: usize) -> Option<Building<'_>> {
        let key = (stream_id, thread::current().id());
        // The marker is only made once the key is new and the lock released: dropping one
        // takes the lock, and removes the key.
        let is_new = self.building().insert(key);
        is_new.then(|| Building { cache: self, key })
    }

    fn get(&self, stream_id: usize) -> Option<Arc<ObjectStream>> {
        self.lock().get(&stream_id).cloned()
    }

    /// Stores `stream` unless another thread stored one first; returns the stream kept.
    fn insert(&self, stream_id: usize, stream: Arc<ObjectStream>) -> Arc<ObjectStream> {
        self.lock().entry(stream_id).or_insert(stream).clone()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.lock().len()
    }
}

impl Clone for ObjectStreamCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for ObjectStreamCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl fmt::Debug for ObjectStreamCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObjectStreamCache")
            .field("streams", &self.lock().len())
            .finish()
    }
}

/// Resolves references against a PDF held in memory, through its cross-reference table.
///
/// Each object stream is decoded once, on the first compressed object read from it, and
/// kept for the builder's lifetime; a stream that fails to decode is not kept. The cache
/// is shared across threads, so the builder stays `Send` and `Sync`. It is not part of the
/// builder's value: a clone starts with an empty cache, and equality compares the input,
/// the cross-reference table, the decryption state and the encryption dictionary's id only.
///
/// The builder of an encrypted document decrypts each object it reads from the file, keyed
/// on that object's id. Its own [`Builder::decrypt_stream`] and [`Builder::decrypt_string`]
/// stay the identity: outside an indirect object there is no id to key on. The object holding
/// the encryption dictionary is read as written, whoever builds it.
#[derive(Debug, Clone, PartialEq)]
pub struct InMemoryBuilder {
    /// The entire input slice
    input: Vec<u8>,
    /// The cross-reference table
    pub xrefs: HashMap<ReferenceId, RefLocation>,
    /// Object streams decoded so far
    object_streams: ObjectStreamCache,
    /// How to decrypt the document, if it is encrypted
    encryption: Option<Encryption>,
    /// The indirect object holding the encryption dictionary, read without decryption
    encryption_dictionary: Option<ReferenceId>,
}

impl Builder for InMemoryBuilder {
    fn build_reference<T>(&self, Reference { id, .. }: Reference<T>) -> ModalResult<T>
    where
        T: Build,
    {
        let &offset = self
            .xrefs
            .get(&id)
            .ok_or(ErrMode::Backtrack(ContextError::new()))?;

        match offset {
            RefLocation::Plain(offset) => {
                let input = &mut self
                    .input
                    .get(offset..)
                    .ok_or(ErrMode::Backtrack(ContextError::new()))?
                    .as_ref();

                // The id is the one the table filed the object under; the header must agree.
                let Indirect {
                    id: reference_id,
                    inner,
                } = match &self.encryption {
                    // ISO 32000-2, 7.6.2: the encryption dictionary's own strings are not
                    // encrypted.
                    Some(encryption) if self.encryption_dictionary != Some(id) => {
                        let scope = ObjectBuilder {
                            document: self,
                            encryption,
                            id,
                        };
                        Indirect::parse(input, scope.as_parser())?
                    }
                    _ => Indirect::parse(input, self.as_parser())?,
                };

                if reference_id != id {
                    return Err(ErrMode::Cut(ContextError::new()));
                }

                Ok(inner)
            }
            RefLocation::Compressed {
                stream_id,
                // `index` is already contained within the stream.
                index: _,
            } => {
                // Parsed with `self`, which does not decrypt: the object stream was decrypted
                // as a whole, and the strings it holds are not separately encrypted
                // (ISO 32000-2, 7.5.7).
                let stream = match self.object_streams.get(stream_id) {
                    Some(stream) => stream,
                    None => {
                        // No lock is held while building: the stream's dictionary may hold
                        // references, which re-enter this method. One that leads back
                        // to this stream would never end.
                        let _building = self
                            .object_streams
                            .start_building(stream_id)
                            .ok_or(ErrMode::Cut(ContextError::new()))?;
                        let stream: ObjectStream =
                            self.build_reference(ReferenceId::first(stream_id).into())?;
                        self.object_streams.insert(stream_id, Arc::new(stream))
                    }
                };
                stream.build_object(&id, self)
            }
        }
    }
}

/// The builder of an encrypted document while it parses the indirect object `id`: references
/// go to the document's builder, and strings and streams are decrypted with `id`'s object key
/// (ISO 32000-2, 7.6.3.2, Algorithm 1).
struct ObjectBuilder<'b> {
    document: &'b InMemoryBuilder,
    encryption: &'b Encryption,
    id: ReferenceId,
}

impl Builder for ObjectBuilder<'_> {
    fn build_reference<T>(&self, reference: Reference<T>) -> ModalResult<T>
    where
        T: Build,
    {
        self.document.build_reference(reference)
    }

    fn decrypt_stream<'a>(
        &self,
        bytes: &'a [u8],
        stream: StreamCrypt<'_>,
    ) -> ModalResult<Cow<'a, [u8]>> {
        self.encryption.decrypt_stream(self.id, bytes, stream)
    }

    fn decrypt_string(&self, bytes: Vec<u8>) -> ModalResult<Vec<u8>> {
        self.encryption.decrypt_string(self.id, bytes)
    }
}

pub struct InMemoryDocument {
    pub catalog: Catalog,
    pub builder: InMemoryBuilder,
}

impl Extract<'_> for InMemoryDocument {
    /// The same as [`InMemoryDocument::from_bytes`], except that an encrypted document livre
    /// cannot decrypt is a cut error whose label starts with `encrypted document` and names
    /// the reason.
    fn extract(i: &mut &BStr) -> winnow::ModalResult<Self> {
        Self::read(i).map_err(|error| match error {
            crate::Error::Parse(error) => error,
            crate::Error::Encrypted(reason) => {
                let mut error = ContextError::new();
                // winnow's `Display` shows a single label, so each holds the whole message.
                error.push(StrContext::Label(match reason {
                    EncryptionError::UnsupportedHandler(_) => {
                        "encrypted document, unsupported security handler"
                    }
                    EncryptionError::UnsupportedVersion { .. } => {
                        "encrypted document, unsupported encryption version"
                    }
                    EncryptionError::UnsupportedCryptFilter(_) => {
                        "encrypted document, unsupported crypt filter method"
                    }
                    EncryptionError::PasswordRequired => "encrypted document, password required",
                }));
                ErrMode::Cut(error)
            }
            // `read` never returns these, but a match must cover them.
            crate::Error::Operators { .. } | crate::Error::Content(_) => {
                ErrMode::Cut(ContextError::new())
            }
        })
    }
}

impl InMemoryDocument {
    /// Follow the cross-reference chain from `startxref`, open the encryption if the newest
    /// trailer has any, then build the catalog.
    fn read(i: &mut &BStr) -> crate::Result<Self> {
        let input = *i;

        let StartXRef(start) = StartXRef::find(i)?;

        // Sections are visited newest-first, so the first entry seen for an object wins.
        let mut cross_references = HashMap::new();
        let mut root = None;
        // The newest trailer's: an update repeats the whole trailer.
        let mut newest = None;
        let mut visited = HashSet::new();
        let mut next = Some(start);

        // A `/Prev` pointing at an already visited section would loop forever.
        while let Some(offset) = next.filter(|&o| visited.insert(o)) {
            let i = &mut input
                .get(offset..)
                .map(BStr::new)
                .ok_or(ErrMode::Cut(ContextError::new()))?;

            // Older trailers are parsed in full, `/Root` included, though only the newest is used.
            let XRefTrailerBlock {
                xrefs,
                trailer:
                    Trailer {
                        size: _,
                        prev,
                        root: section_root,
                        id,
                        encrypt,
                    },
            } = extract(i)?;
            newest.get_or_insert((encrypt, id));
            for (id, location) in xrefs {
                cross_references.entry(id).or_insert(location);
            }
            root.get_or_insert(section_root);

            next = prev;
        }

        // The first turn always runs, so `root` is set; erroring keeps the crate panic-free.
        let root = root.ok_or(ErrMode::Cut(ContextError::new()))?;
        let (encrypt, id) = newest.ok_or(ErrMode::Cut(ContextError::new()))?;

        let mut builder = InMemoryBuilder {
            input: input.to_vec(),
            xrefs: cross_references,
            object_streams: ObjectStreamCache::default(),
            encryption: None,
            encryption_dictionary: None,
        };

        if let Some(encrypt) = encrypt {
            // Resolved before the state is set, so nothing in the dictionary is decrypted.
            let dictionary = match encrypt {
                OptRef::Direct(dictionary) => dictionary,
                OptRef::Ref(reference) => {
                    builder.encryption_dictionary = Some(reference.id);
                    builder.build_reference(reference)?
                }
            };
            builder.encryption = Some(Encryption::open(&dictionary, id.as_ref())?);
            // The cache was filled without decrypting, if the dictionary sat in an object stream.
            builder.object_streams = ObjectStreamCache::default();
        }

        let catalog = builder.build_reference(root)?;

        Ok(Self { catalog, builder })
    }
}

impl Builder for InMemoryDocument {
    fn build_reference<T>(&self, reference: Reference<T>) -> ModalResult<T>
    where
        T: Build,
    {
        self.builder.build_reference(reference)
    }
}

impl InMemoryDocument {
    /// Read a document from the bytes of a PDF file, which are copied.
    ///
    /// The same as [`Extract::extract`], without a cursor to hold, and with an encrypted
    /// document livre cannot decrypt reported as such.
    ///
    /// A document encrypted by the `/Standard` security handler, version 1, 2 or 4 (RC4 or
    /// AES-128), whose user password is empty, is decrypted: its strings and streams read as
    /// plaintext.
    ///
    /// # Errors
    ///
    /// [`Error::Encrypted`](crate::Error::Encrypted) if the newest trailer's `/Encrypt`
    /// describes an encryption livre cannot undo; [`Error::Parse`](crate::Error::Parse) if the
    /// cross-reference chain, the encryption dictionary, the trailer's `/ID` it needs, or the
    /// catalog cannot be read.
    pub fn from_bytes(bytes: &[u8]) -> crate::Result<Self> {
        Self::read(&mut BStr::new(bytes))
    }

    pub fn pages(&self) -> ModalResult<Vec<Page>> {
        self.catalog.pages.list_pages(self)
    }

    /// What the encryption dictionary's `/P` grants, or `None` if the document is not
    /// encrypted.
    ///
    /// Livre does not act on it: respecting the flags is the caller's duty, as
    /// [`Permissions`] explains.
    pub fn permissions(&self) -> Option<Permissions> {
        self.builder
            .encryption
            .as_ref()
            .map(Encryption::permissions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::encryption::Method;
    use crate::extraction::{Id, Object, PDFString, Stream};
    use crate::follow_refs::BuildFromRawDict;
    use crate::structure::EncryptionDictionary;

    #[test]
    fn startxref_past_the_end_is_an_error() {
        let input = b"%PDF-1.7\nstartxref\n99999\n%%EOF\n";
        assert!(InMemoryDocument::extract(&mut input.as_slice().as_ref()).is_err());
    }

    #[test]
    fn prev_past_the_end_is_an_error() {
        let input = b"xref\n0 1\n0000000000 65535 f \ntrailer\n<</Size 1/Root 1 0 R/Prev 99999>>\nstartxref\n0\n%%EOF\n";
        assert!(InMemoryDocument::extract(&mut input.as_slice().as_ref()).is_err());
    }

    #[test]
    fn prev_cycle_terminates() {
        let input = b"xref\n0 1\n0000000000 65535 f \ntrailer\n<</Size 1/Root 1 0 R/Prev 0>>\nstartxref\n0\n%%EOF\n";
        // Only termination matters here: `Ok` and `Err` are both acceptable.
        let _ = InMemoryDocument::extract(&mut input.as_slice().as_ref());
    }

    #[test]
    fn newest_section_wins() {
        let catalog = "1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n";
        let pages = "2 0 obj\n<</Type/Pages/Kids[]/Count 0>>\nendobj\n";

        let mut input = String::from("%PDF-1.7\n");
        let old_catalog = input.len();
        input += catalog;
        let pages_offset = input.len();
        input += pages;
        let old_xref = input.len();
        input += &format!(
            "xref\n0 3\n0000000000 65535 f \n{old_catalog:010} 00000 n \n{pages_offset:010} 00000 n \n\
             trailer\n<</Size 3/Root 1 0 R>>\n"
        );
        let new_catalog = input.len();
        input += catalog;
        let new_xref = input.len();
        input += &format!(
            "xref\n0 2\n0000000000 65535 f \n{new_catalog:010} 00000 n \n\
             trailer\n<</Size 3/Root 1 0 R/Prev {old_xref}>>\nstartxref\n{new_xref}\n%%EOF\n"
        );

        let document = InMemoryDocument::extract(&mut input.as_bytes().as_ref()).unwrap();
        assert_eq!(
            document.builder.xrefs[&ReferenceId::from((1, 0))],
            RefLocation::Plain(new_catalog)
        );
    }

    /// A one-object document whose trailer carries `encrypt`, an `/Encrypt` value or nothing.
    fn document_with_encrypt(encrypt: &str) -> String {
        let mut input = String::from("%PDF-1.7\n");
        let catalog = input.len();
        input += "1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n";
        let pages = input.len();
        input += "2 0 obj\n<</Type/Pages/Kids[]/Count 0>>\nendobj\n";
        let xref = input.len();
        input += &format!(
            "xref\n0 3\n0000000000 65535 f \n{catalog:010} 00000 n \n{pages:010} 00000 n \n\
             trailer\n<</Size 3/Root 1 0 R{encrypt}>>\nstartxref\n{xref}\n%%EOF\n"
        );
        input
    }

    #[test]
    fn unencrypted_document_reads() {
        assert!(InMemoryDocument::from_bytes(document_with_encrypt("").as_bytes()).is_ok());
    }

    /// `/Encrypt` and `/ID` of `tests/resources/text-rc4-40.pdf`, version 1, revision 2.
    const RC4_40: &str = "/Encrypt<</Filter/Standard/V 1/R 2/Length 40\
        /O<c92422687facee686e373f10b5c7d04738053152f7e2ee30e11c69ec442576ab>\
        /U<b3d9fa366906ef42f354c6deb74c59075eaf334eb7c04356ba0d7f3dd8b51d0a>/P -4>>\
        /ID[<31415926535897932384626433832795><31415926535897932384626433832795>]";

    #[test]
    fn supported_encryption_opens() {
        let document =
            InMemoryDocument::from_bytes(document_with_encrypt(RC4_40).as_bytes()).unwrap();
        assert!(document.builder.encryption.is_some());
    }

    #[rstest::rstest]
    #[case::handler(
        "/Encrypt<</Filter/Adobe.PubSec/SubFilter/adbe.pkcs7.s5/V 4>>",
        EncryptionError::UnsupportedHandler("Adobe.PubSec".into()),
        "unsupported security handler"
    )]
    #[case::v5(
        "/Encrypt<</Filter/Standard/V 5/R 6/O<00>/U<00>/P -4>>",
        EncryptionError::UnsupportedVersion { version: 5, revision: 6 },
        "unsupported encryption version"
    )]
    #[case::aesv3(
        &v4("/CF<</StdCF<</CFM/AESV3/Length 32>>>>/StmF/StdCF/StrF/StdCF"),
        EncryptionError::UnsupportedCryptFilter("AESV3".into()),
        "unsupported crypt filter method"
    )]
    // Refused though neither `/StmF` nor `/StrF` names it.
    #[case::unknown_method(
        &v4("/CF<</StdCF<</CFM/AESV2>>/Other<</CFM/Foo>>>>/StmF/StdCF/StrF/StdCF"),
        EncryptionError::UnsupportedCryptFilter("Foo".into()),
        "unsupported crypt filter method"
    )]
    #[case::password(
        &RC4_40.replace("/U<b3", "/U<b4"),
        EncryptionError::PasswordRequired,
        "password required"
    )]
    fn unsupported_encryption_is_reported(
        #[case] encrypt: &str,
        #[case] expected: EncryptionError,
        #[case] label: &str,
    ) {
        let input = document_with_encrypt(encrypt);

        let result = InMemoryDocument::from_bytes(input.as_bytes());
        let Err(crate::Error::Encrypted(reason)) = result else {
            panic!("an unsupported encryption is reported");
        };
        assert_eq!(reason, expected);

        // Through `Extract`, the error is winnow's, labelled with the reason.
        let Err(ErrMode::Cut(error)) = InMemoryDocument::extract(&mut input.as_bytes().as_ref())
        else {
            panic!("an encrypted document is a cut error");
        };
        let message = error.to_string();
        assert!(message.contains("encrypted document"), "{message}");
        assert!(message.contains(label), "{message}");
    }

    #[test]
    fn unsupported_version_names_both_numbers() {
        let message = crate::Error::Encrypted(EncryptionError::UnsupportedVersion {
            version: 5,
            revision: 6,
        })
        .to_string();
        assert!(message.contains("encrypted"), "{message}");
        assert!(message.contains("version 5"), "{message}");
        assert!(message.contains("revision 6"), "{message}");
    }

    #[rstest::rstest]
    #[case::unresolvable("/Encrypt 9 0 R")]
    #[case::missing_o(&RC4_40.replace("/O<c9", "/X<c9"))]
    #[case::short_u(&RC4_40.replace("/U<b3d9fa36", "/U<"))]
    #[case::missing_id(RC4_40.split("/ID").next().unwrap())]
    #[case::length_out_of_range(&RC4_40.replace("/V 1/R 2/Length 40", "/V 2/R 3/Length 256"))]
    fn malformed_encryption_is_a_parse_error(#[case] encrypt: &str) {
        let result = InMemoryDocument::from_bytes(document_with_encrypt(encrypt).as_bytes());
        assert!(matches!(result, Err(crate::Error::Parse(_))));
    }

    #[test]
    fn object_with_another_id_is_an_error() {
        let objects: HashMap<ReferenceId, &BStr> =
            [((2, 0).into(), b"3 0 obj\ntrue\nendobj".as_slice().as_ref())].into();
        let result: ModalResult<bool> = objects.build_reference(ReferenceId::from((2, 0)).into());
        assert!(result.is_err());
    }

    #[test]
    fn xref_entry_pointing_at_another_object_is_an_error() {
        let builder = InMemoryBuilder {
            input: b"3 0 obj\ntrue\nendobj".to_vec(),
            xrefs: [((2, 0).into(), RefLocation::Plain(0))].into(),
            object_streams: ObjectStreamCache::default(),
            encryption: None,
            encryption_dictionary: None,
        };
        let result: ModalResult<bool> = builder.build_reference(ReferenceId::from((2, 0)).into());
        assert!(result.is_err());
    }

    fn read_resource(path: &str) -> InMemoryDocument {
        let bytes = std::fs::read(path).unwrap();
        InMemoryDocument::extract(&mut bytes.as_slice().as_ref()).unwrap()
    }

    /// Two objects stored in the same object stream, with that stream's object number.
    fn two_compressed_objects(builder: &InMemoryBuilder) -> (usize, ReferenceId, ReferenceId) {
        let mut by_stream: HashMap<usize, Vec<ReferenceId>> = HashMap::new();
        for (&id, &location) in &builder.xrefs {
            if let RefLocation::Compressed { stream_id, .. } = location {
                by_stream.entry(stream_id).or_default().push(id);
            }
        }
        let (stream_id, ids) = by_stream
            .into_iter()
            .find(|(_, ids)| ids.len() >= 2)
            .expect("an object stream holding two objects");
        (stream_id, ids[0], ids[1])
    }

    #[test]
    fn compressed_objects_share_one_decoded_stream() {
        let document = read_resource("tests/resources/text-xref-stream.pdf");
        // Extracting the document already warmed its builder's cache: start from an empty one.
        let builder = InMemoryBuilder {
            object_streams: ObjectStreamCache::default(),
            ..document.builder
        };
        let (stream_id, first, second) = two_compressed_objects(&builder);

        let _: Object = builder.build_reference(first.into()).unwrap();
        let _: Object = builder.build_reference(second.into()).unwrap();

        assert_eq!(builder.object_streams.len(), 1);
        assert!(builder.object_streams.get(stream_id).is_some());
    }

    #[test]
    fn failed_object_stream_is_not_cached() {
        // Object 5 is a boolean, not an object stream.
        let builder = InMemoryBuilder {
            input: b"5 0 obj\ntrue\nendobj".to_vec(),
            xrefs: [
                (
                    (1, 0).into(),
                    RefLocation::Compressed {
                        stream_id: 5,
                        index: 0,
                    },
                ),
                ((5, 0).into(), RefLocation::Plain(0)),
            ]
            .into(),
            object_streams: ObjectStreamCache::default(),
            encryption: None,
            encryption_dictionary: None,
        };

        for _ in 0..2 {
            let result: ModalResult<bool> =
                builder.build_reference(ReferenceId::from((1, 0)).into());
            assert!(result.is_err());
        }
        assert_eq!(builder.object_streams.len(), 0);
    }

    /// An object stream whose dictionary needs one of its own objects can never be decoded.
    #[rstest::rstest]
    #[case::length("/N 1/First 4/Length 8 0 R")]
    #[case::n("/N 8 0 R/First 4/Length 6")]
    #[case::filter("/N 1/First 4/Length 6/Filter 8 0 R")]
    fn object_stream_depending_on_its_own_object_is_an_error(#[case] entries: &str) {
        let input =
            format!("7 0 obj\n<</Type/ObjStm{entries}>>stream\n8 0 42\nendstream\nendobj\n");
        let builder = InMemoryBuilder {
            input: input.into_bytes(),
            xrefs: [
                ((7, 0).into(), RefLocation::Plain(0)),
                (
                    (8, 0).into(),
                    RefLocation::Compressed {
                        stream_id: 7,
                        index: 0,
                    },
                ),
            ]
            .into(),
            object_streams: ObjectStreamCache::default(),
            encryption: None,
            encryption_dictionary: None,
        };

        for _ in 0..2 {
            let result: ModalResult<usize> =
                builder.build_reference(ReferenceId::from((8, 0)).into());
            assert!(result.is_err());
        }
        assert_eq!(builder.object_streams.len(), 0);
    }

    #[test]
    fn cloned_builder_starts_with_an_empty_cache_and_compares_equal() {
        let document = read_resource("tests/resources/text-xref-stream.pdf");
        let builder = document.builder;
        let (_, id, _) = two_compressed_objects(&builder);
        let expected: Object = builder.build_reference(id.into()).unwrap();
        assert!(builder.object_streams.len() > 0);

        let clone = builder.clone();

        assert_eq!(clone.object_streams.len(), 0);
        assert_eq!(clone, builder);
        let actual: Object = clone.build_reference(id.into()).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn in_memory_builder_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<InMemoryBuilder>();
        assert_send_sync::<InMemoryDocument>();
    }

    /// The `/Info` dictionary, whose strings qpdf encrypts.
    #[derive(Debug, BuildFromRawDict)]
    struct Info {
        producer: PDFString,
    }

    /// `text.pdf`'s `/Producer`, the plaintext of the encrypted fixtures' one.
    const PRODUCER: &[u8] = b"Skia/PDF m122 Google Docs Renderer";

    /// The RC4 fixtures write `/Encrypt 12 0 R`. Opening authenticates, which needs `/O` and
    /// `/U` as written; a builder without decryption state, the one `read` resolves the
    /// dictionary with, reads them byte for byte.
    #[rstest::rstest]
    #[case(
        "tests/resources/text-rc4-40.pdf",
        "c92422687facee686e373f10b5c7d04738053152f7e2ee30e11c69ec442576ab",
        "b3d9fa366906ef42f354c6deb74c59075eaf334eb7c04356ba0d7f3dd8b51d0a"
    )]
    #[case(
        "tests/resources/text-rc4-128.pdf",
        "566fa873ee33c797cd3b904fdadf814afa34df9a38f6ed41b984e2c6da2aa6f5",
        "e21cc3d13b0faa9934db7d20f11e333e0021446990b9e4114071a4d9104984c1"
    )]
    fn indirect_encryption_dictionary_is_resolved_undecrypted(
        #[case] path: &str,
        #[case] owner: &str,
        #[case] user: &str,
    ) {
        let opened = read_resource(path).builder;
        assert!(opened.encryption.is_some());

        let stateless = InMemoryBuilder {
            encryption: None,
            ..opened.clone()
        };
        let reference: Reference<EncryptionDictionary> = ReferenceId::from((12, 0)).into();
        let dictionary = stateless.build_reference(reference).unwrap();
        assert_eq!(dictionary.owner, Some(PDFString(unhex(owner))));
        assert_eq!(dictionary.user, Some(PDFString(unhex(user))));
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn strings_of_a_plain_object_are_decrypted() {
        let document = read_resource("tests/resources/text-rc4-128.pdf");
        let builder = document.builder;
        // `build_reference` on the document's builder parses object 2 in its scope.
        let info: Info = builder.build_reference((2, 0).into()).unwrap();
        assert_eq!(info.producer.0, PRODUCER);

        let clone = builder.clone();
        let info: Info = clone.build_reference((2, 0).into()).unwrap();
        assert_eq!(info.producer.0, PRODUCER);
    }

    /// `/Info` is object 1 in `text.pdf` and 2 in its RC4 rewrite; the page's content stream
    /// is object 5 in both.
    #[test]
    fn objects_built_from_an_encrypted_fixture_are_plaintext() {
        let plain = read_resource("tests/resources/text.pdf").builder;
        let encrypted = read_resource("tests/resources/text-rc4-128.pdf").builder;

        let expected: Object = plain.build_reference((1, 0).into()).unwrap();
        let actual: Object = encrypted.build_reference((2, 0).into()).unwrap();
        assert_eq!(actual, expected);

        let Object::Stream(expected) = plain.build_reference((5, 0).into()).unwrap() else {
            panic!("text.pdf's object 5 is a stream");
        };
        let Object::Stream(actual) = encrypted.build_reference((5, 0).into()).unwrap() else {
            panic!("text-rc4-128.pdf's object 5 is a stream");
        };
        assert_eq!(actual.content, expected.content);
    }

    /// Building the encryption dictionary's object once the document is open reads it as
    /// written, as `read` did before the decryption state was set.
    #[test]
    fn encryption_dictionary_is_never_decrypted() {
        let opened = read_resource("tests/resources/text-rc4-128.pdf").builder;
        let stateless = InMemoryBuilder {
            encryption: None,
            ..opened.clone()
        };

        let expected: Object = stateless.build_reference((12, 0).into()).unwrap();
        let actual: Object = opened.build_reference((12, 0).into()).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn unencrypted_document_has_no_permissions() {
        assert_eq!(
            read_resource("tests/resources/text.pdf").permissions(),
            None
        );
    }

    #[test]
    fn encrypted_fixture_reports_the_permissions_qpdf_wrote() {
        let permissions = read_resource("tests/resources/text-rc4-128.pdf").permissions();
        assert_eq!(permissions.map(Permissions::bits), Some(0xFFFF_FFFC));
    }

    /// `/P` written unsigned, as the 32-bit quantity it is, opens like its signed form.
    #[test]
    fn unsigned_permissions_read_the_same_bits() {
        let owner = unhex("c92422687facee686e373f10b5c7d04738053152f7e2ee30e11c69ec442576ab");
        let id = unhex("31415926535897932384626433832795");
        let user = crate::encryption::revision_2_user(&owner, 0xFFFF_FFFC, &id);
        let encrypt = format!(
            "/Encrypt<</Filter/Standard/V 1/R 2/O<{}>/U<{}>/P 4294967292>>/ID[<{}><{}>]",
            hex(&owner),
            hex(&user),
            hex(&id),
            hex(&id)
        );

        let document =
            InMemoryDocument::from_bytes(document_with_encrypt(&encrypt).as_bytes()).unwrap();
        assert_eq!(
            document.permissions().map(Permissions::bits),
            Some(0xFFFF_FFFC)
        );
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn debug_does_not_print_the_key() {
        let document = read_resource("tests/resources/text-rc4-128.pdf");
        let debug = format!("{:?}", document.builder.encryption);
        assert!(debug.starts_with("Some(Encryption {"), "{debug}");
        assert!(!debug.contains("key"), "{debug}");
    }
    /// `/O` of `tests/resources/text-aes-128.pdf`, which `text-aes-128-cleartext.pdf` shares.
    const AES_O: &str = "566fa873ee33c797cd3b904fdadf814afa34df9a38f6ed41b984e2c6da2aa6f5";
    /// `/U` of `text-aes-128.pdf`, for a 16-byte key with metadata encrypted.
    const AES_U: &str = "e21cc3d13b0faa9934db7d20f11e333e0021446990b9e4114071a4d9104984c1";
    /// `/U` of `text-aes-128-cleartext.pdf`, for a 16-byte key with metadata in the clear.
    const CLEARTEXT_U: &str = "b7ae61ae5fe831ccd7979c155d4f926c0021446990b9e4114071a4d9104984c1";
    /// The `/ID` of every encrypted fixture.
    const ID: &str = "/ID[<31415926535897932384626433832795><31415926535897932384626433832795>]";

    /// A version 4 `/Encrypt` and `/ID`, with the AES fixtures' `/O`, `/U` and `/P`, and
    /// `entries` for the crypt filters. The empty password opens it only with a 16-byte key.
    fn v4(entries: &str) -> String {
        format!("/Encrypt<</Filter/Standard/V 4/R 4/O<{AES_O}>/U<{AES_U}>/P -4{entries}>>{ID}")
    }

    /// The state opened from the version 4 dictionary with `entries`, and its `/U`.
    fn open_v4(entries: &str, user: &str) -> crate::Result<Encryption> {
        let dictionary = format!("<</Filter/Standard/V 4/R 4/O<{AES_O}>/U<{user}>/P -4{entries}>>");
        let dictionary: EncryptionDictionary =
            extract(&mut dictionary.as_bytes().as_ref()).unwrap();
        let id: Id = extract(&mut ID.trim_start_matches("/ID").as_bytes().as_ref()).unwrap();
        Encryption::open(&dictionary, Some(&id))
    }

    #[rstest::rstest]
    #[case::aes(
        "/Length 128/CF<</StdCF<</CFM/AESV2/Length 16>>>>/StmF/StdCF/StrF/StdCF",
        (Method::Aes128, Method::Aes128)
    )]
    // No top-level `/Length`: the crypt filter's, in bytes, sets the key length.
    #[case::rc4_16_bytes(
        "/CF<</StdCF<</CFM/V2/Length 16>>>>/StmF/StdCF/StrF/StdCF",
        (Method::Rc4, Method::Rc4)
    )]
    // Some writers give the crypt filter's `/Length` in bits.
    #[case::length_in_bits(
        "/CF<</StdCF<</CFM/V2/Length 128>>>>/StmF/StdCF/StrF/StdCF",
        (Method::Rc4, Method::Rc4)
    )]
    // No `/Length` anywhere: 16 bytes.
    #[case::no_length(
        "/CF<</StdCF<</CFM/AESV2>>>>/StmF/StdCF/StrF/StdCF",
        (Method::Aes128, Method::Aes128)
    )]
    #[case::identity_strings(
        "/CF<</StdCF<</CFM/AESV2/Length 16>>>>/StmF/StdCF/StrF/Identity",
        (Method::Aes128, Method::Identity)
    )]
    #[case::defaults("", (Method::Identity, Method::Identity))]
    fn crypt_filters_resolve(#[case] entries: &str, #[case] expected: (Method, Method)) {
        let encryption = open_v4(entries, AES_U).unwrap();
        assert_eq!(encryption.methods(), expected);
        assert_eq!(encryption.key_length(), 16);
        assert!(
            InMemoryDocument::from_bytes(document_with_encrypt(&v4(entries)).as_bytes()).is_ok()
        );
    }

    #[tracing_test::traced_test]
    #[rstest::rstest]
    #[case::method_none(
        "/CF<</StdCF<</CFM/None>>>>/StmF/StdCF/StrF/StdCF",
        "crypt filter without a method"
    )]
    #[case::no_method(
        "/CF<</StdCF<</Length 16>>>>/StmF/StdCF/StrF/StdCF",
        "crypt filter without a method"
    )]
    #[case::missing(
        "/CF<</StdCF<</CFM/AESV2>>>>/StmF/Missing/StrF/Missing",
        "crypt filter missing from /CF"
    )]
    fn unusable_crypt_filter_is_identity(#[case] entries: &str, #[case] warning: &str) {
        let encryption = open_v4(entries, AES_U).unwrap();
        assert_eq!(encryption.methods(), (Method::Identity, Method::Identity));
        assert!(logs_contain(warning));
    }

    /// `/CF` of the scoped-builder tests: AES for streams and strings, and an RC4 filter a
    /// stream can name.
    const AES_FILTERS: &str = "/CF<</StdCF<</CFM/AESV2/Length 16>>/RC4CF<</CFM/V2/Length 16>>>>\
        /StmF/StdCF/StrF/StdCF";

    /// A builder over one object, `object(id)`, of a document encrypted with `encryption`.
    fn builder_over(
        encryption: &Encryption,
        object: impl Fn(ReferenceId) -> Vec<u8>,
    ) -> InMemoryBuilder {
        let id = ReferenceId::from((5, 0));
        InMemoryBuilder {
            input: object(id),
            xrefs: [(id, RefLocation::Plain(0))].into(),
            object_streams: ObjectStreamCache::default(),
            encryption: Some(encryption.clone()),
            encryption_dictionary: None,
        }
    }

    /// Object 5 0, a stream with the dictionary entries `entries` holding `content`.
    fn stream_object(entries: &str, content: &[u8]) -> Vec<u8> {
        [
            format!("5 0 obj\n<</Length {}{entries}>>stream\n", content.len()).as_bytes(),
            content,
            b"\nendstream\nendobj\n",
        ]
        .concat()
    }

    fn build_stream(builder: &InMemoryBuilder) -> Vec<u8> {
        let stream: Stream<()> = builder.build_reference((5, 0).into()).unwrap();
        stream.content
    }

    const PLAINTEXT: &[u8] = b"BT (Longtemps) Tj ET";

    #[test]
    fn strings_and_streams_follow_their_own_filter() {
        let encryption = open_v4(
            "/CF<</StdCF<</CFM/AESV2/Length 16>>>>/StmF/StdCF/StrF/Identity",
            AES_U,
        )
        .unwrap();

        let string = builder_over(&encryption, |_| b"5 0 obj\n(Longtemps)\nendobj\n".to_vec());
        let PDFString(string) = string.build_reference((5, 0).into()).unwrap();
        assert_eq!(string, b"Longtemps");

        let stream = builder_over(&encryption, |id| {
            stream_object("", &encryption.encrypt(Method::Aes128, id, PLAINTEXT))
        });
        assert_eq!(build_stream(&stream), PLAINTEXT);
    }

    #[test]
    fn unnamed_crypt_filter_leaves_the_stream_as_stored() {
        let encryption = open_v4(AES_FILTERS, AES_U).unwrap();
        let builder = builder_over(&encryption, |_| stream_object("/Filter/Crypt", PLAINTEXT));
        assert_eq!(build_stream(&builder), PLAINTEXT);
    }

    /// A stream's own crypt filter overrides `/StmF`, still with the object key: pdf.js does the
    /// same, though ISO 32000-2, 7.4.10, says the key is used as is.
    #[test]
    fn named_crypt_filter_overrides_the_stream_filter() {
        let encryption = open_v4(AES_FILTERS, AES_U).unwrap();
        let builder = builder_over(&encryption, |id| {
            stream_object(
                "/Filter/Crypt/DecodeParms<</Name/RC4CF>>",
                &encryption.encrypt(Method::Rc4, id, PLAINTEXT),
            )
        });
        assert_eq!(build_stream(&builder), PLAINTEXT);
    }

    #[rstest::rstest]
    #[case::encrypted("", AES_U, true)]
    #[case::cleartext("/EncryptMetadata false", CLEARTEXT_U, false)]
    fn metadata_is_decrypted_as_encrypt_metadata_says(
        #[case] flag: &str,
        #[case] user: &str,
        #[case] encrypted: bool,
    ) {
        let encryption = open_v4(&format!("{AES_FILTERS}{flag}"), user).unwrap();
        let builder = builder_over(&encryption, |id| {
            let stored = if encrypted {
                encryption.encrypt(Method::Aes128, id, PLAINTEXT)
            } else {
                PLAINTEXT.to_vec()
            };
            stream_object("/Type/Metadata/Subtype/XML", &stored)
        });
        assert_eq!(build_stream(&builder), PLAINTEXT);
    }

    /// Strings of an object read from an object stream are not decrypted twice: the
    /// `/Info` dictionary is object 2 0 in `text-aes-128.pdf`, and 3 0 inside an object
    /// stream in `text-aes-128-objstm.pdf`.
    #[test]
    fn strings_in_an_object_stream_are_decrypted_once() {
        let plain = read_resource("tests/resources/text-aes-128.pdf").builder;
        let compressed = read_resource("tests/resources/text-aes-128-objstm.pdf").builder;
        assert!(matches!(
            compressed.xrefs[&ReferenceId::from((3, 0))],
            RefLocation::Compressed { .. }
        ));

        let expected: Info = plain.build_reference((2, 0).into()).unwrap();
        let actual: Info = compressed.build_reference((3, 0).into()).unwrap();
        assert_eq!(expected.producer.0, PRODUCER);
        assert_eq!(actual.producer, expected.producer);
    }

    /// The same holds for the generic `Object`. qpdf numbers `/Info` 2 0 in
    /// `text-xref-stream.pdf` but 3 0 in `text-aes-128-objstm.pdf`, so the reference is
    /// the uncompressed AES rewrite, then `text.pdf` itself.
    #[test]
    fn object_from_an_encrypted_object_stream_is_plaintext() {
        let original = read_resource("tests/resources/text.pdf").builder;
        let plain = read_resource("tests/resources/text-aes-128.pdf").builder;
        let compressed = read_resource("tests/resources/text-aes-128-objstm.pdf").builder;

        let actual: Object = compressed.build_reference((3, 0).into()).unwrap();
        let expected: Object = plain.build_reference((2, 0).into()).unwrap();
        assert_eq!(actual, expected);
        let original: Object = original.build_reference((1, 0).into()).unwrap();
        assert_eq!(actual, original);
    }
}
