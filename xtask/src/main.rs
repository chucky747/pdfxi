//! Workspace automation for PDFXI.
//!
//! `xtask` is the single entry point for verification, claims, the task board,
//! and the goal gate. Agents call it instead of inventing ad-hoc scripts.

mod bench;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, ExitStatus};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

const REQUIRED_M0_PATHS: &[&str] = &[
    "AGENTS.md",
    "RULES.md",
    "KANBAN-WORKFLOW.md",
    ".gitignore",
    "Cargo.toml",
    "rust-toolchain.toml",
    "docs/GOAL.md",
    "docs/PLAN.md",
    "docs/ARCHITECTURE.md",
    "docs/FEATURES.md",
    "docs/features.toml",
    "docs/ORCHESTRATION.md",
    "docs/TESTING.md",
    "docs/MEMORY.md",
    "opencode.json",
    ".opencode/agents/orchestrator.md",
    "orchestration/BOARD.md",
    "scripts/goal.ps1",
];

const ALLOWED_STATUS: &[&str] = &[
    "planned",
    "in-progress",
    "verified",
    "library",
    "model",
    "replaced",
    "deferred",
];
const ALLOWED_HOSTS: &[&str] = &["gui", "cli"];

#[derive(Debug, Parser)]
#[command(name = "xtask", about = "PDFXI workspace automation")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Format, lint, test, and document the workspace.
    Verify {
        /// Skip the slower documentation build.
        #[arg(long)]
        no_docs: bool,
    },
    /// Verify a milestone or the whole goal contract.
    GoalVerify {
        /// Milestone to verify, for example M0.
        #[arg(long)]
        milestone: Option<String>,
        /// Verify the complete goal.
        #[arg(long)]
        all: bool,
        /// Skip the clean-worktree check (development only).
        #[arg(long)]
        allow_dirty: bool,
    },
    /// Validate the feature matrix.
    Features {
        #[command(subcommand)]
        command: FeatureCommand,
    },
    /// Claim a task for a lane.
    Claim {
        task: String,
        #[arg(long)]
        lane: String,
    },
    /// Release a task claim.
    Release { task: String },
    /// List queued tasks whose dependencies are verified and paths are unclaimed.
    Ready,
    /// Regenerate orchestration/BOARD.md from task files.
    Board,
    /// Check documentation links and required pages.
    Docs,
    /// Run the deterministic performance benchmarks and budget gate.
    Bench {
        /// Emit an informational report; never exit non-zero on a breach.
        #[arg(long)]
        report: bool,
        /// Gate on regression thresholds (default behavior; kept for scripts).
        #[arg(long)]
        check: bool,
        /// Write the current report as the committed baseline, then exit.
        #[arg(long)]
        update_baseline: bool,
    },
    /// Run the smoke corpus. M0 is a no-op.
    Corpus {
        #[command(subcommand)]
        command: CorpusCommand,
    },
    /// Build, install, exercise and uninstall the smoke-identity installer.
    InstallerTest,
    /// Run the complete local CI gate and write `target/ci/ci-report.md`.
    Ci,
    /// Run scripted human-like journeys against a viewer using UI Automation.
    E2e {
        /// Journey suite to run.
        #[arg(long, default_value = "smoke")]
        suite: String,
        /// Viewer executable; defaults to the per-user installed build.
        #[arg(long)]
        exe: Option<PathBuf>,
        /// Artifact directory; defaults to target/e2e.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Run only this journey id (comma-separated ids are accepted).
        #[arg(long)]
        journey: Option<String>,
        /// Companion CLI used by saved-file text assertions.
        #[arg(long)]
        cli: Option<PathBuf>,
        /// PDFium shared library; it must be `pdfium.dll` beside the resolved
        /// viewer, because a release build loads no other path. Pass it to
        /// assert the file is there before the run.
        #[arg(long)]
        pdfium_path: Option<PathBuf>,
        /// List discovered journeys without launching a viewer.
        #[arg(long)]
        list: bool,
        /// Check that every Capability variant is mapped by a journey, then exit.
        /// Needs neither a suite nor a viewer.
        #[arg(long)]
        coverage: bool,
        /// Keep the isolated profile after the run.
        #[arg(long)]
        keep: bool,
        /// Enable pointer-input journey steps (click/drag/wheel). Off by default.
        #[arg(long)]
        pointer_input: bool,
    },
}

