//! potframe-hash: walk a folder and compute a BLAKE3 content hash for each file.
//!
//! Behaviour is specified in
//! `openspec/changes/add-potframe-hash/specs/folder-hashing/spec.md`.

use std::fs;
use std::path::Path;

use serde::Serialize;

/// One line of the report: a file's relative path, its hash and its size.
///
/// `#[derive(Serialize)]` asks the compiler to write the "turn me into JSON"
/// code for us. Python comparison: a dataclass you can pass to `json.dumps`.
#[derive(Debug, PartialEq, Serialize)]
pub struct FileEntry {
    pub path: String, // always uses "/" as the separator, on every OS
    pub hash: String, // 64 lowercase hex characters
    pub size: u64,    // bytes
}

/// Hash one file's bytes with BLAKE3 and return the hash as hex text.
///
/// `Result<String, String>` means "either Ok(a hash) or Err(a message)".
/// There are no exceptions in Rust: failure is an ordinary return value.
pub fn hash_file(path: &Path) -> Result<String, String> {
    // `?` means: if this is an Err, return it from the function right now;
    // otherwise unwrap the Ok value. It is Rust's replacement for try/except.
    // `map_err` first converts the low-level error into a message naming the file.
    let file = fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;

    let mut hasher = blake3::Hasher::new();
    // Streams the file through the hasher in chunks, so a 5 GB .blend
    // never has to fit in memory.
    hasher
        .update_reader(file)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;

    Ok(hasher.finalize().to_hex().to_string())
}

/// Hash every regular file under `root` (recursively).
/// The result is sorted by path, so the output is the same on every run.
pub fn hash_folder(root: &Path) -> Result<Vec<FileEntry>, String> {
    let meta = fs::metadata(root).map_err(|e| format!("cannot access {}: {e}", root.display()))?;
    if !meta.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }

    let mut entries = Vec::new();
    // `&mut entries` lends the vector to `walk` so it can push into it, and
    // gives it back afterwards. This is "borrowing" from the Rust Book ch. 4.
    walk(root, root, &mut entries)?;

    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

/// Recursive helper: look at everything directly inside `dir`.
fn walk(root: &Path, dir: &Path, out: &mut Vec<FileEntry>) -> Result<(), String> {
    let items =
        fs::read_dir(dir).map_err(|e| format!("cannot read folder {}: {e}", dir.display()))?;

    for item in items {
        // Each item is itself a Result, because reading the folder can fail midway.
        let item = item.map_err(|e| format!("cannot read folder {}: {e}", dir.display()))?;
        let path = item.path();

        // DirEntry::file_type() does NOT follow symlinks, which is what we want.
        let file_type = item
            .file_type()
            .map_err(|e| format!("cannot inspect {}: {e}", path.display()))?;

        if file_type.is_dir() {
            walk(root, &path, out)?;
        } else if file_type.is_file() {
            let size = item
                .metadata()
                .map_err(|e| format!("cannot inspect {}: {e}", path.display()))?
                .len();
            out.push(FileEntry {
                path: relative_path(root, &path)?,
                hash: hash_file(&path)?,
                size,
            });
        }
        // Anything else (symlinks, sockets, ...) is skipped on purpose.
    }
    Ok(())
}

/// Turn `/root/sub/b.txt` into `"sub/b.txt"`.
fn relative_path(root: &Path, path: &Path) -> Result<String, String> {
    // `strip_prefix` can fail in theory, so it returns a Result. Here it cannot
    // fail because `path` always lives under `root`; we still don't use unwrap.
    let rel = path
        .strip_prefix(root)
        .map_err(|e| format!("{}: {e}", path.display()))?;

    let mut parts = Vec::new();
    for component in rel.components() {
        // OsStr (what the OS gives us) is not always valid UTF-8 text, so the
        // conversion to &str is fallible.
        let text = component
            .as_os_str()
            .to_str()
            .ok_or_else(|| format!("file name is not valid UTF-8: {}", path.display()))?;
        parts.push(text);
    }
    Ok(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const EMPTY_HASH: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

    #[test]
    fn empty_file_has_the_known_blake3_hash() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("empty.txt");
        fs::write(&file, b"").unwrap();
        assert_eq!(hash_file(&file).unwrap(), EMPTY_HASH);
    }

    #[test]
    fn changing_one_byte_changes_the_hash() {
        let dir = tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        fs::write(&a, b"hello").unwrap();
        fs::write(&b, b"hellp").unwrap();
        assert_ne!(hash_file(&a).unwrap(), hash_file(&b).unwrap());
    }

    #[test]
    fn entry_serializes_to_the_documented_shape() {
        let entry = FileEntry {
            path: "sub/b.txt".into(),
            hash: "ab".into(),
            size: 5,
        };
        assert_eq!(
            serde_json::to_string(&entry).unwrap(),
            r#"{"path":"sub/b.txt","hash":"ab","size":5}"#
        );
    }

    #[test]
    fn nested_files_are_found_and_sorted() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/b.txt"), b"12345").unwrap();
        fs::write(dir.path().join("a.txt"), b"x").unwrap();

        let entries = hash_folder(dir.path()).unwrap();
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["a.txt", "sub/b.txt"]);
        assert_eq!(entries[1].size, 5);
    }

    #[test]
    fn empty_folder_gives_an_empty_list() {
        let dir = tempdir().unwrap();
        assert!(hash_folder(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn same_bytes_different_names_give_the_same_hash() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("other")).unwrap();
        fs::write(dir.path().join("one.txt"), b"same").unwrap();
        fs::write(dir.path().join("other/two.dat"), b"same").unwrap();

        let entries = hash_folder(dir.path()).unwrap();
        assert_eq!(entries[0].hash, entries[1].hash);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_skipped() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("real.txt"), b"data").unwrap();
        std::os::unix::fs::symlink(dir.path().join("real.txt"), dir.path().join("link.txt"))
            .unwrap();

        let entries = hash_folder(dir.path()).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "real.txt");
    }

    #[test]
    fn a_file_is_not_a_folder() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("f");
        fs::write(&file, b"x").unwrap();
        assert!(hash_folder(&file).unwrap_err().contains("not a folder"));
    }
}
