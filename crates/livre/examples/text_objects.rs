use livre::{content::Run, InMemoryDocument};

fn main() -> livre::Result<()> {
    let paths = &[
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/resources/text.pdf"),
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/resources/letter.pdf"),
    ];

    for path in paths {
        let bytes = std::fs::read(path).expect("the fixtures are part of the repository");
        let doc = InMemoryDocument::from_bytes(&bytes)?;

        for page in doc.pages()? {
            let text = page.text(&doc)?;
            let mut objects = text.text_objects();

            while let Some(stream) = objects.next_object()? {
                println!("NEW TEXT OBJECT");
                for Run { start, text, .. } in stream {
                    println!("- {:?} {:?}", start, text);
                }
                println!("END TEXT OBJECT");
                println!();
            }
        }
    }

    Ok(())
}
