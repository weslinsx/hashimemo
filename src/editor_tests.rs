use crate::editor::{markdown, parse, parse_inline};

#[test]
fn inline_markers_roundtrip() {
    let runs = parse_inline("a **b** c *d* e ~~f~~ <u>g</u> `h`");
    let text: String = runs.iter().map(|run| run.text.clone()).collect();
    assert_eq!(text, "a b c d e f g h");
    assert!(runs.iter().any(|run| run.text == "b" && run.marks.bold));
    assert!(runs.iter().any(|run| run.text == "d" && run.marks.italic));
    assert!(runs.iter().any(|run| run.text == "f" && run.marks.strike));
    assert!(runs.iter().any(|run| run.text == "g" && run.marks.underline));
    assert!(runs.iter().any(|run| run.text == "h" && run.marks.code));
}

#[test]
fn doc_roundtrip() {
    let body = "# Titulo\n\nParagrafo **forte** e *leve*.\n\n- item\n- [x] feito\n\n> citacao\n\n```rust\nfn main() {}\n```";
    let doc = parse(body);
    let once = markdown(&doc);
    let again = parse(&once);
    assert_eq!(once, markdown(&again));
}

#[test]
fn consecutive_images_get_an_editable_paragraph() {
    let doc = parse("![a](../media/a.png)\n\n![b](../media/b.png)");
    assert_eq!(doc.blocks.len(), 3);
    assert!(doc.blocks[0].image.is_some());
    assert!(doc.blocks[1].image.is_none());
    assert!(doc.blocks[1].runs.is_empty());
    assert!(doc.blocks[2].image.is_some());
    let once = markdown(&doc);
    let again = parse(&once);
    assert_eq!(again.blocks.len(), 3);
    assert!(again.blocks[1].image.is_none());
    assert_eq!(once, markdown(&again));
}

#[test]
fn hard_break_roundtrip() {
    let body = "linha um\\\nlinha dois";
    let doc = parse(body);
    let once = markdown(&doc);
    assert_eq!(once, body);
    let again = parse(&once);
    assert_eq!(once, markdown(&again));
}

#[test]
fn undo_redo_texto() {
    let mut ed = crate::editor::Editor::new("abc");
    let before = ed.markdown();
    ed.insert("X");
    assert_ne!(ed.markdown(), before);
    ed.undo();
    assert_eq!(ed.markdown(), before);
    ed.redo();
    assert_ne!(ed.markdown(), before);
}

#[test]
fn backspace_apaga_imagem() {
    let mut ed = crate::editor::Editor::new("");
    ed.insert_image("../media/teste.png", "teste");
    assert!(ed.markdown().contains("![teste](../media/teste.png)"));
    ed.backspace();
    assert!(!ed.markdown().contains("![teste](../media/teste.png)"), "md={}", ed.markdown());
    ed.undo();
    assert!(ed.markdown().contains("![teste](../media/teste.png)"));
}

#[test]
fn delete_apaga_imagem() {
    let mut ed = crate::editor::Editor::new("![teste](../media/teste.png)\n\ntexto");
    ed.delete();
    assert!(!ed.markdown().contains("![teste](../media/teste.png)"), "md={}", ed.markdown());
}
