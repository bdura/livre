use livre_wasm::{
    analyze, Analysis, Character, Document, FontKind, Page, Point, Rect, Run, Stage, StageError,
};

const TEXT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/text.pdf"
));
const LETTER: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/letter.pdf"
));
const TEXT_XREF_STREAM: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/text-xref-stream.pdf"
));
/// `text.pdf` encrypted with AES-128 by qpdf, empty user password.
const TEXT_AES_128: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/text-aes-128.pdf"
));
/// Text state set outside or before `BT`, carried into later text objects.
const FONT_BEFORE_BT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/font-before-bt.pdf"
));
/// Helvetica with explicit widths: a kerned `TJ`, `Tc`, `Tw` and `Tz`, and a `Td` after a `TJ`.
const KERNED: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/kerned.pdf"
));
/// The expected runs of `kerned.pdf`: `x y end_x end_y (text)` per line, `#` lines aside.
const KERNED_RUNS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/kerned.txt"
));
/// One font per decoding route: standard encoding with AFM widths, `/Differences`,
/// `/ToUnicode` over `WinAnsiEncoding`, and the built-in Symbol table.
const ENCODINGS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/encodings.pdf"
));
/// Three `Type0` fonts: `Identity-H` with `/W`, an embedded CMap mixing one- and two-byte
/// codes, and `Identity-V` with `/W2` on a second page.
const COMPOSITE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../livre/tests/resources/composite.pdf"
));

/// The checks every fixture passes: a clean parse of `page_count` pages with a media box
/// each, and at least one shown string on the first page.
fn assert_clean(analysis: &Analysis, page_count: usize) {
    assert_eq!(analysis.document, None);
    assert_eq!(analysis.pages.len(), page_count);

    for page in &analysis.pages {
        assert_eq!(page.error, None, "page {}", page.index);
        assert!(!page.media_box_defaulted, "page {}", page.index);
    }

    let first = &analysis.pages[0];
    let run = first.runs.first().expect("the first page shows some text");

    assert!(!run.bytes.is_empty());
    assert_eq!(run.bytes.len() % 2, 0);
    assert!(run
        .bytes
        .chars()
        .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
}

fn first_page_runs(analysis: &Analysis) -> Vec<&Run> {
    analysis.pages[0].runs.iter().collect()
}

/// The runs of `page` grouped by text object, each group in stream order.
fn text_objects(page: &Page) -> Vec<Vec<&Run>> {
    let mut objects: Vec<Vec<&Run>> = Vec::new();
    for run in &page.runs {
        match objects.last_mut() {
            Some(object) if object[0].text_object == run.text_object => object.push(run),
            _ => objects.push(vec![run]),
        }
    }
    objects
}

#[test]
fn text_pdf_parses_without_errors() {
    let analysis = analyze(TEXT);
    assert_clean(&analysis, 1);

    // The first word, one run per glyph in an `Identity-H` font with a `/ToUnicode`.
    let word: String = text_objects(&analysis.pages[0])[0]
        .iter()
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(word, "Longtemps,");
}

#[test]
fn letter_pdf_parses_without_errors() {
    let analysis = analyze(LETTER);
    assert_clean(&analysis, 1);

    // Text object 42 is the first to show words, in a `WinAnsiEncoding` TrueType font.
    let words: String = text_objects(&analysis.pages[0])[42]
        .iter()
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(words, "Groupe Hospitalier Henri Mondor");
}

#[test]
fn xref_stream_pdf_parses_without_errors() {
    let analysis = analyze(TEXT_XREF_STREAM);
    assert_clean(&analysis, 1);
    assert_eq!(first_page_runs(&analysis), first_page_runs(&analyze(TEXT)));
}

/// The runs of every page.
fn all_runs(analysis: &Analysis) -> Vec<&Run> {
    analysis.pages.iter().flat_map(|page| &page.runs).collect()
}

#[test]
fn aes_128_pdf_decrypts_like_text_pdf() {
    let analysis = analyze(TEXT_AES_128);
    assert_eq!(analysis.document, None);
    let expected = all_runs(&analyze(TEXT)).len();
    assert!(expected > 0);
    assert_eq!(all_runs(&analysis).len(), expected);
}

#[test]
fn font_before_bt_pdf_parses_without_errors() {
    let analysis = analyze(FONT_BEFORE_BT);
    assert_clean(&analysis, 1);

    let objects = text_objects(&analysis.pages[0]);
    assert_eq!(objects.len(), 4);
    assert!(objects.iter().all(|object| object.len() == 1));

    let texts: Vec<&str> = first_page_runs(&analysis)
        .iter()
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(texts, ["first", "second", "big", "small again"]);
}

#[test]
fn kerned_pdf_parses_without_errors() {
    let analysis = analyze(KERNED);
    assert_clean(&analysis, 1);
    assert_eq!(text_objects(&analysis.pages[0]).len(), 4);
}

/// `kerned.pdf` shows several runs in several text objects: the page lists them flat, in
/// the order `kerned.txt` gives, each naming its text object.
#[test]
fn kerned_pdf_runs_are_flat_in_stream_order() {
    let expected: Vec<&str> = KERNED_RUNS
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let open = line.find('(').unwrap();
            &line[open + 1..line.len() - 1]
        })
        .collect();

    let analysis = analyze(KERNED);
    let runs = &analysis.pages[0].runs;
    let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(texts, expected);

    let objects: Vec<usize> = runs.iter().map(|run| run.text_object).collect();
    assert!(
        objects.windows(2).all(|pair| pair[0] <= pair[1]),
        "text objects decrease: {objects:?}"
    );
    assert_eq!(objects, [0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 3]);
}

