//! Prints what is wrong with the paragraph and claim numbering of okra text files
//! (`patent::numbering::check`, the check okra runs on every patent document).
//! Usage: numbering_check FILE.txt|FILE.md...
fn main() -> anyhow::Result<()> {
    for f in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&f)?;
        let issues = okra::pipeline::patent::numbering::check(&text);
        let numbers = okra::pipeline::patent::numbering::paragraph_numbers(&text);
        println!("{f}: {} paragraph numbers", numbers.len());
        for i in issues {
            println!("  {i}");
        }
    }
    Ok(())
}
