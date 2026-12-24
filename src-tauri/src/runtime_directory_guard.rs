//! Keeps a runtime directory change away from the user's own files.
//!
//! A runtime directory belongs to DustDesk as a whole: changing it moves the content and removes
//! the old folder. So a system folder is never accepted, a folder with content gets a subfolder of
//! its own, and a directory that already mixes in foreign items leaves those items where they are.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use super::{
    directory_has_entries, is_internal_transfer_path, is_volume_root_path, paths_overlap,
    safe_windows_file_name, same_path_for_move, to_message, AppConfig,
    DesktopOrganizationRestartMarker,
};

/// Everything DustDesk stores in its data directory.
const DATA_ENTRIES: [&str; 5] = [
    "config.json",
    "launch.json",
    "clipboard.json",
    "search-history.json",
    "ClipboardImages",
];
/// Explorer creates these by itself; they do not make a folder the user's.
const SHELL_ENTRIES: [&str; 2] = ["desktop.ini", "thumbs.db"];

fn system_folders() -> &'static [PathBuf] {
    static FOLDERS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    FOLDERS.get_or_init(|| {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::Shell::*;
            [
                FOLDERID_Desktop,
                FOLDERID_PublicDesktop,
                FOLDERID_Documents,
                FOLDERID_Downloads,
                FOLDERID_Music,
                FOLDERID_Pictures,
                FOLDERID_Videos,
                FOLDERID_SkyDrive,
                FOLDERID_Profile,
                FOLDERID_LocalAppData,
                FOLDERID_RoamingAppData,
                FOLDERID_ProgramData,
                FOLDERID_ProgramFiles,
                FOLDERID_ProgramFilesX86,
                FOLDERID_Windows,
            ]
            .iter()
            .filter_map(super::windows_known_folder_path)
            .collect()
        }
        #[cfg(not(windows))]
        Vec::new()
    })
}

/// A drive root, a system folder such as Downloads, or a folder that contains one.
pub(super) fn is_protected_folder(path: &Path) -> bool {
    is_volume_root_path(path) || contains_any(path, system_folders())
}

fn contains_any(path: &Path, folders: &[PathBuf]) -> bool {
    folders.iter().any(|folder| {
        same_path_for_move(path, folder) || super::is_target_inside_source(path, folder)
    })
}

/// The directory to use for the folder the user picked: the folder itself when it is empty,
/// otherwise an empty subfolder of it.
pub(super) fn resolve_selected_directory(
    target: &str,
    selected: &Path,
    current: &Path,
) -> Result<PathBuf, String> {
    if same_path_for_move(selected, current) {
        return Ok(selected.to_path_buf());
    }
    if is_protected_folder(selected) {
        return Err(format!(
            "不能直接使用磁盘根目录或系统文件夹（{}）。请在里面新建一个空文件夹再选择，例如 {}。",
            selected.display(),
            selected.join("DustDesk").display()
        ));
    }
    if !directory_has_entries(selected)? {
        return Ok(selected.to_path_buf());
    }
    let name = match target {
        "data" => "DustDesk-Data",
        "launchers" => "DustDesk-Launchers",
        _ => "DustDesk",
    };
    for index in 1..1000 {
        let candidate = selected.join(match index {
            1 => name.to_owned(),
            index => format!("{name} {index}"),
        });
        let usable = same_path_for_move(&candidate, current)
            || match fs::symlink_metadata(&candidate) {
                Err(error) => error.kind() == std::io::ErrorKind::NotFound,
                Ok(metadata) => metadata.is_dir() && !directory_has_entries(&candidate)?,
            };
        if usable {
            return Ok(candidate);
        }
    }
    Err(format!(
        "所选文件夹已有内容，且无法在里面新建 {name} 文件夹：{}",
        selected.display()
    ))
}

/// First-level names below `root` that DustDesk put into its organizer directory.
pub(super) fn organizer_entries(
    root: &Path,
    config: &AppConfig,
    restart_marker: Option<&DesktopOrganizationRestartMarker>,
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for category in &config.desktop_categories {
        names.insert(safe_windows_file_name(&category.name).to_lowercase());
        names.extend(
            category
                .item_paths
                .iter()
                .filter_map(|path| first_level_name(root, Path::new(path))),
        );
    }
    for category in restart_marker.iter().flat_map(|marker| &marker.categories) {
        names.insert(safe_windows_file_name(&category.category_name).to_lowercase());
        names.extend(
            category
                .items
                .iter()
                .filter_map(|item| first_level_name(root, Path::new(&item.source_path))),
        );
    }
    names
}

pub(super) fn data_entries() -> BTreeSet<String> {
    DATA_ENTRIES
        .iter()
        .map(|name| name.to_lowercase())
        .collect()
}

