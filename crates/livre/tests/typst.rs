use livre::{content::Run, InMemoryDocument};

fn document() -> InMemoryDocument {
    let bytes = include_bytes!("resources/typst-minimal.pdf");
    InMemoryDocument::from_bytes(bytes).unwrap()
}

/// Typst writes its trailer `/ID` as literal strings, with no white space after `<<`.
#[test]
fn typst_document_opens() {
    assert_eq!(document().pages().unwrap().len(), 1);
}

/// Typst shows text with literal strings whose bytes are escaped, `\t`, `\b` and `\f`
/// among them, as in `Tm[(\000\b\000\t)]TJ`.
#[test]
fn typst_runs_are_read() {
    let doc = document();
    let mut text = String::new();

    for page in doc.pages().unwrap().iter() {
        let runs: Vec<Run> = page
            .text(&doc)
            .unwrap()
            .runs()
            .collect::<Result<_, _>>()
            .unwrap();
        for run in runs {
            text.push_str(&run.into_text());
        }
    }

    assert_eq!(text, "Hello from Typst.");
}