#[derive(Debug, Subcommand)]
enum FeatureCommand {
    /// Validate every feature row.
    Verify,
    /// Merge lane fragments into docs/features.toml.
    Apply {
        /// Remove successfully applied fragments.
        #[arg(long)]
        clean: bool,
        /// Apply only the fragment for this task ID.
        #[arg(long)]
        task: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum CorpusCommand {
    /// Run the smoke corpus.
    Smoke,
}

#[derive(Debug, Deserialize, Serialize)]
struct Task {
    id: String,
    title: String,
    lane: String,
    status: String,
    priority: String,
    #[serde(default)]
    owns: Vec<String>,
    #[serde(default)]
    depends_on: Vec<String>,
    acceptance: String,
    #[serde(default)]
    evidence: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct Claim {
    task: String,
    lane: String,
    owns: Vec<String>,
    created_unix: u64,
}

#[derive(Debug, Deserialize, Serialize)]
struct FeatureRow {
    id: String,
    domain: String,
    title: String,
    priority: String,
    status: String,
    #[serde(default)]
    host: String,
    #[serde(default)]
    tests: Vec<String>,
    #[serde(default)]
    docs: Option<toml::Value>,
    #[serde(default)]
    evidence: String,
    #[serde(default)]
    notes: String,
}

#[derive(Debug, Deserialize)]
struct FeatureFile {
    #[serde(default)]
    feature: Vec<FeatureRow>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Verify { no_docs } => verify(no_docs),
        Command::GoalVerify {
            milestone,
            all,
            allow_dirty,
        } => goal_verify(milestone.as_deref(), all, allow_dirty),
        Command::Features { command } => match command {
            FeatureCommand::Verify => features_verify(),
            FeatureCommand::Apply { clean, task } => features_apply(clean, task.as_deref()),
        },
        Command::Claim { task, lane } => claim(&task, &lane),
        Command::Release { task } => release(&task),
        Command::Ready => ready(),
        Command::Board => board(),
        Command::Docs => docs(),
        Command::Bench {
            report,
            check: _,
            update_baseline,
        } => bench_command(report, update_baseline),
        Command::Corpus { command } => match command {
            CorpusCommand::Smoke => corpus_smoke(),
        },
        Command::InstallerTest => installer_test(),
        Command::Ci => ci(),
        Command::E2e {
            suite,
            exe,
            out,
            journey,
            cli,
            pdfium_path,
            list,
            coverage,
            keep,
            pointer_input,
        } => e2e(E2eRunOptions {
            suite: &suite,
            exe: exe.as_deref(),
            out: out.as_deref(),
            journey: journey.as_deref(),
            cli: cli.as_deref(),
            pdfium_path: pdfium_path.as_deref(),
            list,
            coverage,
            keep,
            pointer_input,
        }),
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in the workspace root")
        .to_path_buf()
}

fn run(program: &str, args: &[&str]) -> Result<()> {
    println!("$ {} {}", program, args.join(" "));
    let status = ProcessCommand::new(program)
        .args(args)
        .current_dir(root())
        .status()
        .with_context(|| format!("failed to start {program}"))?;
    ensure_status(program, status)
}

fn ensure_status(program: &str, status: ExitStatus) -> Result<()> {
    if status.success() {
        Ok(())
    } else {
        bail!("{program} failed with {status}")
    }
}

fn verify(no_docs: bool) -> Result<()> {
    run("cargo", &["fmt", "--all", "--check"])?;
    run(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    run("cargo", &["test", "--workspace"])?;
    run_feature_tests()?;
    if !no_docs {
        // Single-threaded rustdoc: parallel workspace docs deadlock on this
        // host (T-0369 evidence), and the local gate must be reproducible.
        run("cargo", &["doc", "--workspace", "--no-deps", "-j", "1"])?;
    }
    features_verify()?;
    println!("VERIFY OK");
    Ok(())
}

/// Run the complete local gate that replaces GitHub CI.
///
/// The report is written even when a step fails, so the last local run is
/// inspectable without scraping the terminal.
fn ci() -> Result<()> {
    let report_dir = root().join("target").join("ci");
    fs::create_dir_all(&report_dir)
        .with_context(|| format!("create local CI report directory {}", report_dir.display()))?;
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    println!("LOCAL CI start unix={started}");

    let result = (|| -> Result<()> {
        verify(false)?;
        deny_check()?;
        docs()?;
        bench_command(false, false)?;
        installer_test()?;
        e2e_ci_step()?;
        screen_reader_smoke()?;
        signature_check()?;
        Ok(())
    })();

    let status = if result.is_ok() { "PASS" } else { "FAIL" };
    let report = format!(
        "# PDFXI local CI\n\n\
         - started_unix: {started}\n\
         - status: {status}\n\
         - host: Windows (the only verified target)\n\n\
         Steps: `cargo xtask verify` (fmt, clippy, tests, doc -j 1, feature \
         matrix), `cargo deny check`, `cargo xtask docs` (mdBook when MDBOOK is \
         available), `cargo xtask bench`, `cargo xtask installer-test`, the \
         smoke e2e journey step (`cargo xtask e2e --suite smoke --exe <built \
         viewer>`, built locally rather than requiring a per-user install), the \
         NVDA screen-reader smoke, and the Authenticode signature check.\n\n\
         GitHub CI is not used. This local run is the verified gate.\n"
    );
    let path = report_dir.join("ci-report.md");
    fs::write(&path, report).with_context(|| format!("write {}", path.display()))?;
    if result.is_ok() {
        println!("LOCAL CI OK: {}", path.display());
    } else {
        println!("LOCAL CI FAILED: {}", path.display());
    }
    result
}

/// Run a PowerShell script from the repository root with explicit arguments.
fn run_powershell_script(script: &str, args: &[String]) -> Result<()> {
    let path = root().join(script);
    if !path.is_file() {
        bail!("missing local CI script: {}", path.display());
    }
    let mut command = vec![
        "-NoProfile".to_owned(),
        "-ExecutionPolicy".to_owned(),
        "Bypass".to_owned(),
        "-File".to_owned(),
        path.to_string_lossy().into_owned(),
    ];
    command.extend_from_slice(args);
    println!("$ powershell {}", command.join(" "));
    let status = ProcessCommand::new("powershell")
        .args(&command)
        .current_dir(root())
        .status()
        .with_context(|| format!("failed to start PowerShell for {script}"))?;
    ensure_status("powershell", status)
}

/// Locate the per-user installed viewer. The local gate runs against the
/// installed build, not a developer target directory.
fn installed_viewer() -> Result<PathBuf> {
    let local = env::var_os("LOCALAPPDATA")
        .context("LOCALAPPDATA is not set; the installed viewer path is unknown")?;
    let path = PathBuf::from(local)
        .join("Programs")
        .join("PDFXI")
        .join("pdfxi-ui.exe");
    if !path.is_file() {
        bail!(
            "installed viewer not found: {} (build and install the package first)",
            path.display()
        );
    }
    Ok(path)
}

/// Run the real NVDA screen-reader smoke against the installed viewer.
fn screen_reader_smoke() -> Result<()> {
    let viewer = installed_viewer()?;
    let out = root().join("target").join("tmp").join("screen-reader-ci");
    run_powershell_script(
        "scripts/screen-reader-smoke.ps1",
        &[
            "-Exe".to_owned(),
            viewer.to_string_lossy().into_owned(),
            "-OutDir".to_owned(),
            out.to_string_lossy().into_owned(),
        ],
    )
}

/// Verify Authenticode signatures when a signing certificate is configured.
/// An unsigned build is reported, never inferred as signed.
fn signature_check() -> Result<()> {
    if env::var_os("PDFXI_SIGN_THUMBPRINT").is_none() {
        println!("SIGNATURE CHECK skipped: PDFXI_SIGN_THUMBPRINT not set (unsigned build)");
        return Ok(());
    }
    let viewer = installed_viewer()?;
    let cli = viewer.with_file_name("pdfxi.exe");
    run_powershell_script(
        "scripts/verify-signatures.ps1",
        &[
            "-Viewer".to_owned(),
            viewer.to_string_lossy().into_owned(),
            "-Cli".to_owned(),
            cli.to_string_lossy().into_owned(),
            "-Require".to_owned(),
        ],
    )
}

fn milestone_required_rows(milestone: &str) -> Option<&'static [&'static str]> {
    // Milestone gates mirror docs/PLAN.md. They are a subset of the full
    // matrix: `goal-verify --all` still requires every row to be verified,
    // replaced, or a P3 deferred row waived by an existing ADR.
    match milestone {
        "M0" => Some(&[]),
        "M1" => Some(&[
            "STD-011", "STD-012", "AUTO-009", "AUTO-010", "VIEW-002", "VIEW-003", "VIEW-016",
        ]),
        "M2" => Some(&[
            "CREATE-003",
            "CREATE-004",
            "CREATE-005",
            "CREATE-009",
            "VIEW-004",
            "VIEW-005",
            "VIEW-006",
            "VIEW-007",
            "EDIT-008",
            "EDIT-009",
            "EDIT-011",
            "EXPORT-006",
            "EXPORT-007",
            "PRINT-001",
            "PRINT-007",
        ]),
        "M3" => Some(&[
            "EDIT-001",
            "EDIT-002",
            "EDIT-003",
            "EDIT-004",
            "EDIT-012",
            "EDIT-013",
            "EDIT-015",
            "FORMS-001",
            "FORMS-002",
            "FORMS-003",
            "FORMS-004",
            "FORMS-005",
            "FORMS-008",
            "FORMS-009",
            "FORMS-010",
            "SEC-001",
            "SEC-002",
            "SEC-004",
            "SEC-005",
            "SEC-006",
            "SEC-008",
            "SEC-009",
            "AUTO-004",
        ]),
        "M4" => Some(&[
            "SEC-003",
            "SEC-007",
            "STD-001",
            "STD-002",
            "STD-004",
            "STD-005",
            "STD-006",
            "STD-007",
            "STD-008",
            "STD-009",
            "STD-010",
            "PRINT-002",
            "PRINT-003",
            "PRINT-004",
            "PRINT-005",
            "PRINT-006",
            "PRINT-008",
            "EXPORT-008",
        ]),
        "M5" => Some(&[
            "CREATE-001",
            "CREATE-002",
            "CREATE-006",
            "CREATE-007",
            "CREATE-008",
            "CREATE-010",
            "CREATE-011",
            "CREATE-012",
            "CREATE-013",
            "CREATE-014",
            "EXPORT-001",
            "EXPORT-002",
            "EXPORT-003",
            "EXPORT-004",
            "EXPORT-005",
            "EXPORT-009",
            "PLAT-003",
            "PLAT-004",
        ]),
        "M6" => Some(&[
            "AUTO-001",
            "AUTO-002",
            "AUTO-003",
            "AUTO-005",
            "AUTO-006",
            "AUTO-007",
            "AUTO-008",
            "REVIEW-001",
            "REVIEW-002",
            "REVIEW-003",
            "REVIEW-004",
            "REVIEW-005",
            "REVIEW-006",
            "REVIEW-007",
            "REVIEW-008",
            "REVIEW-009",
            "ACCESS-001",
            "ACCESS-002",
            "ACCESS-003",
            "ACCESS-004",
            "ACCESS-005",
            "ACCESS-006",
            "VIEW-012",
            "VIEW-013",
            "VIEW-014",
            "VIEW-015",
        ]),
        "M7" => Some(&[
            "PLAT-001",
            "PLAT-002",
            "PLAT-005",
            "PLAT-006",
            "PLAT-007",
            "MANAGE-002",
            "MANAGE-003",
            "MANAGE-004",
            "MANAGE-005",
            "MANAGE-006",
            "MEDIA-001",
            "MEDIA-002",
            "MEDIA-003",
            "MEDIA-004",
            "MEDIA-005",
            "VIEW-018",
        ]),
        _ => None,
    }
}

// AC-04: a valid tracking status is not necessarily a delivered feature.
fn meets_parity(status: &str) -> bool {
    matches!(status, "verified" | "replaced")
}

/// Extract the first four-digit `ADR NNNN` reference from a feature row note.
fn cited_adr_number(notes: &str) -> Option<String> {
    for (index, _) in notes.match_indices("ADR ") {
        let rest = &notes[index + 4..];
        let digits: String = rest
            .chars()
            .take(4)
            .take_while(|character| character.is_ascii_digit())
            .collect();
        if digits.len() == 4 {
            return Some(digits);
        }
    }
    None
}

/// Whether `docs/decisions/` contains a markdown ADR numbered `NNNN`.
fn adr_document_exists(number: &str) -> bool {
    let prefix = format!("{number}-");
    let Ok(entries) = fs::read_dir(root().join("docs/decisions")) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        entry.file_name().to_string_lossy().starts_with(&prefix)
            && path.extension().and_then(|value| value.to_str()) == Some("md")
    })
}

/// AC-04 owner waiver: a P3 `deferred` row whose notes cite an existing ADR.
/// The row keeps its honest `deferred` status.
fn deferred_waiver_adr(row: &FeatureRow) -> Option<String> {
    if row.priority != "P3" || row.status != "deferred" {
        return None;
    }
    let number = cited_adr_number(&row.notes)?;
    adr_document_exists(&number).then_some(number)
}

fn goal_verify(milestone: Option<&str>, all: bool, allow_dirty: bool) -> Result<()> {
    if !all && milestone.is_none() {
        bail!("pass --milestone M0 or --all");
    }
    if all && milestone.is_some() {
        bail!("--all and --milestone are mutually exclusive");
    }

    for path in REQUIRED_M0_PATHS {
        if !root().join(path).exists() {
            bail!("required path missing: {path}");
        }
    }
    features_verify()?;

    if let Some(milestone) = milestone {
        let required = milestone_required_rows(milestone).ok_or_else(|| {
            anyhow::anyhow!("unknown milestone {milestone}; expected M0 through M7")
        })?;
        let rows = load_features()?;
        let missing: Vec<&str> = required
            .iter()
            .copied()
            .filter(|id| {
                !rows.iter().any(|row| {
                    row.id == *id
                        && (meets_parity(&row.status) || deferred_waiver_adr(row).is_some())
                })
            })
            .collect();
        if !missing.is_empty() {
            bail!(
                "{} requires these feature rows to be verified, replaced or waived by an existing ADR: {}",
                milestone,
                missing.join(", ")
            );
        }
        run("cargo", &["fmt", "--all", "--check"])?;
        run("cargo", &["test", "--workspace"])?;
        run_feature_tests()?;
        run("cargo", &["doc", "--workspace", "--no-deps"])?;
        if !allow_dirty {
            require_clean_worktree()?;
        }
        let sha = git_sha()?;
        println!("MILESTONE {milestone} VERIFIED: {sha} unix={}", now_unix());
        return Ok(());
    }

    // Full goal: every feature must be verified, replaced, or a P3 deferred
    // row whose notes cite an existing ADR recording the owner waiver.
    let rows = load_features()?;
    let unfinished: Vec<&FeatureRow> = rows
        .iter()
        .filter(|row| !meets_parity(&row.status) && deferred_waiver_adr(row).is_none())
        .collect();
    if !unfinished.is_empty() {
        for row in unfinished.iter().take(20) {
            eprintln!(
                "unfinished feature: {} ({}) status={}",
                row.id, row.title, row.status
            );
        }
        bail!(
            "{} feature rows are not verified, replaced or waived by an existing ADR",
            unfinished.len()
        );
    }
    for row in &rows {
        if row.priority != "P3" && row.status == "deferred" {
            bail!(
                "P0/P1/P2 feature {} cannot be deferred without an ADR",
                row.id
            );
        }
        if row.status == "deferred" && deferred_waiver_adr(row).is_none() {
            bail!(
                "deferred feature {} needs a P3 row, a note and an existing ADR reference",
                row.id
            );
        }
    }

    verify(false)?;
    if !allow_dirty {
        require_clean_worktree()?;
    }
    let sha = git_sha()?;
    println!("GOAL VERIFIED: {sha} unix={}", now_unix());
    Ok(())
}

fn require_clean_worktree() -> Result<()> {
    let output = ProcessCommand::new("git")
        .args(["status", "--porcelain"])
        .current_dir(root())
        .output()
        .context("failed to run git status")?;
    if !output.status.success() {
        bail!("git status failed");
    }
    let dirty = String::from_utf8_lossy(&output.stdout);
    if !dirty.trim().is_empty() {
        bail!("worktree is not clean:\n{dirty}");
    }
    Ok(())
}

fn git_sha() -> Result<String> {
    let output = ProcessCommand::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root())
        .output()
        .context("failed to run git rev-parse")?;
    if !output.status.success() {
        bail!("git rev-parse HEAD failed");
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn load_features() -> Result<Vec<FeatureRow>> {
    let path = root().join("docs/features.toml");
    let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let file: FeatureFile = toml::from_str(&text).context("parse docs/features.toml")?;
    Ok(file.feature)
}

/// Extract the final path segment from a `docs/features.toml` test citation.
///
/// The matrix uses module paths (`ui::tests::name`), crate-qualified paths
/// (`pdfxi-edit::annotation::tests::name`), file-qualified paths
/// (`cli.rs::name`), and bare symbols (`name`). In every shape the symbol that
/// must resolve to a `#[test]` function is the final `::`-separated segment.
fn citation_symbol(citation: &str) -> Option<&str> {
    let trimmed = citation.trim();
    if trimmed.is_empty() {
        return None;
    }
    let symbol = trimmed.rsplit("::").next().unwrap_or(trimmed);
    let mut chars = symbol.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return None,
    }
    if chars.all(|character| character.is_ascii_alphanumeric() || character == '_') {
        Some(symbol)
    } else {
        None
    }
}

/// Return the function name when `text` begins with a function item.
fn fn_item_name(text: &str) -> Option<String> {
    let mut rest = text.trim_start();
    if rest.starts_with("pub(") {
        let close = rest.find(')')?;
        rest = rest[close + 1..].trim_start();
    } else if let Some(after) = rest.strip_prefix("pub ") {
        rest = after.trim_start();
    }
    loop {
        let mut stripped = false;
        for modifier in ["async ", "unsafe ", "const "] {
            if let Some(after) = rest.strip_prefix(modifier) {
                rest = after.trim_start();
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    let rest = rest.strip_prefix("fn ")?;
    let name: String = rest
        .chars()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// Collect the names of functions annotated with `#[test]` in one source file.
///
/// The scanner is line based so a commented-out or quoted `#[test]` does not
/// create an entry. Multi-line attributes between `#[test]` and `fn` are
/// tracked with a bracket depth so feature-gated tests still resolve.
#[cfg(test)]
fn test_fn_names(source: &str) -> Vec<String> {
    test_fn_sites(source)
        .into_iter()
        .map(|(name, _ignored)| name)
        .collect()
}

/// Collect test functions and whether they carry `#[ignore]`.
fn test_fn_sites(source: &str) -> Vec<(String, bool)> {
    let mut sites = Vec::new();
    let mut attributes: Vec<String> = Vec::new();
    let mut attribute_depth = 0usize;
    for line in source.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if attribute_depth > 0 {
            attributes.push(line.to_owned());
            attribute_depth += line.matches('[').count();
            attribute_depth = attribute_depth.saturating_sub(line.matches(']').count());
            continue;
        }
        if line.starts_with("//") {
            continue;
        }
        if line.starts_with("#[") {
            attributes.push(line.to_owned());
            if let Some(stripped) = line.strip_prefix("#[test]")
                && let Some(name) = fn_item_name(stripped.trim_start())
            {
                sites.push((
                    name,
                    attributes
                        .iter()
                        .any(|attribute| attribute.contains("#[ignore")),
                ));
                attributes.clear();
            }
            let opens = line.matches('[').count();
            let closes = line.matches(']').count();
            if opens > closes {
                attribute_depth = opens - closes;
            }
            continue;
        }
        if let Some(name) = fn_item_name(line) {
            let is_test = attributes
                .iter()
                .any(|attribute| attribute.starts_with("#[test]"));
            if is_test {
                let ignored = attributes
                    .iter()
                    .any(|attribute| attribute.contains("#[ignore"));
                sites.push((name, ignored));
            }
            attributes.clear();
        } else if !line.starts_with('#') {
            attributes.clear();
        }
    }
    sites
}

/// Recursively collect `*.rs` files below `directory`.
fn collect_rust_sources(directory: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory).with_context(|| format!("read {}", directory.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_rust_sources(&path, out)?;
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// One resolved `#[test]` site: the host it exercises and whether it is ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TestSite {
    ignored: bool,
    host: Option<&'static str>,
}

/// The host a test file exercises, from its path below `crates/`.
///
/// The viewer's crate also holds models that no window uses, so only its window
/// code and its integration tests are desktop evidence (BUG-163).
fn test_host(relative: &Path) -> Option<&'static str> {
    let path = relative.to_string_lossy().replace('\\', "/");
    let viewer = [
        "pdfxi-app/src/ui.rs",
        "pdfxi-app/src/ui/",
        "pdfxi-app/src/shell/",
        "pdfxi-app/tests/",
    ];
    if viewer.iter().any(|prefix| path.starts_with(prefix)) {
        Some("gui")
    } else if path.starts_with("pdfxi-cli/") {
        Some("cli")
    } else {
        None
    }
}

/// Whether a cited test that runs exercises the claimed host.
fn host_is_covered(host: &str, cited: &[&TestSite]) -> bool {
    cited
        .iter()
        .any(|site| !site.ignored && site.host == Some(host))
}

/// Index every `#[test]` function under `crates/` with its host and ignore
/// state. Duplicate names are kept as separate sites so a citation can name a
/// test in more than one crate without hiding an ignored copy.
fn workspace_test_sites() -> Result<BTreeMap<String, Vec<TestSite>>> {
    let crates = root().join("crates");
    let mut sources = Vec::new();
    collect_rust_sources(&crates, &mut sources)?;
    let mut sites: BTreeMap<String, Vec<TestSite>> = BTreeMap::new();
    for source in sources {
        let text =
            fs::read_to_string(&source).with_context(|| format!("read {}", source.display()))?;
        let host = source.strip_prefix(&crates).ok().and_then(test_host);
        for (name, ignored) in test_fn_sites(&text) {
            sites
                .entry(name)
                .or_default()
                .push(TestSite { ignored, host });
        }
    }
    Ok(sites)
}

/// Locate a PDFium shared library using the same candidates as the renderer.
fn pdfium_library_candidates() -> Vec<PathBuf> {
    let library = if cfg!(windows) {
        "pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    };
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("PDFIUM_PATH")
        && !path.is_empty()
    {
        candidates.push(PathBuf::from(path));
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            Path::new(&local_app_data)
                .join("pdfxi")
                .join("pdfium")
                .join("bin")
                .join(library),
        );
    }
    candidates.push(root().join(library));
    if let Ok(current) = std::env::current_dir() {
        candidates.push(current.join(library));
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|directory| directory.join(library)));
    }
    candidates
}

/// Fail early with an actionable message when the native PDFium library is absent.
fn require_pdfium() -> Result<()> {
    if pdfium_library_candidates()
        .iter()
        .any(|candidate| candidate.is_file())
    {
        return Ok(());
    }
    bail!(
        "the `pdfium` feature tests need the native PDFium library, but none of the \
         candidate paths exist. Run `./scripts/fetch-pdfium.ps1` (which installs \
         $LOCALAPPDATA/pdfxi/pdfium/bin/pdfium.dll) or set PDFIUM_PATH to the library file."
    )
}

/// Run the tests that the default workspace build would compile out.
fn run_feature_tests() -> Result<()> {
    require_pdfium()?;
    run(
        "cargo",
        &["test", "-p", "pdfxi-app", "--features", "ui,pdfium"],
    )?;
    run(
        "cargo",
        &["test", "-p", "pdfxi-render", "--features", "pdfium"],
    )?;
    Ok(())
}

fn deny_check() -> Result<()> {
    run("cargo", &["deny", "check"])
}

fn features_verify() -> Result<()> {
    let rows = load_features()?;
    if rows.is_empty() {
        bail!("docs/features.toml has no [[feature]] rows");
    }
    let sites = workspace_test_sites()?;
    let mut ids = BTreeSet::new();
    let mut verified = 0usize;
    let mut gui = 0usize;
    let mut cli = 0usize;
    let mut unresolved = Vec::new();
    let mut ignored_tests = Vec::new();
    let mut bad_evidence = Vec::new();
    let mut bad_hosts = Vec::new();
    let mut non_test_entries = Vec::new();
    for row in &rows {
        if !ids.insert(row.id.clone()) {
            bail!("duplicate feature id: {}", row.id);
        }
        if !ALLOWED_STATUS.contains(&row.status.as_str()) {
            bail!("invalid status '{}' for {}", row.status, row.id);
        }
        if !matches!(row.priority.as_str(), "P0" | "P1" | "P2" | "P3") {
            bail!("invalid priority '{}' for {}", row.priority, row.id);
        }
        if row.status == "verified" {
            verified += 1;
            if !ALLOWED_HOSTS.contains(&row.host.as_str()) {
                bail!(
                    "verified feature {} has host '{}'; expected gui or cli",
                    row.id,
                    row.host
                );
            }
            if row.host == "gui" {
                gui += 1;
            } else {
                cli += 1;
            }
            if row.tests.is_empty() {
                bail!("verified feature {} has no tests", row.id);
            }
            if !docs_present(&row.docs) {
                bail!("verified feature {} has no docs path", row.id);
            }
            if row.evidence.trim().is_empty() {
                bail!("verified feature {} has no evidence", row.id);
            }
            if !evidence_has_existing_path(&row.evidence) {
                bad_evidence.push(format!("{}: {}", row.id, row.evidence.trim()));
            }
        }
        let mut cited = Vec::new();
        for citation in &row.tests {
            match citation_symbol(citation) {
                Some(symbol) => match sites.get(symbol) {
                    Some(found) => {
                        if found.iter().all(|site| site.ignored) {
                            ignored_tests.push(format!("{}: {}", row.id, citation));
                        }
                        cited.extend(found);
                    }
                    None => unresolved.push(format!(
                        "{}: {} (no `#[test] fn {symbol}` in crates/)",
                        row.id, citation
                    )),
                },
                // A path-like entry with `::` still claims to name a test, so an
                // invalid leaf is a matrix error. Entries with no `::` that are
                // not identifiers are commands or prose in the `tests` array;
                // report them separately instead of pretending they are tests.
                None if citation.contains("::") => unresolved.push(format!(
                    "{}: {} (not a resolvable test citation)",
                    row.id, citation
                )),
                None => non_test_entries.push(format!("{}: {}", row.id, citation)),
            }
        }
        if row.status == "verified" && !host_is_covered(&row.host, &cited) {
            bad_hosts.push(format!(
                "{}: no cited test exercises its host '{}'",
                row.id, row.host
            ));
        }
    }
    if !non_test_entries.is_empty() {
        eprintln!(
            "warning: {} `tests` entr(ies) are not test citations and were skipped:",
            non_test_entries.len()
        );
        for entry in &non_test_entries {
            eprintln!("  {entry}");
        }
    }
    if !bad_evidence.is_empty() {
        bail!(
            "{} verified feature(s) have no existing repo evidence path:\n{}",
            bad_evidence.len(),
            bad_evidence.join("\n")
        );
    }
    if !ignored_tests.is_empty() {
        bail!(
            "{} cited test(s) are marked `#[ignore]`:\n{}",
            ignored_tests.len(),
            ignored_tests.join("\n")
        );
    }
    if !bad_hosts.is_empty() {
        bail!(
            "{} verified feature(s) name a host their cited tests do not cover:\n{}",
            bad_hosts.len(),
            bad_hosts.join("\n")
        );
    }
    if !unresolved.is_empty() {
        bail!(
            "{} cited test(s) do not resolve to a `#[test]` function:\n{}",
            unresolved.len(),
            unresolved.join("\n")
        );
    }
    println!(
        "FEATURES OK: {} rows, {} verified ({} gui, {} cli)",
        rows.len(),
        verified,
        gui,
        cli
    );
    Ok(())
}

/// Whether `evidence` names at least one repository path that exists.
///
/// Evidence may be prose around the path, but command output alone is no
/// longer accepted for a verified row: the reviewer must be able to open the
/// cited record.
fn evidence_has_existing_path(evidence: &str) -> bool {
    let root = root();
    for raw in evidence.split_whitespace() {
        let token = raw.trim_matches(|character: char| {
            matches!(
                character,
                '`' | '\'' | '"' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | ':' | '.' | '*'
            )
        });
        let token = token.strip_prefix("./").unwrap_or(token).replace('\\', "/");
        let token = token.trim_start_matches('/');
        if token.contains("..") {
            continue;
        }
        if ["docs/", "fixtures/", "crates/", "scripts/"]
            .iter()
            .any(|prefix| token.starts_with(prefix))
            && root.join(token).exists()
        {
            return true;
        }
    }
    false
}
fn docs_present(docs: &Option<toml::Value>) -> bool {
    match docs {
        Some(toml::Value::String(value)) => !value.trim().is_empty(),
        Some(toml::Value::Array(values)) => !values.is_empty(),
        Some(_) => true,
        None => false,
    }
}

fn features_apply(clean: bool, task: Option<&str>) -> Result<()> {
    let path = root().join("docs/features.toml");
    let mut main: toml::Value =
        toml::from_str(&fs::read_to_string(&path).context("read docs/features.toml")?)
            .context("parse docs/features.toml")?;
    let rows = main
        .get_mut("feature")
        .and_then(toml::Value::as_array_mut)
        .context("docs/features.toml has no feature array")?;

    let directory = root().join("orchestration/feature-updates");
    if !directory.exists() {
        println!("FEATURES APPLIED: 0 rows (no fragments)");
        return Ok(());
    }

    let mut updated = 0usize;
    let mut applied = Vec::new();
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        let fragment_path = entry.path();
        if fragment_path.extension().and_then(|value| value.to_str()) != Some("toml") {
            continue;
        }
        if let Some(task) = task {
            let stem = fragment_path.file_stem().and_then(|value| value.to_str());
            if stem != Some(task) {
                continue;
            }
        }
        let fragment: toml::Value = toml::from_str(&fs::read_to_string(&fragment_path)?)
            .with_context(|| format!("parse {}", fragment_path.display()))?;
        let Some(fragment_rows) = fragment.get("feature").and_then(toml::Value::as_array) else {
            continue;
        };
        for source in fragment_rows {
            let id = source
                .get("id")
                .and_then(toml::Value::as_str)
                .with_context(|| {
                    format!("fragment row without id in {}", fragment_path.display())
                })?;
            let target = rows
                .iter_mut()
                .find(|row| row.get("id").and_then(toml::Value::as_str) == Some(id))
                .with_context(|| format!("feature id {id} is not in docs/features.toml"))?;
            merge_feature_row(target, source)?;
            updated += 1;
        }
        applied.push(fragment_path);
    }

    fs::write(&path, toml::to_string_pretty(&main)?)?;
    if clean {
        for fragment in applied {
            fs::remove_file(&fragment)?;
        }
    }
    println!("FEATURES APPLIED: {updated} rows");
    features_verify()
}

fn merge_feature_row(target: &mut toml::Value, source: &toml::Value) -> Result<()> {
    let target = target
        .as_table_mut()
        .context("feature row is not a table")?;
    for key in ["status", "host", "tests", "docs", "evidence", "notes"] {
        if let Some(value) = source.get(key) {
            target.insert(key.to_owned(), value.clone());
        }
    }
    Ok(())
}

fn task_path(task: &str) -> PathBuf {
    root()
        .join("orchestration/tasks")
        .join(format!("{task}.json"))
}

fn claims_dir() -> PathBuf {
    root().join("orchestration/claims")
}

fn load_tasks() -> Result<Vec<Task>> {
    let dir = root().join("orchestration/tasks");
    let mut tasks = Vec::new();
    for entry in fs::read_dir(&dir).with_context(|| format!("read {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        let task: Task = serde_json::from_str(&text)
            .with_context(|| format!("parse task {}", path.display()))?;
        tasks.push(task);
    }
    tasks.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(tasks)
}

fn claim(task_id: &str, lane: &str) -> Result<()> {
    let path = task_path(task_id);
    let text =
        fs::read_to_string(&path).with_context(|| format!("task not found: {}", path.display()))?;
    let task: Task = serde_json::from_str(&text)?;
    if task.lane != lane {
        bail!(
            "task {} belongs to lane {}, not {}",
            task_id,
            task.lane,
            lane
        );
    }
    for dependency in &task.depends_on {
        let dependency_path = task_path(dependency);
        if !dependency_path.exists() {
            bail!("task {task_id} depends on {dependency}, which has no task file");
        }
        let dependency_task: Task = serde_json::from_str(&fs::read_to_string(&dependency_path)?)?;
        if dependency_task.status != "verified" {
            bail!(
                "task {task_id} depends on {dependency}, whose status is {} (must be verified)",
                dependency_task.status
            );
        }
    }
    fs::create_dir_all(claims_dir())?;
    for entry in fs::read_dir(claims_dir())? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let existing: Claim = serde_json::from_str(&fs::read_to_string(&path)?)?;
        if existing.task == task_id {
            continue;
        }
        for owned in &task.owns {
            for other in &existing.owns {
                if paths_overlap(owned, other) {
                    bail!(
                        "claim conflict: {} owns {} which overlaps {} owned by {} ({})",
                        task_id,
                        owned,
                        other,
                        existing.lane,
                        existing.task
                    );
                }
            }
        }
    }
    let claim = Claim {
        task: task_id.to_owned(),
        lane: lane.to_owned(),
        owns: task.owns.clone(),
        created_unix: now_unix(),
    };
    let out = claims_dir().join(format!("{task_id}.json"));
    fs::write(&out, serde_json::to_string_pretty(&claim)?)?;
    println!("CLAIMED {task_id} for {lane}: {}", out.display());
    Ok(())
}

fn release(task_id: &str) -> Result<()> {
    let path = claims_dir().join(format!("{task_id}.json"));
    if path.exists() {
        fs::remove_file(&path)?;
        println!("RELEASED {task_id}");
    } else {
        println!("NO CLAIM {task_id}");
    }
    Ok(())
}

fn normalize_glob(glob: &str) -> String {
    glob.trim_start_matches("./")
        .trim_end_matches("/**")
        .trim_end_matches("/*")
        .trim_end_matches('*')
        .trim_end_matches('/')
        .replace('\\', "/")
        .to_ascii_lowercase()
}

fn paths_overlap(left: &str, right: &str) -> bool {
    let a = normalize_glob(left);
    let b = normalize_glob(right);
    if a.is_empty() || b.is_empty() {
        return true;
    }
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

fn ready() -> Result<()> {
    let tasks = load_tasks()?;
    let mut active: Vec<Claim> = Vec::new();
    if claims_dir().exists() {
        for entry in fs::read_dir(claims_dir())? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            active.push(serde_json::from_str(&fs::read_to_string(&path)?)?);
        }
    }
    let verified: BTreeSet<&str> = tasks
        .iter()
        .filter(|task| task.status == "verified")
        .map(|task| task.id.as_str())
        .collect();
    let mut printed = 0usize;
    for task in &tasks {
        if task.status != "queued" {
            continue;
        }
        if active.iter().any(|claim| claim.task == task.id) {
            continue;
        }
        if !task
            .depends_on
            .iter()
            .all(|dependency| verified.contains(dependency.as_str()))
        {
            continue;
        }
        let conflict = active.iter().any(|claim| {
            claim.task != task.id
                && claim
                    .owns
                    .iter()
                    .any(|owned| task.owns.iter().any(|wanted| paths_overlap(owned, wanted)))
        });
        if conflict {
            continue;
        }
        println!("{} {} {} {}", task.id, task.lane, task.priority, task.title);
        printed += 1;
    }
    if printed == 0 {
        println!("no ready tasks");
    }
    Ok(())
}

fn board() -> Result<()> {
    let tasks = load_tasks()?;
    let mut out = String::new();
    out.push_str("# PDFXI Orchestration Board\n\n");
    out.push_str("Generated by `cargo xtask board`. Do not edit by hand.\n\n");
    out.push_str("| ID | Lane | Priority | Status | Title | Acceptance |\n");
    out.push_str("|---|---|---|---|---|---|\n");
    for task in &tasks {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            task.id,
            task.lane,
            task.priority,
            task.status,
            task.title.replace('|', "\\|"),
            task.acceptance.replace('|', "\\|")
        ));
    }
    let path = root().join("orchestration/BOARD.md");
    fs::write(&path, out)?;
    println!("BOARD written: {}", path.display());
    Ok(())
}

