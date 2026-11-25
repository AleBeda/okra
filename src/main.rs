use clap::Parser;
use ocrauto::version::LONG_VERSION;

#[derive(Parser)]
#[command(name = "ocrauto", version = LONG_VERSION, about)]
struct Cli {}

fn main() {
    let _cli = Cli::parse();
    println!("ocrauto {LONG_VERSION}");
}
