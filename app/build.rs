fn main() {
    // The screens are built into the program, so rebuild when they change.
    println!("cargo:rerun-if-changed=../ui");
    tauri_build::build()
}
