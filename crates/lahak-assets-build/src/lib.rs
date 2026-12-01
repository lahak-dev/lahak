#![warn(missing_docs)]

//! Build-time asset processing for Lahak applications.
//!
//! [`process_assets`] minifies CSS, gzip-compresses CSS and JavaScript, and
//! copies the resulting files into a directory that can be embedded with
//! `rust-embed`. Call it from a package build script.

use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{copy, Cursor, Write},
    path::{Path, PathBuf},
};

use flate2::{write::GzEncoder, Compression};
use lightningcss::{
    printer::PrinterOptions,
    stylesheet::{MinifyOptions, ParserOptions, StyleSheet},
    targets::{Features, Targets},
};

/// Process a directory of static assets into the directory embedded by
/// `RustEmbed`. CSS files are minified and gzipped, JavaScript files are copied
/// as supplied and gzipped, and other files are copied unchanged.
///
/// Both paths are relative to the current package directory unless absolute.
/// The output directory is treated as generated output; stale files are
/// removed before processing, except `.gitkeep` placeholders.
pub fn process_assets(source: impl AsRef<Path>, output: impl AsRef<Path>) {
    let source = source.as_ref();
    let output = output.as_ref();
    if !source.is_dir() {
        panic!(
            "asset source directory does not exist: {}",
            source.display()
        );
    }

    clear_generated_output(output);
    process_directory(source, source, output);
}

fn clear_generated_output(output: &Path) {
    fn clear_directory(directory: &Path) {
        let entries = fs::read_dir(directory)
            .unwrap_or_else(|error| panic!("could not read {}: {error}", directory.display()));
        for entry in entries {
            let path = entry.unwrap().path();
            if path.file_name() == Some(OsStr::new(".gitkeep")) {
                continue;
            }
            if path.is_dir() {
                clear_directory(&path);
            } else {
                fs::remove_file(&path)
                    .unwrap_or_else(|error| panic!("could not remove {}: {error}", path.display()));
            }
        }
    }

    fs::create_dir_all(output)
        .unwrap_or_else(|error| panic!("could not create {}: {error}", output.display()));
    clear_directory(output);
}

fn process_directory(source_root: &Path, directory: &Path, output_root: &Path) {
    let mut entries = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", directory.display()))
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            process_directory(source_root, &path, output_root);
        } else if path.is_file() {
            process_asset(source_root, &path, output_root);
        }
    }
}

fn process_asset(source_root: &Path, path: &Path, output_root: &Path) {
    let relative_path = path.strip_prefix(source_root).unwrap();
    let is_css = path.extension() == Some(OsStr::new("css"));
    let is_js = path.extension() == Some(OsStr::new("js"));
    let output_relative = if is_css {
        prepend_ext("min", relative_path)
    } else {
        relative_path.to_owned()
    };
    let target_path = output_root.join(output_relative);
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|error| panic!("could not create {}: {error}", parent.display()));
    }

    if is_css {
        let content = fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
        let mut css = StyleSheet::parse(&content, ParserOptions::default())
            .unwrap_or_else(|error| panic!("could not parse {}: {error}", path.display()));
        css.minify(MinifyOptions::default())
            .unwrap_or_else(|error| panic!("could not minify {}: {error}", path.display()));
        let minified = css
            .to_css(PrinterOptions {
                minify: true,
                targets: Targets {
                    include: Features::Nesting,
                    ..Default::default()
                },
                ..Default::default()
            })
            .unwrap_or_else(|error| panic!("could not print {}: {error}", path.display()));
        write_asset(minified.code.as_bytes(), &target_path);
        compress_asset(minified.code.as_bytes(), &target_path);
    } else {
        let content = fs::read(path)
            .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
        write_asset(&content, &target_path);
        if is_js {
            compress_asset(&content, &target_path);
        }
    }
}

fn write_asset(content: &[u8], target_path: &Path) {
    let mut target = fs::File::create(target_path)
        .unwrap_or_else(|error| panic!("could not create {}: {error}", target_path.display()));
    target
        .write_all(content)
        .unwrap_or_else(|error| panic!("could not write {}: {error}", target_path.display()));
}

fn compress_asset(content: &[u8], target_path: &Path) {
    let compressed_path = append_ext("gz", target_path);
    let target = fs::File::create(&compressed_path)
        .unwrap_or_else(|error| panic!("could not create {}: {error}", compressed_path.display()));
    let mut encoder = GzEncoder::new(target, Compression::best());
    let mut content = Cursor::new(content);
    copy(&mut content, &mut encoder).unwrap();
    encoder.finish().unwrap();
}

fn prepend_ext(ext: impl AsRef<OsStr>, path: &Path) -> PathBuf {
    let mut parent: PathBuf = path.parent().unwrap_or_else(|| Path::new("")).to_owned();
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

fn append_ext(ext: impl AsRef<OsStr>, path: &Path) -> PathBuf {
    let mut os_string: OsString = path.into();
    os_string.push(".");
    os_string.push(ext.as_ref());
    os_string.into()
}