/// Whether one guidance line runs a repository script through PowerShell
/// without a usable `-ExecutionPolicy`.
///
/// A default Windows client uses the `Restricted` policy, so
/// `powershell -File scripts/...` fails with "running scripts is disabled on
/// this system" even when the script itself is fine. The check is line based:
/// it wants a `powershell`/`pwsh` host and then walks every command segment
/// (split on `;`, `&&`, `||`, `|`), because a chained line can mix flagged and
/// unflagged commands. In each segment every real `-File` parameter must be
/// preceded by `-ExecutionPolicy`: everything after `-File` belongs to the
/// script's own argument list. A `-File` argument names a repository script
/// when it is a path under `scripts/` (any slash, optional `.\`/`./`, optional
/// quotes) or a bare `<name>.ps1` listed in `script_names`, ignoring trailing
/// markdown or sentence punctuation. `-FilePath` is a different parameter and
/// is skipped. Invocations of scripts outside the repository
/// (`-File some-other.ps1`) are not ours to police.
fn is_unflagged_script_invocation(line: &str, script_names: &[&str]) -> bool {
    let lower = line.to_ascii_lowercase();
    if !(lower.contains("powershell") || lower.contains("pwsh")) {
        return false;
    }
    for segment in lower.split([';', '&', '|']) {
        let mut search_from = 0;
        while let Some(index) = segment[search_from..].find("-file") {
            let start = search_from + index;
            let after = &segment[start + "-file".len()..];
            // Only a non-alphanumeric continuation is the `-File` parameter:
            // `-FilePath` belongs to a different parameter.
            if !after.starts_with(|character: char| character.is_ascii_alphanumeric())
                && !segment[..start].contains("-executionpolicy")
                && names_repo_script(script_argument(after), script_names)
            {
                return true;
            }
            search_from = start + "-file".len();
        }
    }
    false
}

