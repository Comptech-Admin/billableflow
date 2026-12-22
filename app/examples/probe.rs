//! Prints what the reminder can see on this PC: `cargo run --example probe`.
#[path = "../src/cad.rs"]
mod cad;
fn main() {
    let set = std::env::args().nth(1);
    if let Some(v) = &set {
        println!("set {:?}", cad::set_starts_with_windows(v == "on"));
    }
    println!("in use: {:?}\nopen: {:?}\nstarts with Windows: {}", cad::in_use(), cad::open_programs(), cad::starts_with_windows());
}