#[test]
fn encodings_pdf_parses_without_errors() {
    let analysis = analyze(ENCODINGS);
    assert_clean(&analysis, 1);
    assert_eq!(text_objects(&analysis.pages[0]).len(), 4);

    let runs = first_page_runs(&analysis);
    let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(texts, ["Hello", "\u{FB01}Ä—\u{FFFD}", "abcdffF", "αβγ"]);

    let differences = runs[1];
    assert_eq!(differences.characters.len(), 4);
    assert_eq!(differences.bytes, "01020304");
    assert_eq!(differences.characters[3].text, None);
}

#[test]
fn composite_pdf_parses_without_errors() {
    let analysis = analyze(COMPOSITE);
    assert_clean(&analysis, 2);
    assert_eq!(text_objects(&analysis.pages[0]).len(), 3);
    assert_eq!(text_objects(&analysis.pages[1]).len(), 2);

    let texts: Vec<&str> = analysis
        .pages
        .iter()
        .flat_map(|page| &page.runs)
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(texts, ["ABCDE\u{FFFD}", "AあA", "A A", "XY", "YY"]);

    // Page two is vertical: its runs advance downwards, along the same x.
    for run in &analysis.pages[1].runs {
        assert!(run.end.y < run.start.y, "{run:?}");
        assert_eq!(run.end.x, run.start.x, "{run:?}");
    }
    let run = &analysis.pages[0].runs[0];
    assert_eq!(run.font_kind, Some(FontKind::Composite));
}

/// The first text object of `kerned.pdf` is one kerned `TJ` line: its runs advance along
/// the line instead of clustering at its start, and span the width `kerned.txt` expects.
#[test]
fn kerned_pdf_first_line_spreads_across_its_width() {
    // `[x, y, end_x, end_y]` of every expected run.
    let expected: Vec<Vec<f32>> = KERNED_RUNS
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.split(' ')
                .take(4)
                .map(|field| field.parse().unwrap())
                .collect()
        })
        .collect();
    let first_y = expected[0][1];
    let line: Vec<&Vec<f32>> = expected.iter().filter(|run| run[1] == first_y).collect();
    let width = line[line.len() - 1][2] - line[0][0];

    let analysis = analyze(KERNED);
    let runs = &text_objects(&analysis.pages[0])[0];
    assert_eq!(runs.len(), line.len());

    assert!(
        runs.windows(2)
            .all(|pair| pair[0].start.x < pair[1].start.x),
        "x not strictly increasing: {runs:?}"
    );
    let actual = runs[runs.len() - 1].end.x - runs[0].start.x;
    assert!(
        (actual - width).abs() < 1e-2,
        "line width: expected {width}, got {actual}"
    );
}

#[test]
fn kerned_pdf_runs_name_their_font() {
    let analysis = analyze(KERNED);
    let run = &analysis.pages[0].runs[0];

    assert_eq!(run.font, "F1");
    assert_eq!(run.font_kind, Some(FontKind::Simple));
    assert_eq!(run.base_font.as_deref(), Some("Helvetica"));
}

#[test]
fn garbage_is_a_document_error() {
    let analysis = analyze(b"not a pdf");
    assert!(matches!(
        analysis.document,
        Some(StageError {
            stage: Stage::Document,
            ..
        })
    ));
    assert!(analysis.pages.is_empty());
}

#[test]
fn truncated_fixture_is_a_document_error() {
    let analysis = analyze(&LETTER[..LETTER.len() / 2]);
    assert!(matches!(
        analysis.document,
        Some(StageError {
            stage: Stage::Document,
            ..
        })
    ));
    assert!(analysis.pages.is_empty());
}

