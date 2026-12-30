//! ログファイルの末尾と追記差分を読み出すモジュール（architecture.md 13.3節）。

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// ログファイル監視および末尾差分読み出しエンジン
pub struct LogFileTailer {
    path: PathBuf,
    current_offset: u64,
    initial_tail_lines: usize,
    partial_line: String,
}

impl LogFileTailer {
    pub fn new(path: impl Into<PathBuf>, initial_tail_lines: usize) -> Self {
        Self {
            path: path.into(),
            current_offset: 0,
            initial_tail_lines,
            partial_line: String::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 初期状態の読み出し（ファイルが存在すれば直近 N 行を取得）
    pub fn read_initial(&mut self) -> Result<(bool, Vec<String>), std::io::Error> {
        if !self.path.exists() {
            return Ok((false, Vec::new()));
        }

        let mut file = std::fs::File::open(&self.path)?;
        let file_len = file.metadata()?.len();

        if file_len == 0 {
            self.current_offset = 0;
            return Ok((true, Vec::new()));
        }

        // ファイル全体または末尾付近を読み込み
        let read_size = file_len.min(64 * 1024); // 最大64KBから末尾行を検索
        let start_pos = file_len.saturating_sub(read_size);
        file.seek(SeekFrom::Start(start_pos))?;

        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;

        let text = String::from_utf8_lossy(&buffer);
        let all_lines: Vec<&str> = text.lines().collect();

        let tail_lines: Vec<String> = if all_lines.len() > self.initial_tail_lines {
            all_lines[all_lines.len() - self.initial_tail_lines..]
                .iter()
                .map(|s| s.to_string())
                .collect()
        } else {
            all_lines.iter().map(|s| s.to_string()).collect()
        };

        self.current_offset = file_len;
        self.partial_line.clear();

        Ok((true, tail_lines))
    }

    /// 前回読み込み位置からの追記差分行を読み出す
    pub fn read_new_lines(&mut self) -> Result<Vec<String>, std::io::Error> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }

        let mut file = std::fs::File::open(&self.path)?;
        let file_len = file.metadata()?.len();

        // ログローテーションや切り詰め検知
        if file_len < self.current_offset {
            self.current_offset = 0;
            self.partial_line.clear();
        }

        if file_len == self.current_offset {
            return Ok(Vec::new());
        }

        file.seek(SeekFrom::Start(self.current_offset))?;
        let bytes_to_read = (file_len - self.current_offset) as usize;
        let mut buffer = vec![0u8; bytes_to_read];
        file.read_exact(&mut buffer)?;

        self.current_offset = file_len;

        let content = String::from_utf8_lossy(&buffer);
        let combined = format!("{}{}", self.partial_line, content);

        let ends_with_newline = combined.ends_with('\n') || combined.ends_with("\r\n");
        let mut lines: Vec<String> = combined.lines().map(|s| s.to_string()).collect();

        if !ends_with_newline && !lines.is_empty() {
            // 末尾行が途中の場合は次回の読み込みまで保持
            self.partial_line = lines.pop().unwrap_or_default();
        } else {
            self.partial_line.clear();
        }

        Ok(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// テスト終了時に自動で削除する一時フォルダー
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let name = format!("yui-log-tail-{tag}-{}-{nanos}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn test_log_file_tailer_initial_read_and_append() {
        let temp_dir = TempDir::new("initial-and-append");
        let log_file = temp_dir.path().join("test_job.log");

        // 1. ファイルが存在しない場合
        let mut tailer = LogFileTailer::new(&log_file, 5);
        let (exists, lines) = tailer.read_initial().unwrap();
        assert!(!exists);
        assert!(lines.is_empty());

        // 2. ファイルを作成し初期行を書き込み
        {
            let mut f = std::fs::File::create(&log_file).unwrap();
            writeln!(f, "Line 1: Job started").unwrap();
            writeln!(f, "Line 2: Iteration 1").unwrap();
            writeln!(f, "Line 3: Iteration 2").unwrap();
        }

        let (exists, initial_lines) = tailer.read_initial().unwrap();
        assert!(exists);
        assert_eq!(initial_lines.len(), 3);
        assert_eq!(initial_lines[0], "Line 1: Job started");
        assert_eq!(initial_lines[2], "Line 3: Iteration 2");

        // 3. ファイルへの追記
        {
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&log_file)
                .unwrap();
            writeln!(f, "Line 4: Iteration 3").unwrap();
            writeln!(f, "Line 5: Converged").unwrap();
        }

        let new_lines = tailer.read_new_lines().unwrap();
        assert_eq!(new_lines.len(), 2);
        assert_eq!(new_lines[0], "Line 4: Iteration 3");
        assert_eq!(new_lines[1], "Line 5: Converged");

        // 4. 追加追記がない場合は空
        let empty_lines = tailer.read_new_lines().unwrap();
        assert!(empty_lines.is_empty());
    }
}
