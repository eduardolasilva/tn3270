//! Windows: embute o ícone e a informação de versão no .exe (ignorado nos outros sistemas).

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/windows/tn3270.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../packaging/windows/tn3270.ico");
    res.set("ProductName", "TN3270 Terminal Emulator");
    res.set("FileDescription", env!("CARGO_PKG_DESCRIPTION"));
    res.set("LegalCopyright", "Eduardo Silva");
    if let Err(e) = res.compile() {
        // Sem rc.exe (Windows SDK) o programa funciona na mesma, apenas sem ícone no .exe
        println!("cargo:warning=Windows resources not embedded: {e}");
    }
}
