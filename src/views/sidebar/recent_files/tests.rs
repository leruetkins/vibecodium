use super::*;

#[test]
fn test_parse_recent_files_obsidian_data_json() {
    let json = r#"{
        "recentFiles": [
            {
                "basename": "дальше",
                "path": "дальше.md"
            },
            {
                "basename": "ИИ",
                "path": "Входящие/ИИ.md"
            }
        ],
        "omittedPaths": ["^daily/"],
        "omittedTags": [],
        "updateOn": "file-open",
        "omitBookmarks": false,
        "maxLength": 50
    }"#;

    let data: RecentFilesData = serde_json::from_str(json).expect("Must parse recent files json");
    assert_eq!(data.recent_files.len(), 2);
    assert!(data.recent_edited_files.is_empty());
    assert_eq!(data.recent_files[0].basename, "дальше");
    assert_eq!(data.recent_files[0].path, "дальше.md");
    assert_eq!(data.recent_files[1].basename, "ИИ");
    assert_eq!(data.recent_files[1].path, "Входящие/ИИ.md");
    assert_eq!(data.max_length, 50);
    assert_eq!(data.update_on, "file-open");
}

#[test]
fn test_add_and_remove_recent_files() {
    let mut data = RecentFilesData::default();
    data.max_length = 3;

    data.add_file("Note1.md", "Note1", 100);
    data.add_file("Note2.md", "Note2", 200);
    assert_eq!(data.recent_files.len(), 2);
    assert_eq!(data.recent_files[0].basename, "Note2");

    // Bump existing Note1
    data.add_file("Note1.md", "Note1", 300);
    assert_eq!(data.recent_files.len(), 2);
    assert_eq!(data.recent_files[0].basename, "Note1");
    assert_eq!(data.recent_files[0].opened_at, Some(300));

    // Add more than max_length
    data.add_file("Note3.md", "Note3", 400);
    data.add_file("Note4.md", "Note4", 500);
    assert_eq!(data.recent_files.len(), 3);
    assert_eq!(data.recent_files[0].basename, "Note4");

    // Remove
    assert!(data.remove_file("Note3.md"));
    assert_eq!(data.recent_files.len(), 2);
}

#[test]
fn test_edited_files_are_tracked_independently_from_viewed() {
    let mut data = RecentFilesData::default();
    data.max_length = 2;

    data.add_edited_file("Edited.md", "Edited", 100);
    // Viewing more than max_length notes must not evict the edited list.
    data.add_file("View1.md", "View1", 200);
    data.add_file("View2.md", "View2", 300);
    data.add_file("View3.md", "View3", 400);

    assert_eq!(data.recent_files.len(), 2);
    assert_eq!(data.recent_edited_files.len(), 1);
    assert_eq!(data.recent_edited_files[0].path, "Edited.md");
    assert_eq!(data.recent_edited_files[0].edited_at, Some(100));

    // Repeated edits on top item update timestamp in place.
    data.add_edited_file("Edited.md", "Edited", 450);
    assert_eq!(data.recent_edited_files.len(), 1);
    assert_eq!(data.recent_edited_files[0].edited_at, Some(450));

    // Removing from edited list keeps viewed list intact and vice versa.
    data.add_edited_file("View3.md", "View3", 500);
    let edited = data.get_filtered_and_sorted_for(true, RecentFilesSortOrder::RecentDesc, "", None);
    assert_eq!(edited.len(), 2);
    assert_eq!(edited[0].0.basename, "View3");
    assert_eq!(edited[0].1, 500);

    assert!(data.remove_edited_file("View3.md"));
    assert_eq!(data.recent_edited_files.len(), 1);
    assert_eq!(data.recent_files.len(), 2);
}

#[test]
fn test_sorting_and_filtering() {
    let mut data = RecentFilesData::default();
    data.add_file("b_file.md", "Beta", 100);
    data.add_file("a_file.md", "Alpha", 200);
    data.add_file("c_file.md", "Gamma", 50);

    // RecentDesc
    let sorted = data.get_filtered_and_sorted(RecentFilesSortOrder::RecentDesc, "", None);
    assert_eq!(sorted[0].0.basename, "Alpha");
    assert_eq!(sorted[1].0.basename, "Beta");
    assert_eq!(sorted[2].0.basename, "Gamma");

    // AlphabeticalAsc
    let sorted_alpha = data.get_filtered_and_sorted(RecentFilesSortOrder::AlphabeticalAsc, "", None);
    assert_eq!(sorted_alpha[0].0.basename, "Alpha");
    assert_eq!(sorted_alpha[1].0.basename, "Beta");
    assert_eq!(sorted_alpha[2].0.basename, "Gamma");

    // Filtering
    let filtered = data.get_filtered_and_sorted(RecentFilesSortOrder::RecentDesc, "alp", None);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].0.basename, "Alpha");
}

#[test]
fn test_civil_from_secs_format() {
    // 2026-10-30 00:00:00 UTC = 1793318400
    let (y, m, d, _, _) = civil_from_secs(1793318400);
    assert_eq!(y, 2026);
    assert_eq!(m, 10);
    assert_eq!(d, 30);
}

#[test]
fn test_remove_and_rename_path_or_prefix() {
    let mut data = RecentFilesData::default();
    data.add_file("Folder/Sub/Doc1.md", "Doc1", 100);
    data.add_file("Folder/Doc2.md", "Doc2", 200);
    data.add_file("Other.md", "Other", 300);
    data.add_edited_file("Folder/Sub/Doc1.md", "Doc1", 150);
    data.add_edited_file("Other.md", "Other", 350);

    let ws = Path::new("/vault");
    // Rename folder updates both opened and edited lists
    assert!(data.rename_path_or_prefix(Path::new("/vault/Folder"), Path::new("/vault/NewFolder"), Some(ws)));
    assert_eq!(data.recent_files[1].path, "NewFolder/Doc2.md");
    assert_eq!(data.recent_files[2].path, "NewFolder/Sub/Doc1.md");
    assert_eq!(data.recent_edited_files[1].path, "NewFolder/Sub/Doc1.md");

    // Delete single file removes from both lists
    assert!(data.remove_path_or_prefix(Path::new("/vault/Other.md"), Some(ws)));
    assert_eq!(data.recent_files.len(), 2);
    assert_eq!(data.recent_edited_files.len(), 1);

    // Delete folder removes from both lists
    assert!(data.remove_path_or_prefix(Path::new("/vault/NewFolder"), Some(ws)));
    assert_eq!(data.recent_files.len(), 0);
    assert_eq!(data.recent_edited_files.len(), 0);
    assert!(data.is_empty());
}
