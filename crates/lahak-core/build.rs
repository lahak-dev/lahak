fn main() {
    println!("cargo:rerun-if-changed=assets-src");
    lahak_assets_build::process_assets("assets-src", "assets");
}
