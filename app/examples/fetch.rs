//! Shows what the update check gets on this PC: `cargo run --example fetch [address]`.
#[path = "../src/download.rs"]
#[allow(dead_code)]
mod download;
fn main() {
    let url = std::env::args().nth(1).unwrap_or_else(download::page);
    match download::get(&url, 1 << 20) {
        Ok(b) => println!("{} bytes from {url}", b.len()),
        Err(e) => println!("{e}"),
    }
}
