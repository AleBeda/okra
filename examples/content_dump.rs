//! Trial tool: prints the content operations of one page (lopdf), for looking at how text
//! is laid out. Usage: content_dump FILE.pdf PAGE [MAX]
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let doc = lopdf::Document::load(&a[0])?;
    let page = *doc.get_pages().get(&a[1].parse()?).unwrap();
    let content = lopdf::content::Content::decode(&doc.get_page_content(page))?;
    let max: usize = a.get(2).map_or(200, |m| m.parse().unwrap());
    for op in content.operations.iter().take(max) {
        let args: Vec<String> = op
            .operands
            .iter()
            .map(|o| format!("{o:?}").chars().take(40).collect())
            .collect();
        println!("{} {}", args.join(" "), op.operator);
    }
    Ok(())
}
