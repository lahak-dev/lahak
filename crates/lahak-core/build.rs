fn main() {
    println!("cargo:rerun-if-changed=assets-src");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR must be set by Cargo");
    lahak_assets_build::process_assets("assets-src", format!("{out_dir}/assets"));
}
