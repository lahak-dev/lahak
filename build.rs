use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{copy, Cursor, Write},
    path::{Path, PathBuf},
    str::FromStr,
};

use flate2::{write::GzEncoder, Compression};
use lightningcss::{
    printer::PrinterOptions,
    stylesheet::{MinifyOptions, ParserOptions, StyleSheet},
    targets::{Features, Targets},
};

fn main() {
    println!("cargo:rerun-if-changed=locales");
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=templates");
    println!("cargo:rerun-if-changed=assets-src");
    minify_and_compress_css();
    compress_js();
}

fn minify_and_compress_css() {
    fs::create_dir_all("./assets/css").unwrap();
    fs::read_dir("./assets-src/css/")
        .unwrap()
        .filter(|entry| entry.is_ok() && entry.as_ref().unwrap().path().is_file())
        .map(|entry| entry.unwrap().path())
        .for_each(|path| {
            let content = fs::read_to_string(&path).unwrap();
            let mut css = StyleSheet::parse(&content, ParserOptions::default()).unwrap();
            css.minify(MinifyOptions::default()).unwrap();
            let minified = css
                .to_css(PrinterOptions {
                    minify: true,
                    targets: Targets {
                        include: Features::Nesting,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .unwrap();
            let base = prepend_ext("min", path.strip_prefix("./assets-src").unwrap());
            let mut target_path = PathBuf::from_str("./assets").unwrap();
            target_path.push(base);
            let mut target = fs::File::create(&target_path).unwrap();
            let content = minified.code.as_bytes();
            target.write_all(content).unwrap();
            compress_asset(content, &target_path);
        })
}

fn compress_js() {
    fs::create_dir_all("./assets/js").unwrap();
    fs::read_dir("./assets-src/js/")
        .unwrap()
        .filter(|entry| entry.is_ok() && entry.as_ref().unwrap().path().is_file())
        .map(|entry| entry.unwrap().path())
        .for_each(|path| {
            let content = fs::read(&path).unwrap();
            let base = path.strip_prefix("./assets-src").unwrap();
            let mut target_path = PathBuf::from_str("./assets").unwrap();
            target_path.push(base);
            let mut target = fs::File::create(&target_path).unwrap();
            target.write_all(&content).unwrap();
            compress_asset(&content, &target_path);
        })
}

fn compress_asset(content: &[u8], target_path: &PathBuf) {
    let target_enc = append_ext("gz", target_path);
    let target = fs::File::create(target_enc).unwrap();
    let mut enc = GzEncoder::new(target, Compression::best());
    let mut content = Cursor::new(content);
    copy(&mut content, &mut enc).unwrap();
    enc.finish().unwrap();
}

pub fn prepend_ext(ext: impl AsRef<OsStr>, path: &Path) -> PathBuf {
    let mut parent: PathBuf = path.parent().unwrap().to_owned();
    let stem = path.file_stem().unwrap();
    let orig_ext = path.extension();
    parent.push(stem);
    let mut parent_string: OsString = parent.into();
    parent_string.push(".");
    parent_string.push(ext.as_ref());
    if let Some(ext) = orig_ext {
        parent_string.push(".");
        parent_string.push(ext);
    }

    parent_string.into()
}

pub fn append_ext(ext: impl AsRef<OsStr>, path: &PathBuf) -> PathBuf {
    let mut os_string: OsString = path.into();
    os_string.push(".");
    os_string.push(ext.as_ref());
    os_string.into()
}
