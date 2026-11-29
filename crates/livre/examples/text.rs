use livre::{
    content::operators::{text::TextOperator, Operator},
    InMemoryDocument,
};

fn main() -> livre::Result<()> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/resources/letter.pdf");
    let bytes = std::fs::read(path).expect("the fixture is part of the repository");
    let doc = InMemoryDocument::from_bytes(&bytes)?;

    for page in doc.pages()? {
        let text = page.text(&doc)?;
        let mut operators = text.operators();

        for operator in &mut operators {
            match operator {
                Operator::BeginText(_) => println!(),
                Operator::Text(TextOperator::TextShowingOperator(v)) => print!("{v}"),
                _ => {}
            }
        }

        operators.finish()?;
    }

    Ok(())
}