#[test]
fn run_fields_round_trip_through_json() {
    let analysis = Analysis {
        version: "0.0.0".into(),
        document: None,
        pages: vec![Page {
            index: 0,
            media_box: Rect {
                xmin: 0.0,
                ymin: 0.0,
                xmax: 612.0,
                ymax: 792.0,
            },
            media_box_defaulted: true,
            user_unit: 1.0,
            runs: vec![Run {
                start: Point { x: 1.0, y: 2.0 },
                end: Point { x: 3.0, y: 2.0 },
                font: "F1".into(),
                font_kind: Some(FontKind::Simple),
                base_font: Some("Helvetica".into()),
                size: 12.0,
                up: Point { x: 0.0, y: 12.0 },
                across: Point { x: 12.0, y: 0.0 },
                text: "A".into(),
                bytes: "41".into(),
                characters: vec![Character {
                    code: 65,
                    start: Point { x: 1.0, y: 2.0 },
                    end: Point { x: 3.0, y: 2.0 },
                    text: Some("A".into()),
                }],
                text_object: 0,
            }],
            error: Some(StageError {
                stage: Stage::TextObject,
                message: "IncompleteTextObject".into(),
            }),
        }],
    };

    let json = serde_json::to_string(&analysis).unwrap();

    assert!(json.contains(r#""stage":"text-object""#), "{json}");
    assert!(json.contains(r#""font_kind":"simple""#), "{json}");
    assert!(json.contains(r#""base_font":"Helvetica""#), "{json}");
    for field in [
        "media_box",
        "media_box_defaulted",
        "user_unit",
        "runs",
        "text_object",
        "bytes",
        "characters",
        "code",
        "start",
        "end",
        "up",
        "across",
        "xmin",
    ] {
        assert!(json.contains(&format!("\"{field}\":")), "{field} in {json}");
    }
}

/// A one-page PDF showing `content` with `F1`, a Helvetica with no widths.
fn single_page(content: &str) -> Vec<u8> {
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]\
          /Resources<</Font<</F1 5 0 R>>>>/Contents 4 0 R>>"
            .to_string(),
        format!(
            "<</Length {}>>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_string(),
    ];
    let mut pdf = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let xref = pdf.len();
    pdf += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        pdf += &format!("{offset:010} 00000 n \n");
    }
    pdf += &format!(
        "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    pdf.into_bytes()
}

#[test]
fn run_carries_the_font_size_as_drawn() {
    // `1 Tf` scaled by `Tm`, as many producers write it: the glyphs are 26 tall.
    let analysis = analyze(&single_page(
        "BT /F1 1 Tf 50 Tz 26 0 0 26 70.8 741.7 Tm (Sommaire) Tj ET",
    ));
    assert_eq!(analysis.pages[0].error, None);
    let run = &analysis.pages[0].runs[0];

    assert_eq!(run.size, 1.0);
    assert_eq!(run.up, Point { x: 0.0, y: 26.0 });
    assert_eq!(run.across, Point { x: 13.0, y: 0.0 });
}

/// A one-page-tree document whose trailer carries `encrypt`, an `/Encrypt` value.
fn document_with_encrypt(encrypt: &str) -> String {
    let mut pdf = String::from("%PDF-1.7\n");
    let catalog = pdf.len();
    pdf += "1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n";
    let pages = pdf.len();
    pdf += "2 0 obj\n<</Type/Pages/Kids[]/Count 0>>\nendobj\n";
    let xref = pdf.len();
    pdf += &format!(
        "xref\n0 3\n0000000000 65535 f \n{catalog:010} 00000 n \n{pages:010} 00000 n \n\
         trailer\n<</Size 3/Root 1 0 R{encrypt}>>\nstartxref\n{xref}\n%%EOF\n"
    );
    pdf
}

/// The message of the document-stage error of `pdf`.
fn document_error(pdf: &str) -> String {
    let analysis = analyze(pdf.as_bytes());
    let Some(StageError {
        stage: Stage::Document,
        message,
    }) = analysis.document
    else {
        panic!("a document error");
    };
    message
}

#[test]
fn unsupported_encryption_is_a_document_error_that_says_so() {
    let message = document_error(&document_with_encrypt(
        "/Encrypt<</Filter/Standard/V 5/R 6>>/ID[<00><00>]",
    ));
    assert!(message.contains("encrypted"), "{message}");
    assert!(message.contains("version 5"), "{message}");
}

/// The encryption dictionary must be read to know whether livre can decrypt: one that
/// cannot be found fails the document as unreadable.
#[test]
fn unresolvable_encryption_dictionary_is_a_document_error() {
    document_error(&document_with_encrypt("/Encrypt 9 0 R"));
}

/// Opening reads the page tree only: each page, asked for, reads as `analyze` reads it.
#[test]
fn document_pages_read_as_analyze_reads_them() {
    let document = Document::open(COMPOSITE).unwrap();
    let analysis = analyze(COMPOSITE);

    assert_eq!(document.page_count(), 2);
    for (index, page) in analysis.pages.iter().enumerate() {
        assert_eq!(document.page(index).as_ref(), Some(page));
    }
    assert_eq!(document.page(2), None);
}

#[test]
fn garbage_does_not_open() {
    assert!(matches!(
        Document::open(b"not a pdf"),
        Err(StageError {
            stage: Stage::Document,
            ..
        })
    ));
}
