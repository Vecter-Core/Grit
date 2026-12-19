//! Một thư mục cho mỗi test, dọn cả khi assertion gây panic.
use std::path::PathBuf;

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("gt-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).expect("tạo thư mục test");
        Self(dir)
    }

    pub fn join(&self, file: impl AsRef<std::path::Path>) -> PathBuf {
        self.0.join(file)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let dir = &self.0;
        let _ = std::fs::remove_dir_all(dir);
    }
}
