//! プラグインとやり取りするファイルの、利用者だけが使える置き場所（architecture.md §6.4）。
//!
//! 一時フォルダーは、ほかの利用者も書ける場所（`/tmp`）にあることが多い。推測できない名前で新しく作り、既にある
//! フォルダーや symlink は使わない。

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// 自分だけが使えるフォルダーを、新しく作る。既に何か（フォルダー、symlink など）があれば失敗する。
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    #[allow(unused_mut)]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// 自分だけが読み書きできるファイルを、新しく作って書く。既に何か（symlink も）があれば失敗する。
pub fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(bytes).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

/// 一時フォルダーのパス。名前は推測できない（OS の乱数、128 ビット）。
pub fn random_dir(plugin: &str) -> io::Result<PathBuf> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    let random: String = random.iter().map(|b| format!("{b:02x}")).collect();
    Ok(std::env::temp_dir().join(format!("yui-plugin-{plugin}-{random}")))
}

#[cfg(test)]
/// テスト用: 新しく作った、自分だけが使える一時フォルダー（終わりに、中のファイルごと消す）
pub struct PrivateDir(PathBuf);

#[cfg(test)]
impl PrivateDir {
    pub fn create(plugin: &str) -> io::Result<Self> {
        let dir = random_dir(plugin)?;
        create_private_dir(&dir)?;
        Ok(Self(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for PrivateDir {
    fn drop(&mut self) {
        super::child::remove_scratch(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_or_a_link_that_exists_is_not_used() {
        let scratch = PrivateDir::create("test").unwrap();
        // 既にあるフォルダー
        let folder = scratch.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let error = create_private_dir(&folder).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        // 既にあるファイル
        let file = scratch.path().join("file");
        fs::write(&file, b"mine").unwrap();
        let error = write_private_file(&file, b"other").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&file).unwrap(), b"mine");

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            // フォルダーへの symlink と、先のない symlink
            let to_folder = scratch.path().join("to-folder");
            symlink(&folder, &to_folder).unwrap();
            assert!(create_private_dir(&to_folder).is_err());
            let missing = scratch.path().join("missing");
            let dangling = scratch.path().join("dangling");
            symlink(&missing, &dangling).unwrap();
            assert!(create_private_dir(&dangling).is_err());
            // ファイルへの symlink はたどらない
            let to_file = scratch.path().join("to-file");
            symlink(&file, &to_file).unwrap();
            assert!(write_private_file(&to_file, b"other").is_err());
            assert_eq!(fs::read(&file).unwrap(), b"mine");
            assert!(write_private_file(&dangling, b"other").is_err());
            assert!(!missing.exists());
        }
    }
}
