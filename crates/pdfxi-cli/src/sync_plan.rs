//! `pdfxi sync-plan`: compare a local folder with a shared folder.
//!
//! Both folders are read; no file is copied, changed or deleted. A file is the
//! same on both sides when its SHA-256 is. When it differs, nobody can tell
//! from the folders alone which side is newer, so the plan says `resolve`. The
//! same holds for two names that differ only in upper and lower case, which are
//! one file on Windows.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, bail};
use pdfxi_app::shared_folder::{
    MAX_SYNC_ITEMS, SharedFolderSource, SyncAction, SyncItem, SyncPlan, WorkspaceDescriptor,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Maximum directory depth.
const MAX_DEPTH: usize = 32;

/// One planned step.
#[derive(Serialize)]
struct StepRow {
    path: String,
    /// `upload`, `download`, `keep` or `resolve`.
    action: &'static str,
}

/// JSON shape of `pdfxi sync-plan`.
#[derive(Serialize)]
struct PlanReport {
    local: String,
    shared: String,
    /// Files that differ on both sides.
    conflicts: usize,
    steps: Vec<StepRow>,
}

/// `pdfxi sync-plan`.
pub(crate) fn run(local: &Path, shared: &Path, json: bool) -> anyhow::Result<()> {
    let root =
        std::path::absolute(shared).with_context(|| format!("resolve {}", shared.display()))?;
    // Both sides are described relative to the shared root.
    let source = SharedFolderSource::new(root.to_string_lossy())
        .with_context(|| format!("shared folder {}", shared.display()))?;
    let plan = SyncPlan::build(&describe(&source, local)?, &describe(&source, shared)?)?;
    let mut steps: Vec<StepRow> = plan
        .steps()
        .iter()
        .map(|step| StepRow {
            path: step.path.clone(),
            action: match step.action {
                SyncAction::Upload => "upload",
                SyncAction::Download => "download",
                SyncAction::Keep => "keep",
                SyncAction::Resolve => "resolve",
            },
        })
        .collect();
    // Following "upload Report.pdf" and "download report.pdf" would lose one.
    let names = |action: &str| -> HashSet<String> {
        let chosen = steps.iter().filter(|step| step.action == action);
        chosen.map(|step| step.path.to_lowercase()).collect()
    };
    let (up, down) = (names("upload"), names("download"));
    for step in &mut steps {
        let name = step.path.to_lowercase();
        if up.contains(&name) && down.contains(&name) {
            step.action = "resolve";
        }
    }
    let report = PlanReport {
        local: local.display().to_string(),
        shared: shared.display().to_string(),
        conflicts: steps.iter().filter(|step| step.action == "resolve").count(),
        steps,
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for step in &report.steps {
            println!("{:<9}{}", step.action, step.path);
        }
        println!(
            "{} files, {} conflicts",
            report.steps.len(),
            report.conflicts
        );
    }
    Ok(())
}

/// List the PDF files of one folder with a digest as the revision.
fn describe(source: &SharedFolderSource, folder: &Path) -> anyhow::Result<WorkspaceDescriptor> {
    if !folder.is_dir() {
        bail!("{} is not a folder", folder.display());
    }
    let mut descriptor = WorkspaceDescriptor::new(source);
    let mut waiting = vec![(folder.to_path_buf(), String::new(), 0)];
    while let Some((path, prefix, depth)) = waiting.pop() {
        if depth > MAX_DEPTH {
            bail!(
                "folders are nested deeper than {MAX_DEPTH} in {}",
                folder.display()
            );
        }
        for entry in std::fs::read_dir(&path).with_context(|| format!("read {}", path.display()))? {
            let entry = entry.with_context(|| format!("read {}", path.display()))?;
            // A link could leave the folder, so links are not followed.
            let kind = entry.file_type()?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                bail!("{} has a name that is not text", entry.path().display());
            };
            let relative = format!("{prefix}{name}");
            if kind.is_dir() {
                waiting.push((entry.path(), relative + "/", depth + 1));
            } else if kind.is_file()
                && Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
            {
                if descriptor.items().len() >= MAX_SYNC_ITEMS {
                    bail!(
                        "{} has more than {MAX_SYNC_ITEMS} PDF files",
                        folder.display()
                    );
                }
                let mut file = std::fs::File::open(entry.path())
                    .with_context(|| format!("read {}", entry.path().display()))?;
                let mut digest = Sha256::new();
                let size = std::io::copy(&mut file, &mut digest)?;
                let revision: String = digest
                    .finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                descriptor =
                    descriptor.with_item(SyncItem::new(source, &relative, revision, size)?)?;
            }
        }
    }
    Ok(descriptor)
}
