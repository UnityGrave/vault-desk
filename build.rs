fn main() {
    let cfg = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", cfg).expect("the window layout should compile");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("ui/app.ico");
        r.set("FileDescription", "Vault Desk");
        r.set("ProductName", "Vault Desk");
        r.compile().expect("the icon and version info should compile");
    }
}
