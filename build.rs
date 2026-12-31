//! Puts the icon and file details into the `.exe`.

fn main() {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "TFT Live")
        .set("FileDescription", "TFT Live")
        .compile()
        .expect("cannot embed the icon");
}
