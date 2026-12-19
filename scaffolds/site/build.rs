use std::{env, fs, path::Path};

fn main() {
    let out_dir = env::var("OUT_DIR").expect("OUT_DIR must be set by Cargo");
    let out_dir = Path::new(&out_dir);

    println!("cargo:rerun-if-changed=assets-src");
    lahak_assets_build::process_assets("assets-src", out_dir.join("site-assets"));

    println!("cargo:rerun-if-changed=src/apps");
    let apps_dir = Path::new("src/apps");
    let mut apps = fs::read_dir(apps_dir)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", apps_dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    apps.sort();

    for app_dir in apps {
        let assets_src = app_dir.join("assets-src");
        if !assets_src.is_dir() {
            continue;
        }
        let Some(app_name) = app_dir.file_name() else {
            continue;
        };
        lahak_assets_build::process_assets(&assets_src, out_dir.join("app-assets").join(app_name));
    }
}
