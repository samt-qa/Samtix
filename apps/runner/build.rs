//! Embeds the Samtix icon and version information into `samtix.exe`
//! (the Tauri apps get theirs from `tauri-build`).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../settings/src-tauri/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../settings/src-tauri/icons/icon.ico")
        .set("ProductName", "Samtix")
        .set("FileDescription", "Samtix")
        .set("CompanyName", "Samt Software Solutions")
        .set(
            "LegalCopyright",
            "Copyright (c) Samt Software Solutions and Samtix contributors. MIT License.",
        )
        .set("OriginalFilename", "samtix.exe");
    if let Err(e) = res.compile() {
        // A missing resource compiler must not break `cargo build`: warn and
        // ship without the icon (release builds run in CI, where it exists).
        println!("cargo:warning=could not embed the Windows icon: {e}");
    }
}