/// The argument token after `-File`, without leading/trailing quotes and
/// trailing markdown or sentence punctuation.
fn script_argument(after: &str) -> &str {
    let argument = after.trim_start().trim_start_matches(['"', '\'']);
    argument
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches(['"', '\'', '`', '.', ',', ';', ':', ')'])
}

/// Whether a `-File` argument names a script of this repository.
fn names_repo_script(token: &str, script_names: &[&str]) -> bool {
    let token = token
        .strip_prefix(".\\")
        .or_else(|| token.strip_prefix("./"))
        .unwrap_or(token);
    token.starts_with("scripts/")
        || token.starts_with("scripts\\")
        || (!token.contains('/') && !token.contains('\\') && script_names.contains(&token))
}

/// Every line in `text` that runs a repository script through PowerShell
/// without a usable `-ExecutionPolicy`, trimmed of surrounding whitespace.
///
/// `script_names` is the fixed set of `.ps1` file names under `scripts/`, so a
/// bare `-File install.ps1` is recognised. Pure so the docs gate and its unit
/// tests share one definition.
fn unflagged_script_invocations(text: &str, script_names: &[&str]) -> Vec<String> {
    text.lines()
        .filter(|line| is_unflagged_script_invocation(line, script_names))
        .map(|line| line.trim().to_owned())
        .collect()
}

