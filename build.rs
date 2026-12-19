fn main() {
    let config = slint_build::CompilerConfiguration::new()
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
