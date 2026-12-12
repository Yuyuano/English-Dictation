//! Atomic file writes: write to a sibling temp file, fsync, then rename over
//! the target. A crash can leave a stray `.tmp-*` file behind but can never
//! leave a half-written library/settings file.
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use crate::error::{AppError, AppResult};

pub fn write_atomic(path: &Path, contents: &[u8]) -> AppResult<()> {
    let parent = path.parent().ok_or_else(|| {
        AppError::storage(format!("无法确定写入目录：{}", path.display()))
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        AppError::storage(format!("无法创建目录 {}：{error}", parent.display()))
    })?;

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::storage("目标文件名无效"))?;
    let temp_path = parent.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));

    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp_path)?;
        file.write_all(contents)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(AppError::storage(format!(
            "写入 {} 失败：{error}",
            path.display()
        )));
    }

    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(AppError::storage(format!(
            "替换 {} 失败：{error}",
            path.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_replaces_content() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("nested").join("file.json");
        write_atomic(&path, b"first").expect("write");
        assert_eq!(fs::read_to_string(&path).expect("read"), "first");
        write_atomic(&path, b"second").expect("overwrite");
        assert_eq!(fs::read_to_string(&path).expect("read"), "second");
    }

    #[test]
    fn leaves_no_partial_temp_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("file.txt");
        write_atomic(&path, b"data").expect("write");
        let stray: Vec<_> = fs::read_dir(dir.path())
            .expect("read dir")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(stray.is_empty());
    }
}