/// Recursively collect files with `extension` below `directory`.
///
/// `excluded` is skipped when it names a directory, which keeps recorded
/// evidence out of the guidance scan.
fn collect_files_with_extension(
    directory: &Path,
    extension: &str,
    excluded: Option<&Path>,
    out: &mut Vec<PathBuf>,
) -> Result<()> {
    for entry in fs::read_dir(directory).with_context(|| format!("read {}", directory.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            if excluded.is_some_and(|excluded| path == excluded) {
                continue;
            }
            collect_files_with_extension(&path, extension, excluded, out)?;
        } else if path.extension().and_then(|value| value.to_str()) == Some(extension) {
            out.push(path);
        }
    }
    Ok(())
}

/// The live guidance files the docs gate scans for bad script invocations:
/// the root README and SETUP page, the orchestration handoff, every markdown
/// page under `docs/` except recorded evidence, and the PowerShell scripts
/// under `scripts/`.
fn guidance_files() -> Result<Vec<PathBuf>> {
    let root = root();
    let mut files = vec![
        root.join("README.md"),
        root.join("SETUP.md"),
        root.join("orchestration").join("HANDOFF.md"),
    ];
    collect_files_with_extension(
        &root.join("docs"),
        "md",
        Some(&root.join("docs").join("evidence")),
        &mut files,
    )?;
    collect_files_with_extension(&root.join("scripts"), "ps1", None, &mut files)?;
    files.sort();
    Ok(files)
}

/// Fail when any guidance file invokes a repository script through PowerShell
/// without a usable `-ExecutionPolicy`, naming the file, line and text.
///
/// Read-only: it opens each guidance file once and reports every offender in
/// one message instead of stopping at the first.
fn check_script_invocations() -> Result<()> {
    let root = root();
    let files = guidance_files()?;
    let scripts_dir = root.join("scripts");
    let mut names: Vec<String> = files
        .iter()
        .filter(|path| path.starts_with(&scripts_dir))
        .filter_map(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(str::to_ascii_lowercase)
        })
        .collect();
    names.sort();
    names.dedup();
    let script_names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut problems = Vec::new();
    for path in files {
        let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        let offenders = unflagged_script_invocations(&text, &script_names);
        if offenders.is_empty() {
            continue;
        }
        let relative = path.strip_prefix(&root).unwrap_or(&path);
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if offenders.iter().any(|offender| offender == line) {
                problems.push(format!("{}:{}: {line}", relative.display(), index + 1));
            }
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    bail!(
        "PowerShell script invocations without a usable -ExecutionPolicy before -File (a default client is Restricted):\n  {}",
        problems.join("\n  ")
    )
}

fn docs() -> Result<()> {
    check_script_invocations()?;
    for path in [
        "docs/GOAL.md",
        "docs/PLAN.md",
        "docs/ARCHITECTURE.md",
        "docs/FEATURES.md",
        "docs/ORCHESTRATION.md",
        "docs/TESTING.md",
        "docs/MEMORY.md",
    ] {
        if !root().join(path).exists() {
            bail!("missing docs page: {path}");
        }
    }
    let book = root().join("docs/book");
    for path in ["book.toml", "src/SUMMARY.md"] {
        if !book.join(path).exists() {
            bail!("missing mdBook page: docs/book/{path}");
        }
    }
    let mdbook = std::env::var_os("MDBOOK")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("mdbook"));
    match ProcessCommand::new(&mdbook)
        .args(["build", "docs/book", "-d", "target/tmp/mdbook-book"])
        .current_dir(root())
        .status()
    {
        Ok(status) if status.success() => println!("MDBOOK OK"),
        Ok(status) => bail!("mdbook build failed with {status}"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("warning: mdbook is not installed; book build skipped");
        }
        Err(error) => return Err(error).context("run mdbook"),
    }
    println!("DOCS OK");
    Ok(())
}

fn bench_command(report: bool, update_baseline: bool) -> Result<()> {
    println!("$ cargo xtask bench report={report} update_baseline={update_baseline}");
    bench::run(report, update_baseline).map_err(|error| anyhow::anyhow!("{error}"))
}

/// Run the committed deterministic fixtures and the real-producer corpus.
///
/// The first suite builds or verifies the synthetic corpus; the second checks
/// `fixtures/realworld/` against its manifest (checksums, page counts, marker
/// words, and the recorded `known_failure` and encrypted limitations).
fn corpus_smoke() -> Result<()> {
    run(
        "cargo",
        &[
            "test",
            "-p",
            "pdfxi-testkit",
            "--test",
            "committed_fixtures",
        ],
    )?;
    run(
        "cargo",
        &["test", "-p", "pdfxi-testkit", "--test", "realworld_corpus"],
    )?;
    println!("CORPUS SMOKE OK");
    Ok(())
}