fn first_level_name(root: &Path, path: &Path) -> Option<String> {
    path.ancestors()
        .take_while(|ancestor| !same_path_for_move(ancestor, root))
        .last()
        .filter(|first| {
            first
                .parent()
                .is_some_and(|parent| same_path_for_move(parent, root))
        })
        .and_then(|first| first.file_name())
        .map(|name| name.to_string_lossy().to_lowercase())
}

/// Items directly below `root` that are not DustDesk's and must stay when the directory changes.
/// Empty when only empty folders (for example of deleted categories) and Explorer's own files are
/// foreign, so a normal directory can still be renamed as a whole. A system folder keeps them all.
pub(super) fn foreign_entries(
    root: &Path,
    own_names: &BTreeSet<String>,
) -> Result<Vec<PathBuf>, String> {
    let mut foreign = Vec::new();
    let mut has_content = is_protected_folder(root);
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(foreign),
        Err(error) => return Err(to_message(error)),
    };
    for entry in entries {
        let entry = entry.map_err(to_message)?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if own_names.contains(&name) || is_internal_transfer_path(&path) {
            continue;
        }
        if !SHELL_ENTRIES.contains(&name.as_str()) {
            has_content |= !entry.file_type().map_err(to_message)?.is_dir()
                || fs::read_dir(&path).map_err(to_message)?.next().is_some();
        }
        foreign.push(path);
    }
    Ok(if has_content { foreign } else { Vec::new() })
}

/// Fails when a DustDesk directory and a foreign item overlap; kept separate from the migration so
/// it can never start with an ambiguous list.
pub(super) fn ensure_target_outside_foreign(
    target: &Path,
    foreign: &[PathBuf],
) -> Result<(), String> {
    match foreign.iter().find(|path| paths_overlap(target, path)) {
        Some(path) => Err(format!(
            "新目录与不属于 DustDesk 的内容重叠：{}",
            path.display()
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::DeskCategory, *};

    fn test_root(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("dustdesk-guard-{name}-{}", super::super::now_id()));
        fs::create_dir_all(&root).expect("create test root");
        root
    }

    #[test]
    fn system_folders_and_their_parents_are_protected() {
        let downloads = PathBuf::from("X:\\Users\\me\\Downloads");
        let folders = [downloads.clone()];
        assert!(contains_any(&downloads, &folders));
        assert!(contains_any(Path::new("x:\\users\\ME"), &folders));
        assert!(!contains_any(&downloads.join("DustDesk"), &folders));
        assert!(!contains_any(Path::new("X:\\Users\\me\\Down"), &folders));
    }

    #[cfg(windows)]
    #[test]
    fn real_system_folders_cannot_be_selected() {
        use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, FOLDERID_Profile};
        let current = Path::new("X:\\DustDesk\\DesktopOrganizer");
        for id in [FOLDERID_Downloads, FOLDERID_Profile] {
            let folder = super::super::windows_known_folder_path(&id).expect("known folder");
            assert!(resolve_selected_directory("organizer", &folder, current).is_err());
        }
        assert!(resolve_selected_directory("organizer", Path::new("C:\\"), current).is_err());
    }

    #[test]
    fn folder_with_content_gets_its_own_subfolder() {
        let root = test_root("subfolder");
        let current = root.join("current");
        let selected = root.join("selected");
        fs::create_dir_all(&selected).unwrap();
        let resolve = |target: &str| resolve_selected_directory(target, &selected, &current);
        assert_eq!(resolve("organizer").unwrap(), selected);

        fs::write(selected.join("mine.pdf"), b"mine").unwrap();
        assert_eq!(resolve("organizer").unwrap(), selected.join("DustDesk"));
        assert_eq!(resolve("data").unwrap(), selected.join("DustDesk-Data"));

        fs::create_dir_all(selected.join("DustDesk").join("used")).unwrap();
        assert_eq!(resolve("organizer").unwrap(), selected.join("DustDesk 2"));
        // Picking the parent of the directory in use changes nothing.
        let in_use = selected.join("DustDesk");
        assert_eq!(
            resolve_selected_directory("organizer", &selected, &in_use).unwrap(),
            in_use
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn only_items_unknown_to_dustdesk_are_foreign() {
        let root = test_root("foreign");
        for folder in ["文档", "旧分类", "deleted"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("desktop.ini"), b"").unwrap();
        let config = AppConfig {
            desktop_categories: vec![DeskCategory {
                name: "文档".to_owned(),
                item_paths: vec![root.join("旧分类").join("a.txt").display().to_string()],
                ..DeskCategory::default()
            }],
            ..AppConfig::default()
        };
        let own = organizer_entries(&root, &config, None);
        assert!(foreign_entries(&root, &own).unwrap().is_empty());

        fs::write(root.join("invoice.pdf"), b"mine").unwrap();
        let foreign = foreign_entries(&root, &own).unwrap();
        assert_eq!(
            foreign.into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from([
                root.join("deleted"),
                root.join("desktop.ini"),
                root.join("invoice.pdf")
            ])
        );
        let _ = fs::remove_dir_all(root);
    }
}
