use crate::db::{
    list_rename_batches, load_cached_metadata, load_rename_batch_items, mark_rename_batch_undone,
    record_rename_batch,
};
use crate::models::{
    RenameBatchSummary, RenameExecutionResult, RenamePreviewItem, RenamePreviewResult, RenameRule,
};
use crate::paths::{clean_path_string, validate_existing_file, validate_filename};
use chrono::{DateTime, Local, NaiveDateTime};
use regex::{Regex, RegexBuilder};
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

fn path_key(path: &Path) -> String {
    let clean = clean_path_string(path);
    #[cfg(windows)]
    {
        clean.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        clean
    }
}

fn transform_case(input: &str, mode: &str) -> String {
    match mode {
        "lower" => input.to_lowercase(),
        "upper" => input.to_uppercase(),
        "title" => {
            let mut result = String::with_capacity(input.len());
            let mut capitalize_next = true;
            for ch in input.chars() {
                if ch.is_alphanumeric() {
                    if capitalize_next {
                        for uc in ch.to_uppercase() {
                            result.push(uc);
                        }
                        capitalize_next = false;
                    } else {
                        for lc in ch.to_lowercase() {
                            result.push(lc);
                        }
                    }
                } else {
                    capitalize_next = true;
                    result.push(ch);
                }
            }
            result
        }
        "snake" => separator_case(input, '_'),
        "kebab" => separator_case(input, '-'),
        _ => input.to_string(),
    }
}

fn separator_case(input: &str, sep: char) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_sep = false;
        } else if !prev_sep {
            out.push(sep);
            prev_sep = true;
        }
    }
    while out.ends_with(sep) {
        out.pop();
    }
    out
}

fn parse_exif_date_prefix(raw: &str) -> Option<NaiveDateTime> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let formats = [
        "%Y:%m:%d %H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y:%m:%d",
        "%Y-%m-%d",
    ];
    for fmt in formats {
        if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Some(dt);
        }
        if let Ok(d) = chrono::NaiveDate::parse_from_str(trimmed, fmt) {
            return d.and_hms_opt(0, 0, 0);
        }
    }
    None
}

fn format_item_date(
    path: &Path,
    mtime: i64,
    size_bytes: u64,
    rule: &RenameRule,
    conn: &Connection,
) -> String {
    if rule.date_mode == "none" {
        return String::new();
    }
    let fmt = match rule.date_format.as_str() {
        "%Y%m%d" | "%Y-%m-%d" | "%Y-%m-%d_%H-%M-%S" => rule.date_format.as_str(),
        _ => "%Y-%m-%d",
    };

    if rule.date_source == "exif_or_modified" {
        let clean = clean_path_string(path);
        if let Some(meta) = load_cached_metadata(conn, &clean, mtime, size_bytes) {
            if let Some(date_str) = meta.date_taken.as_deref() {
                if let Some(dt) = parse_exif_date_prefix(date_str) {
                    return dt.format(fmt).to_string();
                }
            }
        }
    }

    DateTime::from_timestamp(mtime, 0)
        .map(|dt| dt.with_timezone(&Local).format(fmt).to_string())
        .unwrap_or_default()
}

fn replace_case_insensitive_plain(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let escaped = regex::escape(needle);
    if let Ok(re) = RegexBuilder::new(&escaped).case_insensitive(true).build() {
        re.replace_all(haystack, replacement).to_string()
    } else {
        haystack.to_string()
    }
}

fn apply_rule_to_name(
    old_name: &str,
    index: usize,
    date_token: &str,
    rule: &RenameRule,
    compiled_regex: Option<&Regex>,
) -> String {
    let path_obj = Path::new(old_name);
    let (mut work, ext) = if rule.preserve_extension {
        let stem = path_obj
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| old_name.to_string());
        let ext = path_obj
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default();
        (stem, ext)
    } else {
        (old_name.to_string(), String::new())
    };

    if !rule.remove_text.is_empty() {
        work = work.replace(&rule.remove_text, "");
    }

    if !rule.replace_find.is_empty() {
        if let Some(re) = compiled_regex {
            work = re.replace_all(&work, rule.replace_with.as_str()).to_string();
        } else if rule.replace_case_sensitive {
            work = work.replace(&rule.replace_find, &rule.replace_with);
        } else {
            work = replace_case_insensitive_plain(&work, &rule.replace_find, &rule.replace_with);
        }
    }

    work = transform_case(&work, &rule.case_mode);

    if !date_token.is_empty() {
        work = match rule.date_mode.as_str() {
            "prefix" => format!("{date_token}_{work}"),
            "suffix" => format!("{work}_{date_token}"),
            "replace" => date_token.to_string(),
            _ => work,
        };
    }

    if !rule.prefix.is_empty() || !rule.suffix.is_empty() {
        work = format!("{}{work}{}", rule.prefix, rule.suffix);
    }

    if rule.numbering_enabled {
        let step = rule.numbering_step.max(1);
        let num = rule.numbering_start + index * step;
        let pad = rule.numbering_padding.clamp(1, 8);
        let num_str = format!("{num:0pad$}");
        let sep = &rule.numbering_separator;
        work = if rule.numbering_position == "prefix" {
            if work.is_empty() {
                num_str
            } else {
                format!("{num_str}{sep}{work}")
            }
        } else if work.is_empty() {
            num_str
        } else {
            format!("{work}{sep}{num_str}")
        };
    }

    if rule.preserve_extension && !ext.is_empty() {
        format!("{work}.{ext}")
    } else {
        work
    }
}

