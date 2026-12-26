fn main() {
    println!("cargo:rerun-if-changed=../../Web/dist");
    println!("cargo:rerun-if-changed=../../Web/dist/index.html");
    tauri_build::build()
}
