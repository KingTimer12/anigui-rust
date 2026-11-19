fn main() {
    println!("cargo:rerun-if-changed=assets/anigui.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir");
        let mut res = winresource::WindowsResource::new();
        res.set_icon(&format!("{dir}/assets/anigui.ico"));
        if let Err(e) = res.compile() {
            // Ícone é cosmético: não derruba o build se faltar rc.exe.
            println!("cargo:warning=icone do exe nao aplicado: {e}");
        }
    }
}
