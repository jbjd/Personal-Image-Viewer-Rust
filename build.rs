use std::env;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        println!("cargo:rerun-if-changed=icon/icon.ico");

        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("icon/icon.ico");
        resource.compile().unwrap();
    }
}
