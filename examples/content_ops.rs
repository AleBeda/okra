//! Debug view: a page's content stream operators (decoded with lopdf).
//! Usage: cargo run --example content_ops -- FILE.pdf PAGE
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let doc = lopdf::Document::load(&a[0])?;
    let id = *doc.get_pages().get(&a[1].parse()?).unwrap();
    let content = lopdf::content::Content::decode(&doc.get_page_content(id))?;
    for op in content.operations {
        println!("{} {:?}", op.operator, op.operands);
    }
    Ok(())
}