/// Build, install, exercise and uninstall the smoke-identity installer.
///
/// First runs `scripts/test-portable-install.ps1`, the hermetic regression
/// test for the portable contract: every manifest file is installed, including
/// `install.ps1`, the installed tree verifies against its manifest, an upgrade
/// merges the guide without nesting `docs\docs`, and an in-place run is safe.
/// Then delegates to `scripts/test-installer.ps1`, which prints a loud
/// `SKIPPED:` line and exits 0 when Inno Setup is not installed, so a host
/// without Inno Setup does not fail this command. It exits non-zero on a
/// failed assertion.
fn installer_test() -> Result<()> {
    run(
        "powershell",
        &[
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            "scripts/test-portable-install.ps1",
        ],
    )?;
    run(
        "powershell",
        &[
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            "scripts/test-installer.ps1",
        ],
    )
}

/// Arguments for one `scripts/e2e.ps1` invocation.
///
/// Grouped in a struct so adding a capability switch does not grow the
/// function's positional argument list.
#[derive(Debug, Default)]
struct E2eRunOptions<'a> {
    suite: &'a str,
    exe: Option<&'a Path>,
    out: Option<&'a Path>,
    journey: Option<&'a str>,
    cli: Option<&'a Path>,
    pdfium_path: Option<&'a Path>,
    list: bool,
    coverage: bool,
    keep: bool,
    pointer_input: bool,
}

/// Reject `--pdfium-path` in modes that never launch a viewer, instead of
/// silently ignoring it.
fn validate_e2e_pdfium_mode(pdfium_path: Option<&Path>, list: bool, coverage: bool) -> Result<()> {
    if pdfium_path.is_some() && (list || coverage) {
        bail!("--pdfium-path needs a viewer run; it is not used with --list or --coverage");
    }
    Ok(())
}

/// Append `-PdfiumPath` for `scripts/e2e.ps1`.
///
/// `viewer` is the resolved viewer for this run, whether it came from `--exe` or
/// the installed-build fallback. Only `<viewerDir>\pdfium.dll` is accepted: a
/// release viewer loads no other location, so accepting one would pass the
/// preflight and fail after the window opened.
fn append_pdfium_args(
    args: &mut Vec<String>,
    viewer: &Path,
    pdfium_path: Option<&Path>,
) -> Result<()> {
    let Some(pdfium) = pdfium_path else {
        return Ok(());
    };
    let viewer_dir = viewer
        .parent()
        .context("e2e viewer has no parent directory")?;
    let expected = viewer_dir.join("pdfium.dll");
    // Compare canonicalized keys so a case or separator difference on Windows
    // is not mistaken for a different file; report the readable path.
    let expected_key = viewer_dir
        .canonicalize()
        .with_context(|| format!("resolve viewer directory {}", viewer_dir.display()))?
        .join("pdfium.dll");
    let path = if pdfium.is_absolute() {
        pdfium.to_path_buf()
    } else {
        root().join(pdfium)
    };
    if !path.is_file() {
        bail!("e2e PDFium library not found: {}", path.display());
    }
    let resolved = path
        .canonicalize()
        .with_context(|| format!("resolve {}", path.display()))?;
    if resolved != expected_key {
        bail!(
            "e2e --pdfium-path must be pdfium.dll beside the viewer ({}); \
             release builds load it only from there",
            expected.display()
        );
    }
    args.push("-PdfiumPath".to_owned());
    args.push(path.to_string_lossy().into_owned());
    Ok(())
}

/// Place the resolved PDFium library beside the CI viewer.
///
/// Copies only when the destination is absent. An existing file with different
/// bytes is never overwritten: the gate names both paths and stops, so a stale
/// neighbour cannot silently change which library the journeys load. An
/// identical file is accepted as is.
fn sync_pdfium_beside_viewer(source: &Path, destination: &Path) -> Result<()> {
    if destination.is_file() {
        let same = match (fs::read(source), fs::read(destination)) {
            (Ok(source_bytes), Ok(destination_bytes)) => source_bytes == destination_bytes,
            _ => false,
        };
        if same {
            return Ok(());
        }
        bail!(
            "e2e ci viewer has a different pdfium.dll at {} (resolved {}); delete it, \
             or point PDFIUM_PATH at the copy the gate should use",
            destination.display(),
            source.display()
        );
    }
    fs::copy(source, destination)
        .with_context(|| format!("copy {} to {}", source.display(), destination.display()))?;
    Ok(())
}

/// Run scripted human-like journeys through `scripts/e2e.ps1`.
///
/// `--list` is deliberately independent of both `--suite` and a viewer: it
/// discovers journeys and exits. `--coverage` is likewise a static gate: it
/// checks the Capability enum against the journeys and needs neither a suite
/// nor a viewer. A run resolves `--exe` when supplied and only falls back to
/// the per-user installed build for release runs. Pointer steps are opt-in via
/// `--pointer-input`; the runner skips those journeys otherwise.
///
/// `--pdfium-path` is rejected with `--list` or `--coverage`, and otherwise
/// must name `pdfium.dll` beside the resolved viewer (from `--exe` or the
/// installed build).
fn e2e(options: E2eRunOptions<'_>) -> Result<()> {
    let E2eRunOptions {
        suite,
        exe,
        out,
        journey,
        cli,
        pdfium_path,
        list,
        coverage,
        keep,
        pointer_input,
    } = options;
    validate_e2e_pdfium_mode(pdfium_path, list, coverage)?;
    let mut args: Vec<String> = vec!["-Suite".to_owned(), suite.to_owned()];
    if list {
        args.push("-List".to_owned());
    }
    if coverage {
        args.push("-Coverage".to_owned());
    }
    if keep {
        args.push("-Keep".to_owned());
    }
    if pointer_input {
        args.push("-PointerInput".to_owned());
    }
    if let Some(journey) = journey {
        args.push("-Journey".to_owned());
        args.push(journey.to_owned());
    }
    if let Some(out) = out {
        args.push("-OutDir".to_owned());
        args.push(out.to_string_lossy().into_owned());
    }
    if !list && !coverage {
        let viewer = match exe {
            Some(exe) => {
                let path = if exe.is_absolute() {
                    exe.to_path_buf()
                } else {
                    root().join(exe)
                };
                if !path.is_file() {
                    bail!("e2e viewer not found: {}", path.display());
                }
                path
            }
            None => installed_viewer()?,
        };
        args.push("-Exe".to_owned());
        args.push(viewer.to_string_lossy().into_owned());
        append_pdfium_args(&mut args, &viewer, pdfium_path)?;
    }
    if let Some(cli) = cli {
        if !cli.is_file() {
            bail!("e2e CLI not found: {}", cli.display());
        }
        args.push("-Cli".to_owned());
        args.push(cli.to_string_lossy().into_owned());
    }
    run_powershell_script("scripts/e2e.ps1", &args)?;
    println!(
        "E2E OK (suite={suite}, list={list}, coverage={coverage}, pointer_input={pointer_input})"
    );
    Ok(())
}

