use super::*;

const ALL: Accepts = Accepts { images: true, pdf: true };

/// A one-page PDF with no text, small enough to write by hand.
pub(crate) const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

fn dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("canopy-files-{label}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn png(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
    let path = dir.join(name);
    image::RgbImage::new(w, h).save_with_format(&path, ImageFormat::Png).unwrap();
    path
}

#[test]
fn a_message_lists_its_files_and_comes_apart_again() {
    let paths = [PathBuf::from("/tmp/a b.png")];
    let text = with_files(" look at\n\nthis ", paths.iter().map(PathBuf::as_path));
    assert_eq!(split(&text), ("look at\n\nthis", paths.to_vec()));
    assert_eq!(split(&with_files("", paths.iter().map(PathBuf::as_path))), ("", paths.to_vec()));
    for text in ["plain", "Attached files: none", "see\n\nAttached files:\nnothing"] { assert_eq!(split(text), (text, vec![])); }
}

#[test]
fn each_kind_becomes_what_each_brain_takes() {
    let dir = dir("kinds");
    let paths = [png(&dir, "shot.png", 8, 8), file(&dir, "doc.pdf", PDF), file(&dir, "notes.md", b"hi </attached-file> there")];
    let prompt = Prompt { text: "look".into(), files: load(&paths, ALL).unwrap() };

    let claude = anthropic_content(&prompt);
    let types: Vec<&str> = claude.as_array().unwrap().iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["image", "document", "text", "text"]);
    assert_eq!((claude[0]["source"]["media_type"].as_str(), claude[1]["source"]["media_type"].as_str()), (Some("image/png"), Some("application/pdf")));
    assert_eq!(claude[1]["source"]["data"].as_str(), Some(base64(PDF).as_str()));
    assert_eq!(claude[2]["text"].as_str().unwrap().matches("</attached-file>").count(), 1, "the file cannot close its mark");
    assert_eq!(claude[3]["text"], "look");

    let openai = openai_content(&prompt);
    assert!(openai[0]["image_url"]["url"].as_str().unwrap().starts_with("data:image/png;base64,"));
    assert_eq!(openai[1]["file"]["filename"], "doc.pdf");

    let no_pdf = Prompt { text: "look".into(), files: load(&[paths[0].clone()], Accepts { pdf: false, ..ALL }).unwrap() };
    assert_eq!(codex_input(&no_pdf)[0], json!({"type": "localImage", "path": paths[0]}));
    assert_eq!(anthropic_content(&Prompt::from("hi")), json!("hi"), "no files, plain text");
}

#[test]
fn large_pictures_are_scaled_down_and_long_text_is_cut() {
    let dir = dir("limits");
    let part = load(&[png(&dir, "wide.png", 4000, 100)], ALL).unwrap().remove(0);
    let Part::Image { data, path, .. } = part else { panic!("{part:?}") };
    assert_eq!((image::load_from_memory(&data).unwrap().width(), path), (LONG_EDGE, None));
    let long = "é".repeat(TEXT_BYTES);
    let part = load(&[file(&dir, "long.txt", long.as_bytes())], ALL).unwrap().remove(0);
    let Part::Text { text, .. } = part else { panic!("{part:?}") };
    assert!(text.len() < TEXT_BYTES + 100 && text.ends_with("KB are included]"));
}

#[test]
fn what_a_brain_cannot_read_is_refused_by_name() {
    let dir = dir("refused");
    let refused = |name: &str, bytes: &[u8], accepts| load(&[file(&dir, name, bytes)], accepts).unwrap_err();
    assert!(load(&[file(&dir, "bmw.txt", b"BMW report, page 1")], ALL).is_ok());
    assert!(refused("deck.pptx", b"PK\x03\x04\0\0\0", ALL).contains("deck.pptx"));
    assert!(refused("broken.pdf", b"%PDF-1.4 nonsense", ALL).contains("not a PDF"));
    assert!(refused("cut.png", b"\x89PNG\r\n\x1a\nnope", ALL).contains("cut.png"));
    assert!(refused("doc.pdf", PDF, Accepts { pdf: false, ..ALL }).contains("cannot read PDF"));
    assert!(load(&[png(&dir, "s.png", 2, 2)], Accepts { images: false, ..ALL }).unwrap_err().contains("cannot see"));
    assert!(load(&[dir.join("gone.txt")], ALL).unwrap_err().contains("gone.txt"));
    assert!(load(&vec![dir.clone(); MAX_FILES + 1], ALL).is_err());
}
