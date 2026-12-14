fn main() {
    let windows =
        tauri_build::WindowsAttributes::new().append_rc_content(include_str!("src/setup.rc"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("could not build the desktop resources");
}
