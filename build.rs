fn main() {
    // Keep the original artwork in the source tree and embed only a display-sized copy.
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let banner = image::open("assets/ahri.png")
        .expect("Ahri banner")
        .resize(1440, 480, image::imageops::FilterType::Lanczos3)
        .into_rgb8();
    let file = std::fs::File::create(out.join("ahri-banner.jpg")).unwrap();
    image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 94)
        .encode_image(&banner)
        .unwrap();
    let config = slint_build::CompilerConfiguration::new()
        .with_include_paths(vec![out])
        .with_style("fluent".into())
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config("ui/app.slint", config).unwrap();
    let mut resources = winresource::WindowsResource::new();
    resources
        .set_icon("assets/original.ico")
        .set("FileDescription", "League Profile Tool")
        .set("ProductName", "League Profile Tool")
        .compile()
        .unwrap();
    println!("cargo:rerun-if-changed=assets");
}
