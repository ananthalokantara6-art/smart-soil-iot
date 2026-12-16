//! Discovery of plugin manifests in a plugin root directory.
//!
//! Supported layouts:
//! - `<root>/<plugin>/plugin.toml` for a single version.
//! - `<root>/<plugin>/<version>/plugin.toml` for side-by-side versions.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use soil_contracts::{ContractError, Result};

use crate::manifest::{ManifestFile, MANIFEST_FILE};
use crate::version::Version;

/// A manifest that could not be accepted, kept so the interface can explain why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rejection {
    /// Path of the offending manifest or directory.
    pub path: PathBuf,
    /// Plugin id, when the manifest could be parsed.
    pub id: Option<String>,
    /// Why it was rejected.
    pub reason: String,
}

type Inspected = std::result::Result<(Version, ManifestFile), Rejection>;

/// Result of scanning a plugin root.
#[derive(Debug, Clone, Default)]
pub struct Discovery {
    /// Valid manifests grouped by plugin id, each list sorted by ascending version.
    pub plugins: BTreeMap<String, Vec<(Version, ManifestFile)>>,
    /// Manifests that failed parsing or validation.
    pub rejected: Vec<Rejection>,
}

impl Discovery {
    /// Manifest of an exact version.
    pub fn find(&self, id: &str, version: Version) -> Option<&ManifestFile> {
        self.plugins
            .get(id)?
            .iter()
            .find(|(v, _)| *v == version)
            .map(|(_, file)| file)
    }

    /// Highest available version of a plugin.
    pub fn latest(&self, id: &str) -> Option<&(Version, ManifestFile)> {
        self.plugins.get(id)?.last()
    }

    /// All available versions of a plugin, ascending.
    pub fn versions(&self, id: &str) -> Vec<Version> {
        self.plugins
            .get(id)
            .map(|list| list.iter().map(|(v, _)| *v).collect())
            .unwrap_or_default()
    }

    /// Returns this discovery with one inspected manifest added.
    fn with(mut self, inspected: Inspected) -> Self {
        match inspected {
            Ok((version, file)) if self.find(&file.manifest.id, version).is_some() => {
                self.rejected.push(Rejection {
                    path: file.path(),
                    id: Some(file.manifest.id.clone()),
                    reason: format!("duplicate version {version} of plugin {}", file.manifest.id),
                });
            }
            Ok((version, file)) => {
                let list = self.plugins.entry(file.manifest.id.clone()).or_default();
                list.push((version, file));
                list.sort_by_key(|(v, _)| *v);
            }
            Err(rejection) => self.rejected.push(rejection),
        }
        self
    }
}

/// Scans `root` and validates every manifest found.
pub fn discover(root: &Path) -> Result<Discovery> {
    Ok(candidate_dirs(root)?
        .iter()
        .map(|dir| inspect(dir))
        .fold(Discovery::default(), Discovery::with))
} // !.Fix.11.Changed

fn inspect(dir: &Path) -> Inspected {
    let reject = |id: Option<String>, error: ContractError| Rejection {
        path: dir.join(MANIFEST_FILE),
        id,
        reason: error.to_string(),
    };
    let file = ManifestFile::read(dir).map_err(|error| reject(None, error))?;
    let version = file
        .manifest
        .validate()
        .and_then(|()| file.manifest.parsed_version())
        .map_err(|error| reject(Some(file.manifest.id.clone()), error))?;
    Ok((version, file))
}

fn candidate_dirs(root: &Path) -> Result<BTreeSet<PathBuf>> {
    let found: Vec<Vec<PathBuf>> = sub_dirs(root)?
        .into_iter()
        .map(manifest_dirs)
        .collect::<Result<_>>()?;
    Ok(found.into_iter().flatten().collect())
}

fn manifest_dirs(plugin_dir: PathBuf) -> Result<Vec<PathBuf>> {
    if has_manifest(&plugin_dir) {
        Ok(vec![plugin_dir])
    } else {
        Ok(sub_dirs(&plugin_dir)?
            .into_iter()
            .filter(|dir| has_manifest(dir))
            .collect())
    }
}

fn has_manifest(dir: &Path) -> bool {
    dir.join(MANIFEST_FILE).is_file()
}

fn sub_dirs(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = std::fs::read_dir(dir).map_err(|error| {
        ContractError::Storage(format!("cannot read {}: {error}", dir.display()))
    })?;
    Ok(entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && !is_hidden_or_build(path))
        .collect())
} // !.Fix.12.Changed

fn is_hidden_or_build(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.') || name == "target" || name == "src")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn manifest(id: &str, version: &str) -> String {
        format!(
            "id = \"{id}\"\nname = \"N\"\nversion = \"{version}\"\nkind = \"analytics\"\nrequires_contracts_major = 0\nlibrary = \"x\"\n"
        )
    }

    #[test]
    fn finds_flat_and_versioned_layouts() {
        let root = TempDir::new("discover");
        root.write("flat/plugin.toml", &manifest("a.flat", "1.0.0"));
        root.write("multi/0.1.0/plugin.toml", &manifest("a.multi", "0.1.0"));
        root.write("multi/0.2.0/plugin.toml", &manifest("a.multi", "0.2.0"));
        root.write("empty/readme.txt", "no manifest");

        let found = discover(root.path()).unwrap();
        assert!(found.rejected.is_empty(), "{:?}", found.rejected);
        assert_eq!(found.plugins.len(), 2);
        assert_eq!(found.latest("a.multi").unwrap().0.to_string(), "0.2.0");
        assert_eq!(found.versions("a.multi").len(), 2);
    }

    #[test]
    fn rejects_invalid_and_duplicate_manifests() {
        let root = TempDir::new("reject");
        root.write("bad/plugin.toml", "id = ");
        root.write("one/plugin.toml", &manifest("a.dup", "1.0.0"));
        root.write("two/plugin.toml", &manifest("a.dup", "1.0.0"));
        root.write(
            "old/plugin.toml",
            &manifest("a.old", "1.0.0").replace("= 0", "= 7"),
        );

        let found = discover(root.path()).unwrap();
        assert_eq!(found.plugins.len(), 1);
        assert_eq!(found.rejected.len(), 3);
        assert!(found
            .rejected
            .iter()
            .any(|r| r.reason.contains("duplicate")));
        assert!(found
            .rejected
            .iter()
            .any(|r| r.id.as_deref() == Some("a.old")));
    }

    #[test]
    fn skips_files_hidden_and_build_directories() {
        let root = TempDir::new("sub-dirs");
        for dir in ["plugin", ".git", "target", "src"] {
            root.write(&format!("{dir}/plugin.toml"), &manifest("a.b", "1.0.0"));
        }
        root.write("readme.txt", "not a directory");

        assert_eq!(sub_dirs(root.path()).unwrap(), [root.path().join("plugin")]);
    }

    #[test]
    fn missing_root_is_an_error() {
        assert!(discover(Path::new("/definitely/not/here")).is_err());
    }
}