pub fn preview_bulk_rename(
    conn: &Connection,
    paths: &[String],
    rule: &RenameRule,
) -> Result<RenamePreviewResult, String> {
    let compiled_regex = if !rule.replace_find.is_empty() && rule.replace_regex {
        let re = RegexBuilder::new(&rule.replace_find)
            .case_insensitive(!rule.replace_case_sensitive)
            .build()
            .map_err(|e| format!("Invalid regular expression '{}': {e}", rule.replace_find))?;
        Some(re)
    } else {
        None
    };

    let mut items = Vec::with_capacity(paths.len());
    let mut moving_source_keys = HashSet::new();
    let mut target_counts: HashMap<String, usize> = HashMap::new();

    for (idx, raw_path) in paths.iter().enumerate() {
        let validated = match validate_existing_file(raw_path) {
            Ok(p) => p,
            Err(err) => {
                items.push(RenamePreviewItem {
                    old_path: raw_path.clone(),
                    old_name: Path::new(raw_path)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| raw_path.clone()),
                    new_path: raw_path.clone(),
                    new_name: String::new(),
                    status: "invalid".to_string(),
                    message: Some(err),
                });
                continue;
            }
        };

        let clean_old = clean_path_string(&validated);
        let old_name = validated
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let parent = validated
            .parent()
            .ok_or_else(|| format!("Missing parent directory for {clean_old}"))?;

        let meta = std::fs::metadata(&validated)
            .map_err(|e| format!("Failed to read metadata for {clean_old}: {e}"))?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let date_token = format_item_date(&validated, mtime, meta.len(), rule, conn);
        let new_name = apply_rule_to_name(
            &old_name,
            idx,
            &date_token,
            rule,
            compiled_regex.as_ref(),
        );
        let new_path_buf = parent.join(&new_name);
        let clean_new = clean_path_string(&new_path_buf);

        if let Err(err) = validate_filename(&new_name) {
            items.push(RenamePreviewItem {
                old_path: clean_old,
                old_name,
                new_path: clean_new,
                new_name,
                status: "invalid".to_string(),
                message: Some(err),
            });
            continue;
        }

        if clean_new == clean_old {
            items.push(RenamePreviewItem {
                old_path: clean_old,
                old_name,
                new_path: clean_new,
                new_name,
                status: "unchanged".to_string(),
                message: Some("Name unchanged".to_string()),
            });
            continue;
        }

        moving_source_keys.insert(path_key(&validated));
        *target_counts.entry(path_key(&new_path_buf)).or_insert(0) += 1;

        items.push(RenamePreviewItem {
            old_path: clean_old,
            old_name,
            new_path: clean_new,
            new_name,
            status: "ready".to_string(),
            message: None,
        });
    }

    // Second pass: flag intra-batch duplicates and external on-disk collisions
    for item in &mut items {
        if item.status != "ready" {
            continue;
        }
        let target_path = Path::new(&item.new_path);
        let key = path_key(target_path);

        if target_counts.get(&key).copied().unwrap_or(0) > 1 {
            item.status = "collision".to_string();
            item.message = Some("Multiple items in this batch resolve to the same target name.".to_string());
            continue;
        }

        // If target exists on disk and is NOT being vacated by this batch (or case-only rename of itself)
        if target_path.exists() && !moving_source_keys.contains(&key) {
            item.status = "collision".to_string();
            item.message = Some("A different file with that name already exists in the folder.".to_string());
        }
    }

    let ready_count = items.iter().filter(|i| i.status == "ready").count();
    let unchanged_count = items.iter().filter(|i| i.status == "unchanged").count();
    let collision_count = items.iter().filter(|i| i.status == "collision").count();
    let invalid_count = items.iter().filter(|i| i.status == "invalid").count();
    let can_execute = ready_count > 0 && collision_count == 0 && invalid_count == 0;

    Ok(RenamePreviewResult {
        items,
        ready_count,
        unchanged_count,
        collision_count,
        invalid_count,
        can_execute,
    })
}

