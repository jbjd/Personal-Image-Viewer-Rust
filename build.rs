use std::env;

fn main() {
    #[cfg(all(windows, target_env = "msvc"))]
    {
        println!("cargo:rustc-link-arg=/NODEFAULTLIB:libcmt.lib");
        println!("cargo:rustc-link-arg=/NODEFAULTLIB:libcmtd.lib");
    }

    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        println!("cargo:rerun-if-changed=icon/icon.ico");

        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("icon/icon.ico");
        resource.compile().unwrap();
    }
}
