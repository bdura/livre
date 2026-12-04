use livre::InMemoryDocument;

/// Typst writes its trailer `/ID` as literal strings, with no white space after `<<`.
#[test]
fn typst_document_opens() {
    let bytes = include_bytes!("resources/typst-minimal.pdf");
    let doc = InMemoryDocument::from_bytes(bytes).unwrap();
    assert_eq!(doc.pages().unwrap().len(), 1);
}
