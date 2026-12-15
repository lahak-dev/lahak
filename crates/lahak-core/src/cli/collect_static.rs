use std::{
    borrow::Cow,
    collections::BTreeMap,
    error::Error,
    fs, io,
    path::{Component, Path, PathBuf},
};

use crate::app::AppRegistration;

use crate::static_assets::CoreAssets;

type AssetEntries = BTreeMap<PathBuf, Cow<'static, [u8]>>;

/// Copy the registered static assets into a directory matching their URL paths.
///
/// In dry-run mode this only prints the planned writes and does not touch the
/// destination directory.
pub fn collect_static(
    registrations: &[AppRegistration],
    output_dir: &Path,
    dry_run: bool,
) -> Result<usize, Box<dyn Error>> {
    let assets = collect_asset_entries(registrations)?;

    for (relative_path, contents) in &assets {
        let destination = output_dir.join(relative_path);
        if dry_run {
            println!("Would write {}", destination.display());
        } else {
            let parent = destination.parent().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "asset destination has no parent",
                )
            })?;
            fs::create_dir_all(parent)?;
            fs::write(&destination, contents.as_ref())?;
            println!("Collected {}", destination.display());
        }
    }

    if dry_run {
        println!(
            "Would collect {} assets into {}",
            assets.len(),
            output_dir.display()
        );
    } else {
        println!(
            "Collected {} assets into {}",
            assets.len(),
            output_dir.display()
        );
    }

    Ok(assets.len())
}

fn collect_asset_entries(
    registrations: &[AppRegistration],
) -> Result<AssetEntries, Box<dyn Error>> {
    let mut assets = BTreeMap::new();

    for asset_path in CoreAssets::iter() {
        let asset_path = asset_path.into_owned();
        if let Some(asset) = CoreAssets::get(&asset_path) {
            insert_asset(&mut assets, &asset_path, asset.data)?;
        }
    }

    for app in registrations {
        for (namespace, provider) in app
            .static_assets()
            .map(|provider| (app.id(), provider))
            .into_iter()
            .chain(
                app.named_static_assets()
                    .iter()
                    .map(|(namespace, provider)| (namespace.as_str(), provider)),
            )
        {
            for asset_path in provider.paths() {
                let relative_path = safe_relative_path(&asset_path)?;
                let destination_path = PathBuf::from("static").join(namespace).join(relative_path);
                if let Some(asset) = provider.get(&asset_path) {
                    insert_asset(&mut assets, &destination_path, asset.data)?;
                }
            }
        }
    }

    Ok(assets)
}

fn insert_asset(
    assets: &mut AssetEntries,
    path: impl AsRef<Path>,
    contents: Cow<'static, [u8]>,
) -> Result<(), Box<dyn Error>> {
    let path = safe_relative_path(path.as_ref().to_str().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "asset path is not valid UTF-8")
    })?)?;

    // `.gitkeep` only reserves generated directories in the source checkout;
    // it is not an asset to export.
    if path.file_name().is_some_and(|name| name == ".gitkeep") {
        return Ok(());
    }

    if assets.insert(path.clone(), contents).is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("multiple assets map to `{}`", path.display()),
        )
        .into());
    }

    Ok(())
}

fn safe_relative_path(path: &str) -> Result<PathBuf, Box<dyn Error>> {
    let path = Path::new(path);
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid static asset path `{}`", path.display()),
        )
        .into());
    }

    Ok(path.to_owned())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::collect_static;

    fn destination() -> std::path::PathBuf {
        use std::time::{SystemTime, UNIX_EPOCH};

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("lahak-static-{}-{nonce}", std::process::id()))
    }

    #[test]
    fn dry_run_does_not_create_the_destination() {
        let destination = destination();

        let result = collect_static(&[], &destination, true).unwrap();

        assert!(result > 0);
        assert!(!destination.exists());
    }

    #[test]
    fn collected_paths_preserve_shared_asset_urls() {
        let destination = destination();

        collect_static(&[], &destination, false).unwrap();

        assert!(destination.join("css/main.min.css").is_file());
        assert!(destination.join("css/main.min.css.gz").is_file());
        fs::remove_dir_all(destination).unwrap();
    }
}