/// Build a debug viewer and CLI for the local CI e2e gate.
///
/// The gate passes `--exe` explicitly, so it never depends on a prior per-user
/// install. A developer build does not place `pdfium.dll` beside the viewer, so
/// the gate resolves the same candidates as `require_pdfium`, puts that copy
/// beside the debug viewer, and forwards it with `--pdfium-path`.
fn e2e_ci_step() -> Result<()> {
    run(
        "cargo",
        &[
            "build",
            "-p",
            "pdfxi-app",
            "--bin",
            "pdfxi-ui",
            "--features",
            "ui,pdfium",
        ],
    )?;
    run("cargo", &["build", "-p", "pdfxi-cli", "--bin", "pdfxi"])?;
    require_pdfium()?;
    let pdfium = pdfium_library_candidates()
        .into_iter()
        .find(|candidate| candidate.is_file())
        .context("e2e needs pdfium.dll; run scripts/fetch-pdfium.ps1 or set PDFIUM_PATH")?;
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join("target"));
    let target = if target.is_absolute() {
        target
    } else {
        root().join(target)
    };
    let exe = target.join("debug").join("pdfxi-ui.exe");
    let cli = target.join("debug").join("pdfxi.exe");
    if !exe.is_file() {
        bail!("e2e ci viewer not found: {}", exe.display());
    }
    if !cli.is_file() {
        bail!("e2e ci CLI not found: {}", cli.display());
    }
    let viewer_pdfium = exe
        .parent()
        .context("e2e ci viewer has no parent directory")?
        .join("pdfium.dll");
    sync_pdfium_beside_viewer(&pdfium, &viewer_pdfium)?;
    let out = root().join("target").join("e2e").join("ci");
    println!("E2E CI viewer={} cli={}", exe.display(), cli.display());
    e2e(E2eRunOptions {
        suite: "smoke",
        exe: Some(&exe),
        out: Some(&out),
        cli: Some(&cli),
        pdfium_path: Some(&viewer_pdfium),
        ..E2eRunOptions::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BUG-163: command-line evidence was counted as a desktop feature.
    #[test]
    fn a_host_needs_a_test_that_exercises_it() {
        let site = |path: &str, ignored| TestSite {
            ignored,
            host: test_host(Path::new(path)),
        };
        let command = site("pdfxi-cli/tests/cli.rs", false);
        let model = site("pdfxi-app/src/compare.rs", false);
        let window = site("pdfxi-app/src/shell/comments.rs", false);
        assert!(!host_is_covered("gui", &[&command, &model]));
        assert!(!host_is_covered("cli", &[&window, &model]));
        assert!(!host_is_covered("gui", &[]));
        assert!(host_is_covered("cli", &[&command]));
        assert!(host_is_covered("gui", &[&model, &window]));
        for path in ["pdfxi-app/src/ui.rs", "pdfxi-app/tests/ui_controls.rs"] {
            assert!(host_is_covered("gui", &[&site(path, false)]), "{path}");
            assert!(!host_is_covered("gui", &[&site(path, true)]), "{path}");
        }
    }

    #[test]
    fn full_parity_excludes_deferred_and_incomplete_features() {
        assert!(meets_parity("verified"));
        assert!(meets_parity("replaced"));
        for status in [
            "deferred",
            "planned",
            "in-progress",
            "library",
            "model",
            "unknown",
        ] {
            assert!(!meets_parity(status), "{status}");
        }
    }

    #[test]
    fn deferred_parity_requires_a_p3_row_citing_an_existing_adr() {
        let row = |priority: &str, status: &str, notes: &str| FeatureRow {
            id: "TEST-001".to_owned(),
            domain: "Platform".to_owned(),
            title: "Test".to_owned(),
            priority: priority.to_owned(),
            status: status.to_owned(),
            host: String::new(),
            tests: Vec::new(),
            docs: None,
            evidence: String::new(),
            notes: notes.to_owned(),
        };
        assert_eq!(
            cited_adr_number("Owner waiver (ADR 0020) applies."),
            Some("0020".to_owned())
        );
        assert_eq!(cited_adr_number("ADR 20 is too short"), None);
        assert_eq!(
            deferred_waiver_adr(&row("P3", "deferred", "Waived by ADR 0020.")),
            Some("0020".to_owned())
        );
        assert_eq!(
            deferred_waiver_adr(&row("P2", "deferred", "Waived by ADR 0020.")),
            None
        );
        assert_eq!(
            deferred_waiver_adr(&row("P3", "verified", "Waived by ADR 0020.")),
            None
        );
        assert_eq!(
            deferred_waiver_adr(&row("P3", "deferred", "Deferred, no ADR.")),
            None
        );
        assert_eq!(
            deferred_waiver_adr(&row("P3", "deferred", "Waived by ADR 9999.")),
            None
        );
    }

    /// The Kanban rules must exist, or the goal check fails.
    #[test]
    fn kanban_workflow_is_a_required_file() {
        assert!(REQUIRED_M0_PATHS.contains(&"KANBAN-WORKFLOW.md"));
    }

    #[test]
    fn glob_overlap_detects_prefixes() {
        assert!(paths_overlap(
            "crates/pdfxi-core/**",
            "crates/pdfxi-core/src/lib.rs"
        ));
        assert!(paths_overlap("docs/**", "docs/PLAN.md"));
        assert!(!paths_overlap(
            "crates/pdfxi-core/**",
            "crates/pdfxi-render/**"
        ));
    }

    #[test]
    fn normalize_glob_is_stable() {
        assert_eq!(normalize_glob("./crates/foo/**"), "crates/foo");
        assert_eq!(normalize_glob("docs\\PLAN.md"), "docs/plan.md");
    }

    #[test]
    fn docs_present_accepts_string_and_array_forms() {
        assert!(docs_present(&Some(toml::Value::String(
            "docs/FEATURES.md".to_owned()
        ))));
        assert!(docs_present(&Some(toml::Value::Array(vec![
            toml::Value::String("a".to_owned())
        ]))));
        assert!(!docs_present(&Some(toml::Value::String(String::new()))));
        assert!(!docs_present(&None));
    }

    #[test]
    fn merge_feature_row_updates_only_allowed_fields() {
        let mut target: toml::Value =
            toml::from_str("id = \"VIEW-001\"\nstatus = \"planned\"\ntitle = \"Open\"\n")
                .expect("target");
        let source: toml::Value =
            toml::from_str("id = \"VIEW-001\"\nstatus = \"verified\"\ntitle = \"Ignored\"\n")
                .expect("source");
        merge_feature_row(&mut target, &source).expect("merge");
        assert_eq!(
            target.get("status").and_then(toml::Value::as_str),
            Some("verified")
        );
        assert_eq!(
            target.get("title").and_then(toml::Value::as_str),
            Some("Open")
        );
    }

    #[test]
    fn citation_parser_accepts_supported_forms() {
        assert_eq!(
            citation_symbol("ui::tests::opens_a_document"),
            Some("opens_a_document")
        );
        assert_eq!(
            citation_symbol("pdfxi-edit::annotation::tests::bounds"),
            Some("bounds")
        );
        assert_eq!(
            citation_symbol("cli.rs::repair_repairs"),
            Some("repair_repairs")
        );
        assert_eq!(citation_symbol("bare_symbol"), Some("bare_symbol"));
    }

    #[test]
    fn citation_parser_rejects_non_identifiers() {
        assert_eq!(citation_symbol(""), None);
        assert_eq!(citation_symbol("ui::tests::"), None);
        assert_eq!(citation_symbol("ui::tests::not a name"), None);
        assert_eq!(citation_symbol("9starts_with_a_digit"), None);
    }

    #[test]
    fn test_index_finds_annotated_functions() {
        let source = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn first() {}\n\n    #[test]\n    #[should_panic]\n    fn second() {}\n}\nfn helper() {}\n";
        assert_eq!(test_fn_names(source), vec!["first", "second"]);
    }

    #[test]
    fn test_index_ignores_unannotated_functions_and_comments() {
        let source =
            "fn plain() {}\n// #[test]\n// fn commented() {}\nconst TEXT: &str = \"#[test]\";\n";
        assert!(test_fn_names(source).is_empty());
    }

    #[test]
    fn test_sites_record_ignore_attributes() {
        let source =
            "#[test]\nfn fast() {}\n\n#[test]\n#[ignore = \"slow on purpose\"]\nfn slow() {}\n";
        assert_eq!(
            test_fn_sites(source),
            vec![("fast".to_owned(), false), ("slow".to_owned(), true)]
        );
    }

    #[test]
    fn evidence_paths_must_exist_in_the_repo() {
        assert!(evidence_has_existing_path(
            "see docs/evidence/review/2026-11-23-finish.md for the run"
        ));
        assert!(!evidence_has_existing_path(
            "cargo test --workspace: 3891 passed"
        ));
        assert!(!evidence_has_existing_path(
            "docs/evidence/does-not-exist.md"
        ));
    }

    #[test]
    fn e2e_list_parses_without_suite_or_viewer() {
        let cli = Cli::try_parse_from(["xtask", "e2e", "--list"]).expect("parse --list");
        match cli.command {
            Command::E2e { suite, list, .. } => {
                assert_eq!(suite, "smoke");
                assert!(list);
            }
            other => panic!("expected the e2e command, got {other:?}"),
        }
    }

    #[test]
    fn e2e_coverage_is_available_without_a_suite() {
        let cli = Cli::try_parse_from(["xtask", "e2e", "--coverage"]).expect("parse --coverage");
        match cli.command {
            Command::E2e { coverage, .. } => assert!(coverage),
            other => panic!("expected the e2e command, got {other:?}"),
        }
        // The default suite still applies, and no viewer flag is required.
        let cli = Cli::try_parse_from(["xtask", "e2e", "--coverage", "--exe", "x.exe"])
            .expect("parse --coverage with --exe");
        match cli.command {
            Command::E2e { coverage, exe, .. } => {
                assert!(coverage);
                assert_eq!(exe, Some(PathBuf::from("x.exe")));
            }
            other => panic!("expected the e2e command, got {other:?}"),
        }
    }

    #[test]
    fn e2e_accepts_explicit_suite_flag() {
        let cli = Cli::try_parse_from(["xtask", "e2e", "--suite", "full"]).expect("parse --suite");
        match cli.command {
            Command::E2e { suite, .. } => assert_eq!(suite, "full"),
            other => panic!("expected the e2e command, got {other:?}"),
        }
    }

    #[test]
    fn e2e_defaults_to_the_smoke_suite() {
        let cli = Cli::try_parse_from(["xtask", "e2e"]).expect("parse default e2e");
        match cli.command {
            Command::E2e {
                suite,
                list,
                exe,
                out,
                journey,
                cli,
                pdfium_path,
                coverage,
                keep,
                pointer_input,
            } => {
                assert_eq!(suite, "smoke");
                assert!(!list);
                assert!(!coverage);
                assert!(exe.is_none());
                assert!(out.is_none());
                assert!(journey.is_none());
                assert!(cli.is_none());
                assert!(pdfium_path.is_none());
                assert!(!keep);
                assert!(!pointer_input);
            }
            other => panic!("expected the e2e command, got {other:?}"),
        }
    }

    #[test]
    fn e2e_pdfium_path_is_optional_and_forwarded() {
        let default = Cli::try_parse_from(["xtask", "e2e"]).expect("parse default e2e");
        match default.command {
            Command::E2e { pdfium_path, .. } => assert!(pdfium_path.is_none()),
            other => panic!("expected the e2e command, got {other:?}"),
        }
        let explicit = Cli::try_parse_from(["xtask", "e2e", "--pdfium-path", "x.dll"])
            .expect("parse --pdfium-path");
        match explicit.command {
            Command::E2e { pdfium_path, .. } => {
                assert_eq!(pdfium_path, Some(PathBuf::from("x.dll")));
            }
            other => panic!("expected the e2e command, got {other:?}"),
        }
    }

    /// One empty temp directory per test, removed first so a crashed earlier run
    /// cannot leave state behind.
    fn temp_case(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pdfxi-xtask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn e2e_pdfium_path_is_forwarded_beside_the_viewer() {
        let dir = temp_case("e2e-forward-beside");
        let viewer = dir.join("pdfxi-ui.exe");
        let pdfium = dir.join("pdfium.dll");
        std::fs::write(&viewer, b"x").expect("write viewer");
        std::fs::write(&pdfium, b"x").expect("write pdfium");
        // The argument list built for scripts/e2e.ps1 keeps the viewer pair and
        // appends the DLL pair in that order.
        let mut args = vec![
            "-Suite".to_owned(),
            "smoke".to_owned(),
            "-Exe".to_owned(),
            viewer.to_string_lossy().into_owned(),
        ];
        append_pdfium_args(&mut args, &viewer, Some(&pdfium)).expect("forward beside dll");
        assert_eq!(
            args,
            vec![
                "-Suite".to_owned(),
                "smoke".to_owned(),
                "-Exe".to_owned(),
                viewer.to_string_lossy().into_owned(),
                "-PdfiumPath".to_owned(),
                pdfium.to_string_lossy().into_owned()
            ]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn e2e_pdfium_path_is_absent_from_the_argument_list_by_default() {
        let dir = temp_case("e2e-forward-none");
        let viewer = dir.join("pdfxi-ui.exe");
        std::fs::write(&viewer, b"x").expect("write viewer");
        let mut args: Vec<String> = Vec::new();
        append_pdfium_args(&mut args, &viewer, None).expect("no pdfium path is fine");
        assert!(args.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn e2e_pdfium_path_away_from_the_viewer_is_rejected() {
        let dir = temp_case("e2e-forward-away");
        let viewer = dir.join("pdfxi-ui.exe");
        let away = dir.join("cache").join("pdfium.dll");
        std::fs::create_dir_all(away.parent().expect("cache parent")).expect("create cache");
        std::fs::write(&viewer, b"x").expect("write viewer");
        std::fs::write(&away, b"x").expect("write away dll");
        let error = append_pdfium_args(&mut Vec::new(), &viewer, Some(&away))
            .expect_err("away dll must fail");
        assert!(error.to_string().contains("beside the viewer"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn e2e_pdfium_path_is_rejected_with_list_or_coverage() {
        assert!(validate_e2e_pdfium_mode(Some(Path::new("x.dll")), true, false).is_err());
        assert!(validate_e2e_pdfium_mode(Some(Path::new("x.dll")), false, true).is_err());
        assert!(validate_e2e_pdfium_mode(None, true, true).is_ok());
        assert!(validate_e2e_pdfium_mode(Some(Path::new("x.dll")), false, false).is_ok());
    }

    #[test]
    fn ci_pdfium_copy_creates_a_missing_library() {
        let dir = temp_case("ci-pdfium-create");
        let source = dir.join("cache").join("pdfium.dll");
        std::fs::create_dir_all(source.parent().expect("cache parent")).expect("create cache");
        std::fs::write(&source, b"fresh").expect("write source");
        let destination = dir.join("pdfium.dll");
        sync_pdfium_beside_viewer(&source, &destination).expect("copy beside viewer");
        assert_eq!(std::fs::read(&destination).expect("read copy"), b"fresh");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ci_pdfium_copy_accepts_an_identical_library() {
        let dir = temp_case("ci-pdfium-same");
        let source = dir.join("cache").join("pdfium.dll");
        std::fs::create_dir_all(source.parent().expect("cache parent")).expect("create cache");
        std::fs::write(&source, b"same").expect("write source");
        let destination = dir.join("pdfium.dll");
        std::fs::write(&destination, b"same").expect("write destination");
        sync_pdfium_beside_viewer(&source, &destination).expect("identical file is fine");
        assert_eq!(
            std::fs::read(&destination).expect("read destination"),
            b"same"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ci_pdfium_copy_never_overwrites_a_different_library() {
        let dir = temp_case("ci-pdfium-differs");
        let source = dir.join("cache").join("pdfium.dll");
        std::fs::create_dir_all(source.parent().expect("cache parent")).expect("create cache");
        std::fs::write(&source, b"fresh").expect("write source");
        let destination = dir.join("pdfium.dll");
        std::fs::write(&destination, b"stale").expect("write destination");
        let error = sync_pdfium_beside_viewer(&source, &destination)
            .expect_err("a different library must not be replaced");
        assert!(error.to_string().contains("different pdfium.dll"));
        assert_eq!(
            std::fs::read(&destination).expect("read destination"),
            b"stale",
            "the existing library must be left untouched"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn e2e_pointer_input_is_opt_in() {
        let default = Cli::try_parse_from(["xtask", "e2e"]).expect("parse default e2e");
        match default.command {
            Command::E2e { pointer_input, .. } => assert!(!pointer_input),
            other => panic!("expected the e2e command, got {other:?}"),
        }
        let enabled = Cli::try_parse_from(["xtask", "e2e", "--pointer-input"])
            .expect("parse --pointer-input");
        match enabled.command {
            Command::E2e { pointer_input, .. } => assert!(pointer_input),
            other => panic!("expected the e2e command, got {other:?}"),
        }
    }

    /// Script names the pure guard treats as repository scripts in these
    /// tests; the real gate derives the same set from `scripts/`.
    const KNOWN_SCRIPTS: &[&str] = &["install.ps1", "fetch-pdfium.ps1"];

    /// The exact lines BUG-133 removed from the guidance must be flagged.
    #[test]
    fn docs_guard_flags_the_old_unflagged_invocation() {
        for old in [
            "powershell -NoProfile -File scripts/fetch-pdfium.ps1",
            "powershell -NoProfile -File scripts/package.ps1 -SkipBuild",
        ] {
            assert_eq!(unflagged_script_invocations(old, KNOWN_SCRIPTS), vec![old]);
        }
    }

    /// A policy before `-File` clears the guard, and scripts outside the
    /// repository are not its business.
    #[test]
    fn docs_guard_accepts_execution_policy_and_foreign_scripts() {
        for line in [
            "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1",
            "pwsh -NoProfile -ExecutionPolicy Bypass -File .\\scripts\\e2e.ps1 -List",
            "powershell -NoProfile -File some-other.ps1",
        ] {
            assert!(
                unflagged_script_invocations(line, KNOWN_SCRIPTS).is_empty(),
                "{line} must not be flagged"
            );
        }
    }

    /// `-ExecutionPolicy` after `-File` is a script argument, not a host
    /// option, so only the order before `-File` counts.
    #[test]
    fn docs_guard_requires_execution_policy_before_file() {
        let early = "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/x.ps1";
        assert!(unflagged_script_invocations(early, KNOWN_SCRIPTS).is_empty());
        let late = "powershell -NoProfile -File scripts/x.ps1 -ExecutionPolicy Bypass";
        assert_eq!(
            unflagged_script_invocations(late, KNOWN_SCRIPTS),
            vec![late]
        );
    }

    /// A bare name that exists under `scripts/` is still a repo script, with
    /// or without the `.\` prefix; an unknown bare name is ignored.
    #[test]
    fn docs_guard_recognises_bare_script_names() {
        for line in [
            "powershell -NoProfile -File .\\install.ps1",
            "powershell -NoProfile -File install.ps1 -TargetDir x",
        ] {
            assert_eq!(
                unflagged_script_invocations(line, KNOWN_SCRIPTS),
                vec![line]
            );
        }
        let foreign = "powershell -NoProfile -File some-other.ps1";
        assert!(unflagged_script_invocations(foreign, KNOWN_SCRIPTS).is_empty());
    }

    /// Every command in a chained line is checked on its own: a policy in an
    /// earlier segment does not cover a later one.
    #[test]
    fn docs_guard_checks_every_command_segment() {
        for chained in [
            "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bootstrap.ps1; powershell -NoProfile -File scripts/fetch-pdfium.ps1",
            "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bootstrap.ps1 && pwsh -NoProfile -File scripts/fetch-pdfium.ps1",
        ] {
            assert_eq!(
                unflagged_script_invocations(chained, KNOWN_SCRIPTS),
                vec![chained]
            );
        }
        let both_present = "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bootstrap.ps1; powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-pdfium.ps1";
        assert!(unflagged_script_invocations(both_present, KNOWN_SCRIPTS).is_empty());
    }

    /// Inline-code and prose forms keep a bare name recognisable after the
    /// trailing markdown or sentence punctuation is trimmed.
    #[test]
    fn docs_guard_flags_inline_code_bare_names() {
        for line in [
            "Run `powershell -NoProfile -File install.ps1` to install.",
            "Use powershell -NoProfile -File install.ps1.",
        ] {
            assert_eq!(
                unflagged_script_invocations(line, KNOWN_SCRIPTS),
                vec![line]
            );
        }
    }

    /// `-FilePath` is a different parameter: it neither triggers the guard nor
    /// hides a real `-File` later on the line.
    #[test]
    fn docs_guard_ignores_filepath_parameter() {
        let file_path_only = "powershell -NoProfile -FilePath scripts/fetch-pdfium.ps1";
        assert!(unflagged_script_invocations(file_path_only, KNOWN_SCRIPTS).is_empty());
        let mixed =
            "powershell -NoProfile -FilePath scripts/other.ps1 -File scripts/fetch-pdfium.ps1";
        assert_eq!(
            unflagged_script_invocations(mixed, KNOWN_SCRIPTS),
            vec![mixed]
        );
    }

    /// A quoted path keeps its meaning after the quotes are stripped.
    #[test]
    fn docs_guard_flags_quoted_script_paths() {
        let quoted = "powershell -NoProfile -File \"scripts\\fetch-pdfium.ps1\"";
        assert_eq!(
            unflagged_script_invocations(quoted, KNOWN_SCRIPTS),
            vec![quoted]
        );
    }

    /// Either slash and an optional `.\`/`./` prefix still name a repo script.
    #[test]
    fn docs_guard_flags_repo_scripts_with_any_slash() {
        for line in [
            "powershell -NoProfile -File scripts/fetch-pdfium.ps1",
            "powershell -NoProfile -File .\\scripts\\fetch-pdfium.ps1",
            "pwsh -File ./scripts/e2e.ps1",
        ] {
            assert_eq!(
                unflagged_script_invocations(line, KNOWN_SCRIPTS),
                vec![line]
            );
        }
    }

    /// A line that merely mentions a script without a shell host is prose.
    #[test]
    fn docs_guard_ignores_prose_without_a_shell_host() {
        assert!(
            unflagged_script_invocations("-File scripts/fetch-pdfium.ps1", KNOWN_SCRIPTS)
                .is_empty()
        );
        assert!(
            unflagged_script_invocations("run scripts/fetch-pdfium.ps1", KNOWN_SCRIPTS).is_empty()
        );
    }
}
