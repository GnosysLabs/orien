fn main() {
    tauri_build::try_build(tauri_build::Attributes::new())
        .expect("could not build the desktop resources");
}
