fn main() {
    println!("cargo:rerun-if-changed=assets");
    let mut res = winresource::WindowsResource::new();
    res.set_icon_with_id("assets/on.ico", "1")
        .set_icon_with_id("assets/off.ico", "2")
        .set("ProductName", "HDR Sundown")
        .set("FileDescription", "HDR Sundown")
        .set_manifest_file("assets/app.manifest");
    res.compile().expect("could not embed the icons and manifest");
}
