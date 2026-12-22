//! The default download folder and the per-category sub-folders.

use std::path::{Path, PathBuf};

use fetchstorm_core::category::Category;
use fetchstorm_core::engine::lock_store;
use fetchstorm_core::paths;

use super::types::Services;

impl Services {
    /// The saved default folder, or the system Downloads folder when none is saved
    /// or the saved one is gone.
    pub fn default_download_dir(&self) -> Option<PathBuf> {
        // A failed read only loses the saved choice. The fallback folder still works.
        let saved = lock_store(&self.store)
            .default_download_dir()
            .ok()
            .flatten();
        paths::effective_download_dir(saved)
    }

    /// Checks that the folder works, then saves it as the default.
    pub async fn save_default_download_dir(&self, dir: PathBuf) -> Result<(), String> {
        self.check_folder(&dir).await?;
        lock_store(&self.store)
            .set_default_download_dir(&dir)
            .map_err(|e| e.to_string())
    }

    /// The folder a new download goes to. With "sort downloads into folders" on, it
    /// is a sub-folder named after the category, which is created if it is missing.
    /// The choice is made once, when the download is added, so old rows stay where they are.
    pub(super) async fn target_dir(
        &self,
        base: &Path,
        category: Category,
    ) -> Result<PathBuf, String> {
        // A failed read of the setting keeps the default: no sorting.
        if !self.sort_downloads_enabled() {
            return Ok(base.to_path_buf());
        }
        let dir = category.folder_in(base);
        self.check_folder(&dir).await?;
        Ok(dir)
    }

    /// Checks that the folder exists or can be created, and that it is writable.
    pub(super) async fn check_folder(&self, dir: &Path) -> Result<(), String> {
        let dir = dir.to_path_buf();
        self.run_blocking(move || paths::ensure_writable_dir(&dir))
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fetchstorm_core::model::VideoOptions;
    use fetchstorm_core::store::Store;

    use super::super::test_support::*;

    #[tokio::test]
    async fn a_good_folder_is_saved_as_the_default() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));

        services
            .save_default_download_dir(dir.path().to_path_buf())
            .await
            .expect("save");

        assert_eq!(
            services.default_download_dir(),
            Some(dir.path().to_path_buf())
        );
    }

    #[tokio::test]
    async fn a_bad_folder_is_not_saved() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("file");
        std::fs::write(&file, b"x").expect("write");
        let services = services_with(Store::open_in_memory().expect("store"));

        let result = services.save_default_download_dir(file.clone()).await;

        assert!(result.is_err());
        assert_ne!(services.default_download_dir(), Some(file));
    }

    #[tokio::test]
    async fn a_saved_folder_that_was_removed_falls_back() {
        let dir = tempfile::tempdir().expect("temp dir");
        let gone = dir.path().join("gone");
        let store = Store::open_in_memory().expect("store");
        store.set_default_download_dir(&gone).expect("set");
        let services = services_with(store);

        assert_ne!(services.default_download_dir(), Some(gone));
    }

    #[tokio::test]
    async fn adding_to_an_unusable_folder_fails_before_any_request() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("file");
        std::fs::write(&file, b"x").expect("write");
        let services = services_with(Store::open_in_memory().expect("store"));

        let result = services.add("http://127.0.0.1:9/a", &file, None).await;

        assert!(result.is_err_and(|message| message.contains("not a folder")));
    }

    #[tokio::test]
    async fn downloads_stay_in_the_chosen_folder_while_sorting_is_off() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));

        services
            .add_video(&video_request(mp4_options()), dir.path())
            .await
            .expect("add");

        assert_eq!(services.list().expect("list")[0].save_dir, dir.path());
        assert!(!dir.path().join("Video").exists());
    }

    #[tokio::test]
    async fn sorting_puts_new_downloads_in_their_category_folder() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));
        services.save_sort_downloads(true).expect("save");

        let mp3 = VideoOptions::Mp3 { audio_kbps: 192 };
        for options in [mp4_options(), mp3] {
            services
                .add_video(&video_request(options), dir.path())
                .await
                .expect("add");
        }
        services
            .add_torrent(&torrent_request(vec![0]), dir.path())
            .await
            .expect("add");

        let dirs: Vec<PathBuf> = services
            .list()
            .expect("list")
            .into_iter()
            .map(|row| row.save_dir)
            .collect();
        assert_eq!(
            dirs,
            [
                dir.path().join("Video"),
                dir.path().join("Music"),
                dir.path().join("Torrents"),
            ]
        );
        // The folders are created on the spot.
        assert!(dirs.iter().all(|folder| folder.is_dir()));
    }

    #[tokio::test]
    async fn sorting_a_link_follows_the_file_name_and_leaves_old_rows_alone() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));
        let base = slow_server();
        add_slow(&services, &base, "before.zip", dir.path()).await;

        services.save_sort_downloads(true).expect("save");
        add_slow(&services, &base, "setup.exe", dir.path()).await;
        add_slow(&services, &base, "data.zip", dir.path()).await;
        add_slow(&services, &base, "blob", dir.path()).await;

        let rows = services.list().expect("list");
        let dir_of = |name: &str| {
            rows.iter()
                .find(|row| row.file_name == name)
                .map(|row| row.save_dir.clone())
        };
        assert_eq!(dir_of("before.zip"), Some(dir.path().to_path_buf()));
        assert_eq!(dir_of("setup.exe"), Some(dir.path().join("Software")));
        assert_eq!(dir_of("data.zip"), Some(dir.path().join("Archives")));
        assert_eq!(dir_of("blob"), Some(dir.path().join("Other")));
    }
}
