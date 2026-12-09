#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=assets/brand/CosmicTile.ico");
    println!("cargo:rerun-if-changed=src/platform/update_prompt.rc");
    winresource::WindowsResource::new()
        .set_icon("assets/brand/CosmicTile.ico")
        .set("ProductName", "CosmicTile")
        .set("FileDescription", "CosmicTile window manager")
        .set("OriginalFilename", "WindowsCosmicTile.exe")
        .add_toolkit_include(true)
        .append_rc_content(include_str!("src/platform/update_prompt.rc"))
        .compile()
        .expect("Failed to compile CosmicTile resources");
}

// Cross-target cargo check on non-Windows hosts validates code only. The native
// Windows CI builds compile and verify the actual icon resource on both CPUs.
#[cfg(not(windows))]
fn main() {
    println!("cargo:rerun-if-changed=assets/brand/CosmicTile.ico");
}
