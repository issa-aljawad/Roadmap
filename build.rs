// Gives roadmap.exe its icon and version info. The icon is data/icon.ico: data/icon.svg
// drawn at each size Windows uses, from 16 to 256.
// Also puts the themes' fonts next to roadmap.exe, where its buttons and menus read them
// (the canvas has them built in).

//
// On other systems there's nothing to add: fonts and icon are all built in.

fn main() {
    println!("cargo:rustc-check-cfg=cfg(winui)");
    println!("cargo:rerun-if-changed=build.rs");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if windows && std::env::var_os("CARGO_FEATURE_PORTABLE").is_none() {
        println!("cargo:rustc-cfg=winui");
        beside_exe();
    }
}

fn beside_exe() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    // OUT_DIR is somewhere under target/<profile>/build.
    let build = out.ancestors().find(|p| p.ends_with("build")).unwrap();
    let fonts = build.with_file_name("fonts");
    println!("cargo:rerun-if-changed=data/fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    for f in std::fs::read_dir(root.join("data/fonts"))
        .unwrap()
        .flatten()
    {
        // (A copy in use by a running app is left alone.)
        let _ = std::fs::copy(f.path(), fonts.join(f.file_name()));
    }

    #[cfg(feature = "self-contained")]
    windows_reactor_setup::as_self_contained();

    let icon = root.join("data/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());

    let mut res = winresource::WindowsResource::new();
    res.set_icon(icon.to_str().unwrap());
    res.set("ProductName", "Roadmap");
    res.set("FileDescription", "Roadmap");
    if let Err(e) = res.compile() {
        println!("cargo:warning=no icon resource: {e}");
    }
}
