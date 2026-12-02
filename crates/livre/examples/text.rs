use livre::InMemoryDocument;

fn main() -> livre::Result<()> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/resources/letter.pdf");
    let bytes = std::fs::read(path).expect("the fixture is part of the repository");
    let doc = InMemoryDocument::from_bytes(&bytes)?;

    for page in doc.pages()? {
        let mut text_object = None;

        for run in page.text(&doc)?.runs() {
            let run = run?;

            // One line per text object, as the content groups its strings.
            if text_object.is_some_and(|ordinal| ordinal != run.text_object()) {
                println!();
            }
            text_object = Some(run.text_object());

            print!("{}", run.text());
        }

        println!();
    }

    Ok(())
}
