use std::path::PathBuf;

use time::{Date, Month};

use crate::state::FileNode;

use super::{build_daily_notes_index, parse_date_from_relative_path};

fn d(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

#[test]
fn parses_common_and_prefixed_filename_formats() {
    assert_eq!(
        parse_date_from_relative_path("2026-05-12.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 5, 12))
    );
    assert_eq!(
        parse_date_from_relative_path("12.05.2026.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 5, 12))
    );
    assert_eq!(
        parse_date_from_relative_path("05-12-2026.md", "{{MM}}-{{DD}}-{{YYYY}}"),
        Some(d(2026, 5, 12))
    );
    assert_eq!(
        parse_date_from_relative_path("20260512.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 5, 12))
    );
    assert_eq!(
        parse_date_from_relative_path("Daily 2026_05_12 - Sync.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 5, 12))
    );
    assert_eq!(
        parse_date_from_relative_path("12 мая 2026.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 5, 12))
    );
    assert_eq!(
        parse_date_from_relative_path("May 12, 2026.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 5, 12))
    );
}

#[test]
fn parses_dates_inside_year_and_month_subfolders() {
    assert_eq!(
        parse_date_from_relative_path("2026/2026-01-15.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 1, 15))
    );
    assert_eq!(
        parse_date_from_relative_path("2025/12-05.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2025, 5, 12))
    );
    assert_eq!(
        parse_date_from_relative_path("2026/05/12.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 5, 12))
    );
    assert_eq!(
        parse_date_from_relative_path("2026/Май/9.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        Some(d(2026, 5, 9))
    );
}

#[test]
fn rejects_invalid_calendar_dates() {
    assert_eq!(
        parse_date_from_relative_path("2026-02-30.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        None
    );
    assert_eq!(
        parse_date_from_relative_path("notes.md", "{{YYYY}}-{{MM}}-{{DD}}"),
        None
    );
}

#[test]
fn index_is_empty_when_daily_folder_is_not_configured() {
    let ws = PathBuf::from("/vault");
    let tree = vec![FileNode::File {
        name: "2026-05-12.md".into(),
        path: ws.join("2026-05-12.md"),
    }];
    let idx = build_daily_notes_index(Some(&ws), &tree, "", "{{YYYY}}-{{MM}}-{{DD}}");
    assert!(idx.is_empty());
}

#[test]
fn index_scans_configured_folder_and_year_subfolders() {
    let ws = PathBuf::from("/vault");
    let daily = ws.join("Daily");
    let tree = vec![
        FileNode::Folder {
            name: "Daily".into(),
            path: daily.clone(),
            children: vec![
                FileNode::Folder {
                    name: "2026".into(),
                    path: daily.join("2026"),
                    children: vec![FileNode::File {
                        name: "2026-05-12.md".into(),
                        path: daily.join("2026").join("2026-05-12.md"),
                    }],
                },
                FileNode::Folder {
                    name: "2025".into(),
                    path: daily.join("2025"),
                    children: vec![FileNode::File {
                        name: "31.12.2025.md".into(),
                        path: daily.join("2025").join("31.12.2025.md"),
                    }],
                },
            ],
        },
        FileNode::File {
            name: "2026-05-10.md".into(),
            path: ws.join("2026-05-10.md"),
        },
    ];

    let idx = build_daily_notes_index(Some(&ws), &tree, "Daily", "{{YYYY}}-{{MM}}-{{DD}}");
    assert_eq!(idx.len(), 2);
    assert!(idx.contains_key(&d(2026, 5, 12)));
    assert!(idx.contains_key(&d(2025, 12, 31)));
    assert!(!idx.contains_key(&d(2026, 5, 10)));
}