/// Perform a two-phase atomic rename across `pairs` (`(from_path, to_path)`).
/// Supports Windows case-only renames and swap chains safely.
fn execute_two_phase_rename(pairs: &[(String, String)]) -> Result<(), String> {
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(pairs.len());

    // Phase 1: move every source to a unique sibling temp path
    for (idx, (from_s, to_s)) in pairs.iter().enumerate() {
        let from = PathBuf::from(from_s);
        let to = PathBuf::from(to_s);
        let parent = from
            .parent()
            .ok_or_else(|| format!("Missing parent dir for {from_s}"))?;
        let tmp = parent.join(format!(".metastudio_rn_{uid}_{idx}.tmp"));

        if let Err(err) = std::fs::rename(&from, &tmp) {
            // Rollback phase 1
            for (orig, staged_tmp, _) in staged.into_iter().rev() {
                let _ = std::fs::rename(&staged_tmp, &orig);
            }
            return Err(format!("Failed to stage '{from_s}': {err}"));
        }
        staged.push((from, tmp, to));
    }

    // Phase 2: move every temp path to its final destination
    let mut completed_indices = Vec::with_capacity(staged.len());
    for (idx, (_, tmp, to)) in staged.iter().enumerate() {
        if let Err(err) = std::fs::rename(tmp, to) {
            let msg = format!("Failed to rename to '{}': {err}", to.display());
            // Rollback already completed Phase 2 moves back to temp, then all back to original
            for done_idx in completed_indices.into_iter().rev() {
                let (_, ref d_tmp, ref d_to) = staged[done_idx];
                let _ = std::fs::rename(d_to, d_tmp);
            }
            for (orig, s_tmp, _) in staged.iter().rev() {
                let _ = std::fs::rename(s_tmp, orig);
            }
            return Err(msg);
        }
        completed_indices.push(idx);
    }

    Ok(())
}

pub fn execute_bulk_rename(
    conn: &mut Connection,
    paths: &[String],
    rule: &RenameRule,
) -> Result<RenameExecutionResult, String> {
    let preview = preview_bulk_rename(conn, paths, rule)?;
    if preview.collision_count > 0 || preview.invalid_count > 0 {
        return Err(format!(
            "Cannot execute rename: {} collision(s) and {} invalid name(s) detected.",
            preview.collision_count, preview.invalid_count
        ));
    }
    if preview.ready_count == 0 {
        return Err("No files have name changes to apply.".to_string());
    }

    let pairs: Vec<(String, String)> = preview
        .items
        .iter()
        .filter(|i| i.status == "ready")
        .map(|i| (i.old_path.clone(), i.new_path.clone()))
        .collect();

    execute_two_phase_rename(&pairs)?;

    let batch_id = uuid::Uuid::new_v4().to_string();
    let description = format!("Renamed {} file(s)", pairs.len());
    record_rename_batch(conn, &batch_id, &description, &pairs)?;

    Ok(RenameExecutionResult {
        batch_id,
        renamed_count: pairs.len(),
        items: preview.items,
    })
}

pub fn get_rename_history(conn: &Connection) -> Result<Vec<RenameBatchSummary>, String> {
    list_rename_batches(conn)
}

pub fn undo_rename_batch(conn: &mut Connection, batch_id: &str) -> Result<usize, String> {
    let (already_undone, pairs) = load_rename_batch_items(conn, batch_id)?;
    if already_undone {
        return Err("This rename batch has already been undone.".to_string());
    }
    if pairs.is_empty() {
        return Err("Rename batch has no items.".to_string());
    }

    // Reverse pairs: current is new_path -> restore to old_path
    let reverse_pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(old_p, new_p)| (new_p.clone(), old_p.clone()))
        .collect();

    let mut current_keys = HashSet::new();
    for (curr, _) in &reverse_pairs {
        validate_existing_file(curr)?;
        current_keys.insert(path_key(Path::new(curr)));
    }

    for (_, target_old) in &reverse_pairs {
        let target_path = Path::new(target_old);
        let key = path_key(target_path);
        if target_path.exists() && !current_keys.contains(&key) {
            return Err(format!(
                "Cannot undo safely: '{}' already exists on disk.",
                target_old
            ));
        }
    }

    execute_two_phase_rename(&reverse_pairs)?;
    mark_rename_batch_undone(conn, batch_id, &reverse_pairs)?;
    Ok(reverse_pairs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_database;

    fn base_rule() -> RenameRule {
        RenameRule {
            prefix: String::new(),
            suffix: String::new(),
            numbering_enabled: false,
            numbering_position: "suffix".to_string(),
            numbering_start: 1,
            numbering_step: 1,
            numbering_padding: 3,
            numbering_separator: "_".to_string(),
            replace_find: String::new(),
            replace_with: String::new(),
            replace_regex: false,
            replace_case_sensitive: false,
            remove_text: String::new(),
            case_mode: "none".to_string(),
            date_mode: "none".to_string(),
            date_source: "modified".to_string(),
            date_format: "%Y-%m-%d".to_string(),
            preserve_extension: true,
        }
    }

    #[test]
    fn previews_collisions_and_executes_then_undoes() {
        let dir = tempfile::tempdir().unwrap();
        let f1 = dir.path().join("IMG_Alpha.JPG");
        let f2 = dir.path().join("IMG_Beta.JPG");
        let existing = dir.path().join("shot_001.JPG");
        std::fs::write(&f1, b"one").unwrap();
        std::fs::write(&f2, b"two").unwrap();
        std::fs::write(&existing, b"keep").unwrap();

        let db_dir = tempfile::tempdir().unwrap();
        let mut conn = init_database(&db_dir.path().join("db.sqlite")).unwrap();

        let paths = vec![
            f1.to_string_lossy().to_string(),
            f2.to_string_lossy().to_string(),
        ];

        // Rule colliding with existing shot_001.JPG
        let mut bad_rule = base_rule();
        bad_rule.remove_text = "IMG_".to_string();
        bad_rule.replace_find = "Alpha|Beta".to_string();
        bad_rule.replace_with = "shot".to_string();
        bad_rule.replace_regex = true;
        bad_rule.numbering_enabled = true;
        let bad_preview = preview_bulk_rename(&conn, &paths, &bad_rule).unwrap();
        assert_eq!(bad_preview.collision_count, 1);
        assert!(!bad_preview.can_execute);

        // Valid rule with case change + prefix + sequential numbering
        let mut good_rule = base_rule();
        good_rule.remove_text = "IMG_".to_string();
        good_rule.case_mode = "lower".to_string();
        good_rule.prefix = "trip_".to_string();
        good_rule.numbering_enabled = true;
        good_rule.numbering_start = 10;
        good_rule.numbering_padding = 2;

        let res = execute_bulk_rename(&mut conn, &paths, &good_rule).unwrap();
        assert_eq!(res.renamed_count, 2);

        let expected1 = dir.path().join("trip_alpha_10.JPG");
        let expected2 = dir.path().join("trip_beta_11.JPG");
        assert!(expected1.is_file());
        assert!(expected2.is_file());
        assert!(!f1.exists());
        assert!(!f2.exists());

        let undone = undo_rename_batch(&mut conn, &res.batch_id).unwrap();
        assert_eq!(undone, 2);
        assert!(f1.is_file());
        assert!(f2.is_file());
        assert!(!expected1.exists());
        assert!(!expected2.exists());
    }

    #[test]
    fn handles_windows_case_only_and_swap_chain_renames() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("A_Photo.jpg");
        let b = dir.path().join("B_Photo.jpg");
        std::fs::write(&a, b"A").unwrap();
        std::fs::write(&b, b"B").unwrap();

        let db_dir = tempfile::tempdir().unwrap();
        let mut conn = init_database(&db_dir.path().join("db.sqlite")).unwrap();

        let mut rule = base_rule();
        rule.case_mode = "lower".to_string();
        let paths = vec![
            a.to_string_lossy().to_string(),
            b.to_string_lossy().to_string(),
        ];

        let res = execute_bulk_rename(&mut conn, &paths, &rule).unwrap();
        assert_eq!(res.renamed_count, 2);
        let lower_a = dir.path().join("a_photo.jpg");
        // Verify exact case on Windows filesystem
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(names.contains(&"a_photo.jpg".to_string()));
        assert!(names.contains(&"b_photo.jpg".to_string()));
        assert!(lower_a.is_file());
    }
}
