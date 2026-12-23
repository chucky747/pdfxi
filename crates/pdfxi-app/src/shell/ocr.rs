//! Page OCR for the Edit PDF tool.
//!
//! The viewer rasterizes one page with PDFium, writes a 24-bit BMP, and runs
//! the same Windows.Media.Ocr sidecar the CLI uses. Recognized words are
//! returned in raster pixels; [`apply_words`] converts them to page points and
//! hands them to [`pdfxi_edit::apply_ocr_text_layer`].
//!
//! No OCR work touches the network, and the sidecar receives only a generated
//! temporary image path.

use std::fmt;
#[cfg(feature = "pdfium")]
use std::fs::{File, OpenOptions};
#[cfg(feature = "pdfium")]
use std::io::Write;
#[cfg(feature = "pdfium")]
use std::path::{Path, PathBuf};
#[cfg(feature = "pdfium")]
use std::process::{Child, Command, Stdio};
#[cfg(feature = "pdfium")]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
#[cfg(feature = "pdfium")]
use std::time::{SystemTime, UNIX_EPOCH};

use pdfxi_core::Document;
use pdfxi_edit::{OcrLayerMode, OcrWordPlacement, apply_ocr_text_layer, displayed_page_size};
use pdfxi_render::CancellationToken;
#[cfg(feature = "pdfium")]
use serde::Deserialize;

use crate::TabId;

/// Recognition resolution. 300 DPI is the accuracy/size sweet spot for print.
#[cfg(feature = "pdfium")]
pub(crate) const OCR_DPI: f32 = 300.0;
/// Hard cap for the sidecar's stdout, matching the CLI's sidecar budget.
#[cfg(feature = "pdfium")]
const MAX_OCR_STDOUT: usize = 8 * 1024 * 1024;

/// Longest error text kept from the OCR helper (BUG-173).
#[cfg(feature = "pdfium")]
const MAX_OCR_STDERR: usize = 4 * 1024;

/// The error for a helper that writes more than the result limit.
#[cfg(feature = "pdfium")]
const OCR_OUTPUT_TOO_LARGE: &str = "the OCR engine returned more data than the size limit";
/// Sidecar wall-clock limit; a hung PowerShell must not hang the viewer.
#[cfg(feature = "pdfium")]
const OCR_TIMEOUT: Duration = Duration::from_secs(120);
/// The Windows OCR sidecar embedded at build time.
#[cfg(feature = "pdfium")]
const WINDOWS_OCR_SCRIPT: &str = include_str!("../../../../scripts/windows-ocr.ps1");

/// What to do with recognized words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OcrMode {
    /// Add invisible text over the scan for search and copy.
    Searchable,
    /// Replace the page image with visible, editable text.
    Editable,
}

impl OcrMode {
    /// Short label for status messages.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Searchable => "searchable text added",
            Self::Editable => "page made editable",
        }
    }

    fn layer(self) -> OcrLayerMode {
        match self {
            Self::Searchable => OcrLayerMode::Searchable,
            Self::Editable => OcrLayerMode::Editable,
        }
    }
}

/// One recognized word in raster pixels, top-left origin.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OcrWord {
    /// Recognized text.
    pub text: String,
    /// Left pixel.
    pub x: f32,
    /// Top pixel.
    pub y: f32,
    /// Box width in pixels.
    pub width: f32,
    /// Box height in pixels.
    pub height: f32,
}

/// A recognized page and the raster dimensions the boxes refer to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RecognizedPage {
    /// Raster width in pixels.
    pub width_px: u32,
    /// Raster height in pixels.
    pub height_px: u32,
    /// Recognized words.
    pub words: Vec<OcrWord>,
}

/// Why an OCR job did not produce a page.
///
/// The UI distinguishes an explicit cancellation and the sidecar's 120-second
/// timeout from an ordinary sidecar failure; all three leave the document
/// untouched. Cancellation and timeout exist only in the pdfium build, which is
/// the only build that runs a renderer and the sidecar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OcrError {
    /// The user cancelled the job (or the tool/tab closed).
    #[cfg(feature = "pdfium")]
    Cancelled,
    /// The sidecar exceeded [`OCR_TIMEOUT`].
    #[cfg(feature = "pdfium")]
    Timeout,
    /// Any other typed failure from rendering or the sidecar.
    Failed(String),
}

impl fmt::Display for OcrError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(feature = "pdfium")]
            Self::Cancelled => formatter.write_str("OCR canceled"),
            #[cfg(feature = "pdfium")]
            Self::Timeout => formatter.write_str("the OCR engine timed out"),
            Self::Failed(message) => formatter.write_str(message),
        }
    }
}

/// One recognized page, or the typed reason it failed.
pub(crate) type OcrResult = Result<RecognizedPage, OcrError>;

/// The user-visible stage of a running OCR job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum OcrPhase {
    /// PDFium is rasterizing the page.
    Rendering,
    /// The Windows sidecar is recognizing words.
    Recognizing,
    /// The UI is applying the recognized words as one session edit.
    Applying,
}

impl OcrPhase {
    /// Short label for the progress line in the Edit PDF card.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Rendering => "Rendering",
            Self::Recognizing => "Recognizing",
            Self::Applying => "Applying",
        }
    }

    fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Recognizing,
            2 => Self::Applying,
            _ => Self::Rendering,
        }
    }
}

/// One bounded OCR job.
///
/// The receiver, cancellation flags and phase are atomic/channel based so the
/// job can live outside a cloneable UI state: the worker owns the sender and
/// sends exactly one [`OcrResult`] before it exits.
pub(crate) struct OcrJob {
    /// The worker's single result.
    pub(crate) receiver: mpsc::Receiver<OcrResult>,
    /// Set by the UI to stop the sidecar's wait loop.
    pub(crate) cancel: Arc<AtomicBool>,
    /// Render-side cancellation shared with PDFium.
    pub(crate) render_cancel: CancellationToken,
    /// Current phase, read by the UI each frame.
    pub(crate) phase: Arc<AtomicU8>,
    /// Tab the job belongs to; results for any other tab are discarded.
    pub(crate) tab: TabId,
    /// Zero-based page being recognized.
    pub(crate) page: usize,
    /// Searchable or editable layer.
    pub(crate) mode: OcrMode,
    /// Click/selection centre in PDF points used to open the editor.
    pub(crate) target: Option<(f32, f32)>,
    /// Session revision captured when the job started.
    pub(crate) expected_revision: usize,
    /// Session byte length captured when the job started.
    pub(crate) expected_bytes: usize,
    /// The worker thread, polled by [`OcrJob::cancel_and_wait`] so a window
    /// close can wait for the sidecar to be killed and its private directory to
    /// be removed before the process exits. `None` for test-injected jobs,
    /// which have no worker.
    handle: Option<std::thread::JoinHandle<()>>,
    /// Keeps a test-only pending job's channel open; unused in production.
    _keepalive: Option<mpsc::Sender<OcrResult>>,
}

impl OcrJob {
    /// Request cancellation of both the render and the sidecar wait loop.
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.render_cancel.cancel();
    }

    /// Cancel the job and wait, bounded by `timeout`, for its worker to exit.
    ///
    /// This sets both cancellation tokens and then polls the worker's join
    /// handle every 10 ms. The sidecar wait loop checks the flag every 50 ms and
    /// runs `kill_and_cleanup`, so a normal close joins in well under 100 ms.
    ///
    /// Returns `true` once the worker has finished (or when there is no worker,
    /// as for a test-injected job) and `false` if `timeout` expired first. On a
    /// timeout the caller must not assume cleanup finished; the window-close
    /// path lets `std::process::exit(0)` run anyway, so a wedged sidecar can
    /// still outlive the process. That is the documented bound of this helper.
    pub(crate) fn cancel_and_wait(&self, timeout: Duration) -> bool {
        self.cancel();
        let deadline = Instant::now() + timeout;
        loop {
            match &self.handle {
                None => return true,
                Some(handle) if handle.is_finished() => return true,
                Some(_) if Instant::now() >= deadline => return false,
                Some(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    /// The phase the UI should display now.
    pub(crate) fn phase(&self) -> OcrPhase {
        OcrPhase::from_u8(self.phase.load(Ordering::SeqCst))
    }

    pub(crate) fn set_phase(&self, phase: OcrPhase) {
        self.phase.store(phase as u8, Ordering::SeqCst);
    }
}

#[cfg(test)]
impl OcrJob {
    /// Drop the injected keepalive sender so the next poll sees a disconnect.
    pub(crate) fn disconnect_for_test(&mut self) {
        self._keepalive = None;
    }

    /// Whether this job has a real worker thread (not a test-injected job).
    #[cfg(feature = "pdfium")]
    pub(crate) fn is_live(&self) -> bool {
        self.handle.is_some()
    }
}

/// The four temporary files of one OCR run inside a directory this job owns.
///
/// A private directory created with `create_dir` (which fails if the name
/// already exists) prevents another process from pre-placing the `.ps1` that
/// is later executed. Every file is opened with `create_new`, and the whole
/// directory is removed on success, setup failure, cancellation, timeout and
/// wait error.
#[cfg(feature = "pdfium")]
struct OcrWorkDir {
    root: PathBuf,
    image: PathBuf,
    script: PathBuf,
    stdout: PathBuf,
    stderr: PathBuf,
}

#[cfg(feature = "pdfium")]
impl OcrWorkDir {
    fn from_root(root: PathBuf) -> Self {
        Self {
            image: root.join("scan.bmp"),
            script: root.join("sidecar.ps1"),
            stdout: root.join("words.json"),
            stderr: root.join("errors.err"),
            root,
        }
    }

    /// Allocate a fresh directory, retrying only on a name collision.
    fn create() -> Result<Self, OcrError> {
        #[cfg(test)]
        if let Some(root) = test_support::work_dir() {
            return Ok(Self::from_root(root));
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        for attempt in 0..8_u64 {
            let root = std::env::temp_dir().join(format!(
                "pdfxi-ocr-{}-{nanos}-{}-{attempt}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&root) {
                Ok(()) => return Ok(Self::from_root(root)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(OcrError::Failed(format!(
                        "create OCR work directory: {error}"
                    )));
                }
            }
        }
        Err(OcrError::Failed(
            "could not allocate a private OCR work directory".to_owned(),
        ))
    }

    /// Remove the directory and every file in it, on any exit path.
    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[cfg(feature = "pdfium")]
#[derive(Debug, Deserialize)]
struct WordsFile {
    #[serde(default)]
    words: Vec<WordJson>,
}

#[cfg(feature = "pdfium")]
#[derive(Debug, Deserialize)]
struct WordJson {
    text: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    #[serde(default)]
    confidence: f32,
}

/// Rasterize one page and recognize its words, honoring a cancel flag.
///
/// The render token is the same one the job's [`OcrJob::cancel`] flips, so a
/// cancelled render unwinds through PDFium instead of finishing unnoticed.
#[cfg(feature = "pdfium")]
fn recognize_document_page_with_cancel(
    document: &Document,
    page: usize,
    cancel: &AtomicBool,
    render_cancel: &CancellationToken,
    phase: &AtomicU8,
) -> OcrResult {
    // The engine is part of Windows. Tests put a stand-in in its place.
    if cfg!(not(any(windows, test))) {
        return Err(OcrError::Failed(
            "Text recognition works only on Windows for now".to_owned(),
        ));
    }
    render_cancel
        .check()
        .map_err(|error| ocr_error("render", error))?;
    if cancel.load(Ordering::SeqCst) {
        return Err(OcrError::Cancelled);
    }
    let bytes = document
        .save()
        .map_err(|error| OcrError::Failed(error.to_string()))?;
    let renderer = pdfxi_render::PdfiumRenderer::from_bytes(bytes)
        .map_err(|error| OcrError::Failed(format!("cannot render the page for OCR: {error}")))?;
    let rendered = pdfxi_render::Renderer::render_page(
        &renderer,
        pdfxi_render::PageIndex::new(page),
        OCR_DPI / 72.0,
        render_cancel,
        &mut |_| {},
    )
    .map_err(|error| ocr_error("render", error))?;
    if cancel.load(Ordering::SeqCst) {
        return Err(OcrError::Cancelled);
    }
    phase.store(OcrPhase::Recognizing as u8, Ordering::SeqCst);
    let words = recognize_rgba(
        rendered.width(),
        rendered.height(),
        rendered.pixels(),
        cancel,
    )?;
    Ok(RecognizedPage {
        width_px: rendered.width(),
        height_px: rendered.height(),
        words,
    })
}

/// Recognize words without PDFium (used by non-PDF callers).
#[cfg(not(feature = "pdfium"))]
fn recognize_document_page_with_cancel(
    _document: &Document,
    _page: usize,
    _cancel: &AtomicBool,
    _render_cancel: &CancellationToken,
    _phase: &AtomicU8,
) -> OcrResult {
    Err(OcrError::Failed(
        "this build cannot rasterize pages: enable the pdfium feature".to_owned(),
    ))
}

/// Map a renderer error to a typed OCR failure, preserving cancellation.
#[cfg(feature = "pdfium")]
fn ocr_error(stage: &str, error: pdfxi_render::RenderError) -> OcrError {
    if error == pdfxi_render::RenderError::Cancelled {
        OcrError::Cancelled
    } else {
        OcrError::Failed(format!("cannot {stage} the page for OCR: {error}"))
    }
}

/// Rasterize one page and recognize its words (the synchronous wrapper).
///
/// Used by the ignored real-Windows-OCR test. The viewer itself always uses
/// [`start_page_ocr`], so this synchronous wrapper is test-only.
///
/// # Errors
///
/// Returns a message when rendering or the sidecar fails, times out, is
/// cancelled, or returns no words.
#[cfg(all(test, feature = "pdfium"))]
pub(crate) fn recognize_document_page(
    document: &Document,
    page: usize,
) -> Result<RecognizedPage, String> {
    recognize_document_page_with_cancel(
        document,
        page,
        &AtomicBool::new(false),
        &CancellationToken::new(),
        &AtomicU8::new(OcrPhase::Rendering as u8),
    )
    .map_err(|error| error.to_string())
}

/// Start one bounded OCR worker for `page` and return its handle.
///
/// The worker sends exactly one result: a recognized page or a typed error.
/// Cancellation, phase and the render token are shared so the UI can stop the
/// sidecar and PDFium without blocking a frame.
pub(crate) fn start_page_ocr(
    document: Document,
    page: usize,
    mode: OcrMode,
    tab: TabId,
    target: Option<(f32, f32)>,
    expected_revision: usize,
    expected_bytes: usize,
) -> OcrJob {
    let cancel = Arc::new(AtomicBool::new(false));
    let render_cancel = CancellationToken::new();
    let phase = Arc::new(AtomicU8::new(OcrPhase::Rendering as u8));
    let (sender, receiver) = mpsc::channel();

    // Test-only injection paths. Both return a job whose receiver behaves
    // exactly like the worker's, so the UI code under test is the real path.
    #[cfg(test)]
    if let Some(result) = test_support::take() {
        let _ = sender.send(result);
        return OcrJob {
            receiver,
            cancel,
            render_cancel,
            phase,
            tab,
            page,
            mode,
            target,
            expected_revision,
            expected_bytes,
            handle: None,
            _keepalive: None,
        };
    }
    #[cfg(test)]
    if test_support::pending() {
        return OcrJob {
            receiver,
            cancel,
            render_cancel,
            phase,
            tab,
            page,
            mode,
            target,
            expected_revision,
            expected_bytes,
            handle: None,
            _keepalive: Some(sender),
        };
    }

    let worker_cancel = Arc::clone(&cancel);
    let worker_render = render_cancel.clone();
    let worker_phase = Arc::clone(&phase);
    let worker_sender = sender.clone();
    let spawned = std::thread::Builder::new()
        .name("pdfxi-ocr".to_owned())
        .spawn(move || {
            let result = recognize_document_page_with_cancel(
                &document,
                page,
                &worker_cancel,
                &worker_render,
                &worker_phase,
            );
            let _ = worker_sender.send(result);
        });
    let handle = match spawned {
        Ok(handle) => Some(handle),
        Err(_) => {
            let _ = sender.send(Err(OcrError::Failed(
                "could not start the OCR worker".to_owned(),
            )));
            None
        }
    };
    OcrJob {
        receiver,
        cancel,
        render_cancel,
        phase,
        tab,
        page,
        mode,
        target,
        expected_revision,
        expected_bytes,
        handle,
        _keepalive: None,
    }
}

/// A test job with a live worker that ignores cancellation for `hold`.
///
/// The worker signals `started` as soon as it observes cancellation, then keeps
/// running for `hold`; a close that waits for it can be observed between those
/// two points.
#[cfg(test)]
pub(crate) fn blocking_job_for_test(
    hold: std::time::Duration,
    started: mpsc::Sender<()>,
) -> OcrJob {
    let (sender, receiver) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let handle = std::thread::spawn(move || {
        while !worker_cancel.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = started.send(());
        // Deliberately ignore the cancel flag: the close must wait.
        std::thread::sleep(hold);
        let _ = sender.send(Err(OcrError::Failed("test job finished".to_owned())));
    });
    OcrJob {
        receiver,
        cancel,
        render_cancel: CancellationToken::new(),
        phase: Arc::new(AtomicU8::new(OcrPhase::Recognizing as u8)),
        tab: TabId::from_u64(0),
        page: 0,
        mode: OcrMode::Editable,
        target: None,
        expected_revision: 0,
        expected_bytes: 0,
        handle: Some(handle),
        _keepalive: None,
    }
}

/// Convert recognized pixel boxes to page points and apply one OCR layer.
///
/// The raster shows the page as displayed, cropped and turned, so its pixels
/// scale to that size; the edit layer maps the boxes onto the page itself.
///
/// # Errors
///
/// Returns a message when the page geometry is unavailable or the edit layer
/// rejects the words.
pub(crate) fn apply_words(
    document: &mut Document,
    page: usize,
    recognized: &RecognizedPage,
    mode: OcrMode,
) -> Result<usize, String> {
    if recognized.width_px == 0 || recognized.height_px == 0 {
        return Err("the OCR raster has no pixels".to_owned());
    }
    let (width_pt, height_pt) = displayed_page_size(document, page)
        .map_err(|error| format!("cannot read page {}: {error}", page + 1))?;
    let scale_x = width_pt / f64::from(recognized.width_px);
    let scale_y = height_pt / f64::from(recognized.height_px);
    let placements: Vec<OcrWordPlacement> = recognized
        .words
        .iter()
        .map(|word| OcrWordPlacement {
            text: word.text.clone(),
            x: (f64::from(word.x) * scale_x) as f32,
            y: (f64::from(word.y) * scale_y) as f32,
            width: (f64::from(word.width) * scale_x) as f32,
            height: (f64::from(word.height) * scale_y) as f32,
        })
        .collect();
    let outcome = apply_ocr_text_layer(document, page, &placements, mode.layer())
        .map_err(|error| error.to_string())?;
    Ok(outcome.words)
}

/// Write a file that must not already exist inside this job's private directory.
#[cfg(feature = "pdfium")]
fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)
}

/// Create the output files with `create_new` so no pre-existing file is reused.
#[cfg(feature = "pdfium")]
fn new_output_file(path: &Path) -> Result<File, std::io::Error> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Write the BMP, sidecar script and two output files for one OCR run.
///
/// Any failure removes the whole private directory, including files created by
/// earlier steps, so a failed start leaves no multi-megabyte raster and no
/// executable script behind. The caller owns cleanup after the sidecar exits.
#[cfg(feature = "pdfium")]
fn prepare_ocr_files(bmp: &[u8], work: &OcrWorkDir) -> Result<(File, File), OcrError> {
    let fail = |stage: &str, error: std::io::Error| {
        work.cleanup();
        OcrError::Failed(format!("{stage}: {error}"))
    };
    write_new_file(&work.image, bmp).map_err(|error| fail("write OCR image", error))?;
    write_new_file(&work.script, WINDOWS_OCR_SCRIPT.as_bytes())
        .map_err(|error| fail("write OCR sidecar", error))?;
    let stdout_file =
        new_output_file(&work.stdout).map_err(|error| fail("create OCR output", error))?;
    let stderr_file =
        new_output_file(&work.stderr).map_err(|error| fail("create OCR error log", error))?;
    Ok((stdout_file, stderr_file))
}

/// Build the sidecar command. Tests may substitute a controllable command.
#[cfg(feature = "pdfium")]
fn sidecar_command(work: &OcrWorkDir) -> Command {
    #[cfg(test)]
    if let Some(spec) = test_support::sidecar_spec() {
        let mut command = crate::hidden_process::hidden_command(&spec.program);
        command.args(&spec.args);
        return command;
    }
    let mut command = crate::hidden_process::hidden_command("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&work.script)
        .arg("-Image")
        .arg(&work.image);
    command
}

/// The running sidecar process, behind the handle the tests observe.
///
/// [`Child`] is not cloneable, so a live-sidecar test cannot hold the process
/// the worker spawned. Sharing one `Child` through an `Arc<Mutex<_>>` lets the
/// test answer "is the sidecar still running?" with a single
/// `WaitForSingleObject(handle, 0)` on the exact process this job started.
///
/// The earlier probe ran `tasklist.exe` under a 5 s deadline to answer the same
/// question. Under the parallel full-suite load that spawn plus the
/// system-wide process enumeration exceeded the deadline, so a live sidecar
/// became a probe error and the test failed (BUG-093). A handle query has no
/// deadline, no external process and no PID-reuse ambiguity. The mutex is
/// uncontended in production: the worker is the only user, and a test reads it
/// only between worker steps.
#[cfg(feature = "pdfium")]
struct SidecarChild {
    handle: Arc<std::sync::Mutex<Child>>,
}

#[cfg(feature = "pdfium")]
impl SidecarChild {
    /// Wrap the freshly spawned process.
    fn new(child: Child) -> Self {
        Self {
            handle: Arc::new(std::sync::Mutex::new(child)),
        }
    }

    /// A clone of the OS handle for a live-sidecar test.
    #[cfg(test)]
    fn shared(&self) -> test_support::SharedChild {
        Arc::clone(&self.handle)
    }

    /// Lock the handle; a poisoned lock still owns a valid `Child`.
    fn lock(&self) -> std::sync::MutexGuard<'_, Child> {
        self.handle
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn try_wait(&self) -> std::io::Result<Option<std::process::ExitStatus>> {
        self.lock().try_wait()
    }

    fn kill(&self) -> std::io::Result<()> {
        self.lock().kill()
    }

    fn wait(&self) -> std::io::Result<std::process::ExitStatus> {
        self.lock().wait()
    }
}

/// Kill and reap the sidecar, then remove its whole private directory.
#[cfg(feature = "pdfium")]
fn kill_and_cleanup(child: &SidecarChild, work: &OcrWorkDir) {
    let _ = child.kill();
    let _ = child.wait();
    work.cleanup();
}

/// Run the Windows OCR sidecar over an RGBA raster.
///
/// The 50 ms wait loop checks `cancel` on every iteration: a cancellation kills
/// and reaps the child, removes every temporary file and reports a typed
/// cancellation. The 120-second timeout remains unchanged.
#[cfg(feature = "pdfium")]
fn recognize_rgba(
    width: u32,
    height: u32,
    rgba: &[u8],
    cancel: &AtomicBool,
) -> Result<Vec<OcrWord>, OcrError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(OcrError::Cancelled);
    }
    let bmp = bmp_rgb(width, height, rgba).map_err(OcrError::Failed)?;
    if cancel.load(Ordering::SeqCst) {
        return Err(OcrError::Cancelled);
    }
    let work = OcrWorkDir::create()?;
    let (stdout_file, stderr_file) = prepare_ocr_files(&bmp, &work)?;
    let child = sidecar_command(&work)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file))
        .spawn()
        .map_err(|error| {
            work.cleanup();
            OcrError::Failed(format!("start the Windows OCR engine: {error}"))
        })?;
    let child = SidecarChild::new(child);
    // Report the child the instant it exists. A test receives the exact
    // process handle, not a PID to look up later, so child startup speed,
    // machine load and PID reuse cannot change the liveness answer.
    #[cfg(test)]
    test_support::record_spawned(&child, &work.root);

    let deadline = Instant::now() + OCR_TIMEOUT;
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            kill_and_cleanup(&child, &work);
            return Err(OcrError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            // A helper that never stops writing must not fill the disk until
            // the timeout (BUG-173).
            Ok(None) if file_exceeds_limit(&work.stdout) || file_exceeds_limit(&work.stderr) => {
                kill_and_cleanup(&child, &work);
                return Err(OcrError::Failed(OCR_OUTPUT_TOO_LARGE.to_owned()));
            }
            // The 50 ms poll stays: cancellation is observed within one tick.
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                kill_and_cleanup(&child, &work);
                return Err(OcrError::Timeout);
            }
            Err(error) => {
                kill_and_cleanup(&child, &work);
                return Err(OcrError::Failed(format!(
                    "waiting for the OCR engine failed: {error}"
                )));
            }
        }
    };
    let output = read_at_most(&work.stdout, MAX_OCR_STDOUT);
    let errors = read_at_most(&work.stderr, MAX_OCR_STDERR);
    work.cleanup();
    if cancel.load(Ordering::SeqCst) {
        return Err(OcrError::Cancelled);
    }
    if !status.success() {
        let (errors, cut) = errors.unwrap_or_default();
        let mut message = String::from_utf8_lossy(&errors).trim().to_owned();
        if cut {
            message.push('\u{2026}');
        }
        return Err(OcrError::Failed(if message.is_empty() {
            format!("the OCR engine exited with {status}")
        } else {
            format!("the OCR engine failed: {message}")
        }));
    }
    let (output, cut) = output
        .map_err(|error| OcrError::Failed(format!("could not read the OCR result: {error}")))?;
    if cut {
        return Err(OcrError::Failed(OCR_OUTPUT_TOO_LARGE.to_owned()));
    }
    let text = String::from_utf8(output)
        .map_err(|_| OcrError::Failed("the OCR output is not UTF-8".to_owned()))?;
    parse_words(&text).map_err(OcrError::Failed)
}

/// Whether the running helper has already written more than the result limit.
#[cfg(feature = "pdfium")]
fn file_exceeds_limit(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > MAX_OCR_STDOUT as u64)
}

/// The first `limit` bytes of a file and whether it holds more (BUG-173).
#[cfg(feature = "pdfium")]
fn read_at_most(path: &Path, limit: usize) -> std::io::Result<(Vec<u8>, bool)> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    let cut = bytes.len() > limit;
    bytes.truncate(limit);
    Ok((bytes, cut))
}

/// Replace raw control characters inside JSON strings with a space.
///
/// `serde_json` rejects a raw U+0000-U+001F inside a string, and the Windows
/// OCR sidecar can return one in a word's text. Only characters between an
/// unescaped `"` and the next unescaped `"` are replaced: whitespace between
/// tokens is legal JSON and stays untouched, and valid escapes (`\"`, `\\`,
/// `\uXXXX`) are preserved.
#[cfg(feature = "pdfium")]
fn sanitize_json_string_controls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    for character in text.chars() {
        if !in_string {
            if character == '"' {
                in_string = true;
            }
            out.push(character);
            continue;
        }
        if escaped {
            out.push(character);
            escaped = false;
        } else if character == '\\' {
            out.push(character);
            escaped = true;
        } else if character == '"' {
            out.push(character);
            in_string = false;
        } else if character.is_control() {
            out.push(' ');
        } else {
            out.push(character);
        }
    }
    out
}

/// Replace control characters in one parsed word with spaces and trim it.
///
/// A control character in the text layer is never useful, and a stale sidecar
/// output could still carry one through a valid JSON escape such as
/// `\u0007`.
#[cfg(feature = "pdfium")]
fn clean_word_text(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Parse the sidecar's `{ "words": [...] }` JSON.
#[cfg(feature = "pdfium")]
fn parse_words(text: &str) -> Result<Vec<OcrWord>, String> {
    let trimmed = text.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Err("the OCR engine returned no words".to_owned());
    }
    let cleaned = sanitize_json_string_controls(trimmed);
    let file: WordsFile =
        serde_json::from_str(&cleaned).map_err(|error| format!("parse OCR output: {error}"))?;
    if file.words.is_empty() {
        return Err("the OCR engine recognized no words on this page".to_owned());
    }
    let mut words = Vec::with_capacity(file.words.len());
    for word in file.words {
        let text = clean_word_text(&word.text);
        if text.is_empty() {
            continue;
        }
        if !word.x.is_finite()
            || !word.y.is_finite()
            || !word.width.is_finite()
            || !word.height.is_finite()
            || word.width <= 0.0
            || word.height <= 0.0
        {
            continue;
        }
        // The Windows engine reports 100; a caller-supplied low-confidence word
        // is not trusted enough to become page text.
        if word.confidence > 0.0 && word.confidence < 30.0 {
            continue;
        }
        words.push(OcrWord {
            text,
            x: word.x,
            y: word.y,
            width: word.width,
            height: word.height,
        });
    }
    if words.is_empty() {
        return Err("the OCR engine recognized no usable words on this page".to_owned());
    }
    if words.len() > pdfxi_edit::MAX_OCR_WORDS {
        return Err("the OCR engine returned too many words".to_owned());
    }
    Ok(words)
}

/// Encode tightly packed RGBA pixels as a 24-bit bottom-up BMP.
///
/// Alpha is composited over white so the OCR engine sees a normal page image.
#[cfg(feature = "pdfium")]
fn bmp_rgb(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "the OCR raster size overflows".to_owned())?;
    if rgba.len() != expected {
        return Err(format!(
            "the OCR raster has {} bytes, expected {expected}",
            rgba.len()
        ));
    }
    let row = ((width as usize) * 3).div_ceil(4) * 4;
    let padding = row - (width as usize) * 3;
    let image_size = row
        .checked_mul(height as usize)
        .ok_or_else(|| "the OCR raster size overflows".to_owned())?;
    let file_size = 54usize
        .checked_add(image_size)
        .ok_or_else(|| "the OCR raster size overflows".to_owned())?;
    let file_size = u32::try_from(file_size)
        .map_err(|_| "the OCR raster is larger than a BMP can address".to_owned())?;
    let image_size = u32::try_from(image_size)
        .map_err(|_| "the OCR raster is larger than a BMP can address".to_owned())?;
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height).rev() {
        let row_start = y as usize * width as usize * 4;
        for x in 0..width as usize {
            let offset = row_start + x * 4;
            let alpha = u32::from(rgba[offset + 3]);
            let mix = |channel: u8| -> u8 {
                let value = u32::from(channel) * alpha + 255 * (255 - alpha);
                u8::try_from(value / 255).unwrap_or(255)
            };
            out.push(mix(rgba[offset + 2]));
            out.push(mix(rgba[offset + 1]));
            out.push(mix(rgba[offset]));
        }
        out.resize(out.len() + padding, 0);
    }
    Ok(out)
}

#[cfg(all(test, feature = "pdfium"))]
mod tests {
    use super::*;

    #[test]
    fn bmp_is_bottom_up_with_padding() {
        // 2x2: top row red/green, bottom row blue/white.
        let rgba = [
            255, 0, 0, 255, 0, 255, 0, 255, // top
            0, 0, 255, 255, 255, 255, 255, 255, // bottom
        ];
        let bmp = bmp_rgb(2, 2, &rgba).expect("BMP");
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(
            u32::from_le_bytes(bmp[10..14].try_into().expect("offset")),
            54
        );
        assert_eq!(
            u32::from_le_bytes(bmp[18..22].try_into().expect("width")),
            2
        );
        assert_eq!(
            u32::from_le_bytes(bmp[22..26].try_into().expect("height")),
            2
        );
        assert_eq!(u16::from_le_bytes(bmp[28..30].try_into().expect("bpp")), 24);
        assert_eq!(bmp.len(), 54 + 8 * 2, "2 rows padded to 8 bytes");
        // Bottom row first, BGR, then two pad bytes.
        assert_eq!(&bmp[54..60], &[255, 0, 0, 255, 255, 255]);
        assert_eq!(&bmp[60..62], &[0, 0]);
        // Top row second.
        assert_eq!(&bmp[62..68], &[0, 0, 255, 0, 255, 0]);
    }

    #[test]
    fn bmp_rejects_a_mismatched_buffer() {
        assert!(bmp_rgb(2, 2, &[0; 15]).is_err());
    }

    #[test]
    fn sidecar_json_parses_words_and_skips_bad_boxes() {
        let json = r#"{
            "language": "en-US",
            "words": [
                {"text":"Hello","x":10,"y":20,"width":30,"height":12,"confidence":100},
                {"text":"  ","x":1,"y":1,"width":1,"height":1,"confidence":100},
                {"text":"Bad","x":0,"y":0,"width":-1,"height":1,"confidence":100},
                {"text":"Low","x":1,"y":1,"width":5,"height":5,"confidence":5},
                {"text":"OCR","x":50,"y":20,"width":20,"height":12,"confidence":100}
            ]
        }"#;
        let words = parse_words(json).expect("parse");
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "Hello");
        assert_eq!(words[1].text, "OCR");
    }

    #[test]
    fn sidecar_json_empty_is_an_error() {
        assert!(parse_words(r#"{"words":[]}"#).is_err());
        assert!(parse_words("").is_err());
        assert!(parse_words("not json").is_err());
    }

    /// BUG-113: the Windows sidecar can return a raw control character inside
    /// a word's text. One such byte must not fail the whole page.
    #[test]
    fn sidecar_json_raw_control_character_in_a_word_is_replaced() {
        let json = "{\"words\":[{\"text\":\"Hel\u{0007}lo\",\"x\":1,\"y\":2,\"width\":3,\"height\":4,\"confidence\":100}]}";
        let words = parse_words(json).expect("a raw BEL inside a word must not fail the page");
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "Hel lo");
        assert!(
            !words[0].text.chars().any(char::is_control),
            "a control character reached the text layer: {:?}",
            words[0].text
        );
    }

    /// Raw tabs, newlines and carriage returns between JSON tokens are legal
    /// whitespace and must not be rewritten by the control-character scan.
    #[test]
    fn sidecar_json_whitespace_between_tokens_still_parses() {
        let json = "{\n\t\"words\":\r\n[\n{\"text\":\"Hi\",\"x\":1,\"y\":2,\"width\":3,\"height\":4,\"confidence\":100}\n]\n}";
        let words = parse_words(json).expect("raw JSON whitespace outside strings is legal");
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "Hi");
    }

    /// Valid escapes inside strings must survive the scan unchanged.
    #[test]
    fn sidecar_json_valid_escapes_are_preserved() {
        let json = r#"{"words":[{"text":"say \"hi\" \\ ok","x":1,"y":2,"width":3,"height":4,"confidence":100}]}"#;
        let words = parse_words(json).expect("parse");
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "say \"hi\" \\ ok");
    }

    /// A control character arriving through a valid JSON escape is decoded by
    /// serde and must still be stripped from the word text.
    #[test]
    fn sidecar_json_escaped_control_character_is_stripped_from_the_word() {
        let json = r#"{"words":[{"text":"For\u0007ward","x":1,"y":2,"width":3,"height":4,"confidence":100}]}"#;
        let words = parse_words(json).expect("a valid escape must parse");
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].text, "For ward");
        assert!(
            !words[0].text.chars().any(char::is_control),
            "a control character reached the text layer: {:?}",
            words[0].text
        );
    }

    /// A raw control character right after an escaped quote or an escaped
    /// backslash must not flip the string-state scanner: the rest of the
    /// document still parses and the decoded text stays correct.
    #[test]
    fn sidecar_json_control_beside_an_escape_does_not_confuse_the_scan() {
        let json = "{\"words\":[\
            {\"text\":\"a\\\"\u{0007}b\",\"x\":1,\"y\":2,\"width\":3,\"height\":4,\"confidence\":100},\
            {\"text\":\"c\\\\\u{0007}d\",\"x\":5,\"y\":6,\"width\":7,\"height\":8,\"confidence\":100}\
        ]}";
        let words = parse_words(json).expect("escapes and a raw control must parse");
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "a\" b");
        assert_eq!(words[1].text, "c\\ d");
    }

    #[test]
    fn cancel_before_the_sidecar_is_a_typed_cancellation() {
        let cancel = AtomicBool::new(true);
        let result = recognize_rgba(2, 2, &[255; 16], &cancel);
        assert_eq!(result, Err(OcrError::Cancelled));
        assert_eq!(OCR_TIMEOUT, Duration::from_secs(120));
    }

    #[test]
    fn a_failed_ocr_setup_removes_files_written_before_the_failure() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "pdfxi-ocr-cleanup-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir(&root).expect("create the OCR cleanup fixture directory");
        let work = OcrWorkDir::from_root(root.clone());
        // The script path is a directory, so the second write fails after the
        // raster has already been written.
        std::fs::create_dir(&work.script).expect("block the sidecar write");
        let result = prepare_ocr_files(&[1, 2, 3], &work);
        assert!(matches!(result, Err(OcrError::Failed(_))));
        assert!(
            !work.image.exists(),
            "the BMP written before the failure was left behind"
        );
        assert!(!work.stdout.exists());
        assert!(!work.stderr.exists());
        assert!(
            !root.exists(),
            "the whole private work directory was left behind"
        );
    }

    /// BUG-093: the live-sidecar liveness answer comes from the child's own
    /// process handle.
    ///
    /// This is the property the old probe lacked: it answered with a
    /// `tasklist.exe` run bounded by a 5 s deadline, so a loaded machine turned
    /// a running sidecar into a probe error. The handle query is local and has
    /// no deadline, and a reaped child is still reported dead.
    #[test]
    #[cfg(windows)]
    fn the_sidecar_liveness_answer_comes_from_its_own_handle() {
        // The injected-failure test is global; serialize the liveness probes.
        let _guard = test_support::LIVE_SIDECAR_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        use std::process::{Command, Stdio};
        let (program, args) = test_support::stand_in_command();
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn the stand-in sidecar");
        let child: test_support::SharedChild = Arc::new(std::sync::Mutex::new(child));
        let _cleanup = test_support::StandInCleanup::new(Arc::clone(&child), None);

        let started = Instant::now();
        let alive = test_support::child_is_alive(&child).expect("query the running stand-in");
        assert!(alive, "a running stand-in must be reported alive");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "the liveness answer took {:?}; it must come from the process handle, not a \
             process enumeration with a deadline",
            started.elapsed()
        );

        {
            let mut child = child.lock().unwrap_or_else(|error| error.into_inner());
            child.kill().expect("kill the stand-in");
            child.wait().expect("reap the stand-in");
        }
        assert!(
            !test_support::child_is_alive(&child).expect("query the reaped stand-in"),
            "a reaped stand-in must be reported dead"
        );
    }

    /// A real Windows sidecar is replaced by a stand-in `waitfor.exe` process,
    /// a single native process that blocks for 30 s.
    ///
    /// The worker reports the exact child it spawned, and the test reads that
    /// child's liveness from its own handle ([`test_support::child_is_alive`]):
    /// no process enumeration and no wall-clock deadline, so a loaded machine
    /// cannot make a live sidecar look dead (BUG-093). Cancellation must still
    /// kill the child and remove the private work directory before the job is
    /// dropped, not merely flip the in-memory flags.
    #[test]
    #[cfg(windows)]
    fn cancelling_the_sidecar_kills_the_child_and_removes_the_work_directory() {
        use std::thread;
        let _guard = test_support::LIVE_SIDECAR_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        test_support::clear_sidecar();
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("pdfxi-ocr-live-{}-{unique}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir(&root).expect("create the live sidecar work directory");
        let (spec, spawned_rx) = test_support::blocking_sidecar(root.clone());
        test_support::set_sidecar(spec);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let handle = thread::spawn(move || recognize_rgba(2, 2, &[255; 16], &worker_cancel));

        let spawned = spawned_rx
            .recv_timeout(Duration::from_secs(30))
            .expect("the OCR worker must spawn its sidecar");
        let _cleanup =
            test_support::StandInCleanup::new(spawned.child.clone(), Some(spawned.root.clone()));
        test_support::assert_sidecar_alive(&spawned.child, spawned.pid, "before cancel");

        cancel.store(true, Ordering::SeqCst);
        let result = handle.join().expect("the OCR worker did not panic");
        assert_eq!(result, Err(OcrError::Cancelled));
        test_support::assert_sidecar_dead(&spawned.child, spawned.pid, "after cancellation");
        assert!(
            !root.exists(),
            "the private work directory survived cancellation"
        );
        test_support::clear_sidecar();
    }

    /// BUG-173: a helper that writes too much, once or without end, gives one
    /// short error, and its files are gone.
    #[test]
    #[cfg(all(windows, feature = "pdfium"))]
    fn too_much_helper_output_is_a_short_error() {
        let _guard = test_support::LIVE_SIDECAR_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let folder = crate::test_scratch::folder("ocr-flood");
        let large = folder.join("large.txt");
        std::fs::write(&large, vec![b'x'; MAX_OCR_STDOUT + 1]).expect("large output");
        let errors = folder.join("errors.txt");
        std::fs::write(&errors, vec![b'e'; 1024 * 1024]).expect("large error text");
        let (large, errors) = (large.display(), errors.display());
        for (name, line) in [
            ("once", format!("type {large}")),
            ("endless", format!("for /L %i in (0,0,1) do @type {large}")),
            ("errors", format!("type {errors} 1>&2 & exit 3")),
        ] {
            let root = folder.join(name);
            std::fs::create_dir(&root).expect("work directory");
            test_support::set_sidecar(test_support::SidecarSpec {
                program: "cmd.exe".to_owned(),
                args: vec!["/D".to_owned(), "/C".to_owned(), line],
                work_dir: Some(root.clone()),
                spawned: None,
            });
            let started = Instant::now();
            let result = recognize_rgba(2, 2, &[255; 16], &AtomicBool::new(false));
            test_support::clear_sidecar();
            let Err(OcrError::Failed(message)) = result else {
                panic!("{name}: {result:?}");
            };
            if name == "errors" {
                assert!(message.starts_with("the OCR engine failed: eee"));
                assert!(message.len() < MAX_OCR_STDERR + 100, "{}", message.len());
            } else {
                assert_eq!(message, OCR_OUTPUT_TOO_LARGE, "{name}");
            }
            assert!(
                started.elapsed() < OCR_TIMEOUT / 4,
                "{name} is stopped early"
            );
            assert!(!root.exists(), "{name}: the helper's files are removed");
        }
    }

    /// BUG-096: a failed liveness query fails the check the OCR cancel tests
    /// use, rather than looking like a dead sidecar.
    #[test]
    #[cfg(all(windows, feature = "pdfium"))]
    #[should_panic(expected = "liveness query failed")]
    fn a_failed_liveness_query_fails_the_cancel_check() {
        // The injection is global, so serialize with the live-sidecar tests.
        let _guard = test_support::LIVE_SIDECAR_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        use std::process::{Command, Stdio};
        let (program, args) = test_support::stand_in_command();
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn the stand-in sidecar");
        let child: test_support::SharedChild = Arc::new(std::sync::Mutex::new(child));
        let _cleanup = test_support::StandInCleanup::new(Arc::clone(&child), None);
        let _failure = test_support::LivenessFailureGuard::new();

        // Exactly the helper the cancel tests call: an unqueryable handle must
        // panic with the liveness message, not report the sidecar dead.
        test_support::assert_sidecar_alive(&child, 0, "direct failed-query check");
    }

    /// BUG-096: the same failed query must also fail the dead-sidecar check.
    #[test]
    #[cfg(all(windows, feature = "pdfium"))]
    #[should_panic(expected = "liveness query failed")]
    fn a_failed_liveness_query_fails_the_dead_check() {
        let _guard = test_support::LIVE_SIDECAR_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        use std::process::{Command, Stdio};
        let (program, args) = test_support::stand_in_command();
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn the stand-in sidecar");
        let child: test_support::SharedChild = Arc::new(std::sync::Mutex::new(child));
        let _cleanup = test_support::StandInCleanup::new(Arc::clone(&child), None);
        let _failure = test_support::LivenessFailureGuard::new();

        test_support::assert_sidecar_dead(&child, 0, "direct failed-query dead check");
    }

    #[test]
    #[ignore = "requires the Windows OCR language pack"]
    fn windows_ocr_recognizes_a_rendered_page() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/text-hello.pdf");
        let bytes = std::fs::read(path).expect("read fixture");
        let document = Document::from_bytes(bytes).expect("parse fixture");
        let started = Instant::now();
        let recognized = recognize_document_page(&document, 0).expect("Windows OCR");
        println!(
            "OCR render+sidecar: {:?} at {} DPI, one page",
            started.elapsed(),
            OCR_DPI
        );
        assert!(
            recognized
                .words
                .iter()
                .any(|word| word.text.eq_ignore_ascii_case("Hello")),
            "words: {:?}",
            recognized.words
        );
        let mut candidate = document;
        let count = apply_words(&mut candidate, 0, &recognized, OcrMode::Editable)
            .expect("apply editable OCR");
        assert!(count >= 2);
        let saved = candidate.save().expect("save");
        let reopened = Document::from_bytes(saved).expect("reparse");
        let text = reopened.page_text(0).expect("text");
        assert!(text.contains("Hello"), "text {text:?}");
    }

    /// Render page one at 144 DPI and return it with the bounds of its dark pixels.
    #[cfg(feature = "pdfium")]
    fn dark_bounds(document: &Document) -> (pdfxi_render::RenderedPage, [f32; 4]) {
        let bytes = document.save().expect("save");
        let renderer = pdfxi_render::PdfiumRenderer::from_bytes(bytes).expect("renderer");
        let page = pdfxi_render::Renderer::render_page(
            &renderer,
            pdfxi_render::PageIndex::new(0),
            2.0,
            &CancellationToken::new(),
            &mut |_| {},
        )
        .expect("render");
        let mut bounds = [f32::MAX, f32::MAX, 0.0, 0.0];
        for (index, pixel) in page.pixels().as_chunks::<4>().0.iter().enumerate() {
            if pixel[0] < 128 {
                let x = (index % page.width() as usize) as f32;
                let y = (index / page.width() as usize) as f32;
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x + 1.0),
                    bounds[3].max(y + 1.0),
                ];
            }
        }
        assert!(bounds[2] > bounds[0], "nothing dark was drawn");
        (page, bounds)
    }

    /// BUG-166: the words must cover the same pixels they were read from, on
    /// pages with an offset MediaBox, a crop and every `/Rotate`.
    #[cfg(feature = "pdfium")]
    #[test]
    fn recognized_words_land_on_the_pixels_they_came_from() {
        use pdfxi_core::{Dictionary, Object, PageOperation, PagePlan, RotationTarget};
        let folder = std::env::var_os("PDFXI_OCR_SHOTS").map(PathBuf::from);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/text-hello.pdf");
        // The second crop reaches past the MediaBox, which clips it.
        let crops = [[100.0, 150.0, 500.0, 700.0], [100.0, 0.0, 900.0, 700.0]];
        for (turns, crop) in (0..8).map(|case| (case % 4, crops[case as usize / 4])) {
            // The scan stand-in: one bar that looks 160 by 24 points on screen.
            let bar = if turns % 2 == 0 {
                "200 400 160 24"
            } else {
                "200 400 24 160"
            };
            let mut document =
                Document::from_bytes(std::fs::read(&path).expect("fixture")).expect("parse");
            let contents = document.page(0).expect("page").contents[0];
            document
                .set_object(
                    contents,
                    Object::Stream {
                        dictionary: Dictionary::new(),
                        data: format!("0 g {bar} re f").into_bytes(),
                    },
                )
                .expect("bar");
            let document = Document::from_bytes(document.save().expect("save")).expect("parse");
            let plan = PagePlan::identity()
                .then(PageOperation::SetBoxes {
                    target: RotationTarget::All,
                    media_box: Some([20.0, 30.0, 640.0, 830.0]),
                    crop_box: Some(crop),
                })
                .and_then(|plan| {
                    plan.then(PageOperation::Rotate {
                        target: RotationTarget::All,
                        quarter_turns: turns,
                    })
                })
                .expect("plan");
            let document = Document::from_bytes(document.apply_page_plan(&plan).expect("apply"))
                .expect("parse");

            let (scan, bar) = dark_bounds(&document);
            let recognized = RecognizedPage {
                width_px: scan.width(),
                height_px: scan.height(),
                words: vec![OcrWord {
                    text: "RECOGNIZED".to_owned(),
                    x: bar[0],
                    y: bar[1],
                    width: bar[2] - bar[0],
                    height: bar[3] - bar[1],
                }],
            };
            let mut layered = document.clone();
            apply_words(&mut layered, 0, &recognized, OcrMode::Editable).expect("apply");
            let (after, text) = dark_bounds(&layered);
            let near = 3.0;
            assert!(
                text[0] >= bar[0] - near
                    && text[1] >= bar[1] - near
                    && text[2] <= bar[2] + near
                    && text[3] <= bar[3] + near,
                "{turns} turns: text {text:?} left the scanned word {bar:?}"
            );
            assert!(
                text[2] - text[0] > (bar[2] - bar[0]) * 0.7
                    && text[3] - text[1] < (bar[3] - bar[1]) * 0.8,
                "{turns} turns: text {text:?} is not one upright line in {bar:?}"
            );
            assert!((after.width(), after.height()) == (scan.width(), scan.height()));

            // Editing the word keeps it in place and upright.
            let mut edited = layered.clone();
            pdfxi_edit::replace_text_block_inline(&mut edited, 0, 0, "RECOGNISED").expect("edit");
            let (_, moved) = dark_bounds(&edited);
            assert!(
                text.iter().zip(moved).all(|(a, b)| (a - b).abs() <= near),
                "{turns} turns: {text:?} moved to {moved:?}"
            );

            // The invisible layer sits on the scan and leaves it unchanged.
            let mut searchable = document.clone();
            apply_words(&mut searchable, 0, &recognized, OcrMode::Searchable).expect("apply");
            let (same, _) = dark_bounds(&searchable);
            assert!(same.pixels() == scan.pixels(), "the scan is unchanged");
            let rect = |document: &Document| {
                let saved = Document::from_bytes(document.save().expect("save")).expect("parse");
                let model = pdfxi_edit::text_blocks(&saved, 0).expect("model");
                model.blocks[0].rect
            };
            assert_eq!(rect(&searchable), rect(&layered), "{turns} turns");

            if let Some(folder) = folder.as_ref().filter(|_| crop == crops[0]) {
                std::fs::create_dir_all(folder).expect("folder");
                for (name, page) in [("scan", &scan), ("text", &after)] {
                    let bmp = bmp_rgb(page.width(), page.height(), page.pixels()).expect("BMP");
                    std::fs::write(folder.join(format!("{turns}-{name}.bmp")), bmp).expect("write");
                }
            }
        }
    }

    #[test]
    fn apply_words_converts_pixels_and_replaces_content() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/text-hello.pdf");
        let bytes = std::fs::read(path).expect("read fixture");
        let mut document = Document::from_bytes(bytes).expect("parse fixture");
        let recognized = RecognizedPage {
            width_px: 2550,
            height_px: 3300,
            words: vec![
                OcrWord {
                    text: "Hello".to_owned(),
                    x: 300.0,
                    y: 250.0,
                    width: 110.0,
                    height: 35.0,
                },
                OcrWord {
                    text: "OCR".to_owned(),
                    x: 420.0,
                    y: 250.0,
                    width: 60.0,
                    height: 35.0,
                },
            ],
        };
        let count = apply_words(&mut document, 0, &recognized, OcrMode::Editable).expect("apply");
        assert_eq!(count, 2);
        let saved = document.save().expect("save");
        let reopened = Document::from_bytes(saved).expect("reparse");
        let text = reopened.page_text(0).expect("text");
        assert!(text.contains("Hello"), "text {text:?}");
        assert!(text.contains("OCR"), "text {text:?}");
        assert!(!text.contains("Hello from PDFXI"), "text {text:?}");
    }
}

/// Test-only completion injection for the deterministic Edit PDF job tests.
#[cfg(test)]
pub(crate) mod test_support {
    use super::{OcrError, OcrResult, RecognizedPage};
    use std::cell::{Cell, RefCell};
    #[cfg(feature = "pdfium")]
    use std::path::PathBuf;
    #[cfg(feature = "pdfium")]
    use std::sync::Mutex;

    thread_local! {
        static COMPLETION: RefCell<Option<OcrResult>> = const { RefCell::new(None) };
        static PENDING: Cell<bool> = const { Cell::new(false) };
    }

    /// A complete replacement command line for the Windows sidecar.
    ///
    /// `work_dir`, when set, is an existing directory the test created so it
    /// can observe the child and the files that must be removed. The override is
    /// global because `recognize_rgba` runs on its own worker thread.
    #[cfg(feature = "pdfium")]
    #[derive(Clone)]
    pub(crate) struct SidecarSpec {
        pub program: String,
        pub args: Vec<String>,
        pub work_dir: Option<PathBuf>,
        /// Optional observer that receives the spawned sidecar's PID and its
        /// exact process handle.
        ///
        /// Tests answer "is it alive?" from that handle instead of making the
        /// child write its PID to a file or enumerating processes: the handle
        /// exists as soon as `spawn` returns, so nothing depends on the child's
        /// startup or on the machine's load.
        pub spawned: Option<std::sync::mpsc::Sender<SpawnedSidecar>>,
    }

    #[cfg(feature = "pdfium")]
    static SIDECAR: Mutex<Option<SidecarSpec>> = Mutex::new(None);

    /// Serialize the live-sidecar tests: the command override is global because
    /// `recognize_rgba` runs on its own worker thread, so two parallel tests
    /// must not displace each other's `SidecarSpec`.
    #[cfg(all(windows, feature = "pdfium"))]
    pub(crate) static LIVE_SIDECAR_LOCK: Mutex<()> = Mutex::new(());

    /// The exact sidecar process handle shared with a live-sidecar test.
    #[cfg(feature = "pdfium")]
    pub(crate) type SharedChild = std::sync::Arc<std::sync::Mutex<std::process::Child>>;

    /// The sidecar the worker spawned: its PID, its exact process handle and
    /// the private directory it was given.
    ///
    /// A test answers "is the sidecar alive?" with [`child_is_alive`] on
    /// `child`: one `WaitForSingleObject(handle, 0)` on the process this job
    /// started, not an enumeration of every process on the machine.
    #[cfg(feature = "pdfium")]
    pub(crate) struct SpawnedSidecar {
        /// The child's PID, for failure messages.
        pub pid: u32,
        /// The same handle the worker kills and reaps.
        pub child: SharedChild,
        /// The private work directory the worker must remove.
        pub root: PathBuf,
    }

    /// A `waitfor.exe` command line with a process- and spawn-unique signal
    /// name.
    ///
    /// `waitfor.exe` signal names are global to the Windows session and accept
    /// only alphanumerics. A second `waitfor` using a name that is already
    /// being waited on exits immediately. One generator for every live-sidecar
    /// test (instead of a counter per module, both starting at 0) keeps two
    /// tests from ever minting the same name, even when a failed test leaves
    /// its child behind (BUG-093).
    #[cfg(feature = "pdfium")]
    pub(crate) fn stand_in_command() -> (String, Vec<String>) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let signal = format!("PdfxiOcrSidecar{}{unique}", std::process::id());
        (
            "waitfor.exe".to_owned(),
            vec!["/t".to_owned(), "30".to_owned(), signal],
        )
    }

    /// Install a `waitfor.exe` stand-in sidecar for one OCR job in `root`.
    ///
    /// Returns the spec to pass to [`set_sidecar`] and the channel that
    /// receives the exact child the worker spawns.
    #[cfg(feature = "pdfium")]
    pub(crate) fn blocking_sidecar(
        root: PathBuf,
    ) -> (SidecarSpec, std::sync::mpsc::Receiver<SpawnedSidecar>) {
        let (program, args) = stand_in_command();
        let (sender, receiver) = std::sync::mpsc::channel();
        (
            SidecarSpec {
                program,
                args,
                work_dir: Some(root),
                spawned: Some(sender),
            },
            receiver,
        )
    }

    /// Set while a test forces every liveness query to fail.
    #[cfg(feature = "pdfium")]
    static LIVENESS_FAILURE: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);

    /// Force liveness queries to fail until this guard is dropped.
    ///
    /// BUG-096: the cancel tests must fail loudly when the process handle
    /// cannot be queried. This makes that branch reachable without breaking a
    /// handle, and the guard restores normal answers even on a panic.
    #[cfg(feature = "pdfium")]
    pub(crate) struct LivenessFailureGuard;

    #[cfg(feature = "pdfium")]
    impl LivenessFailureGuard {
        pub(crate) fn new() -> Self {
            LIVENESS_FAILURE.store(true, std::sync::atomic::Ordering::SeqCst);
            Self
        }
    }

    #[cfg(feature = "pdfium")]
    impl Drop for LivenessFailureGuard {
        fn drop(&mut self) {
            LIVENESS_FAILURE.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// Assert that the sidecar handle answers "running".
    ///
    /// A failed query is a test failure, never "dead" (BUG-089); the cancel
    /// tests use this helper so an unqueryable handle cannot silently pass.
    #[cfg(feature = "pdfium")]
    pub(crate) fn assert_sidecar_alive(child: &SharedChild, pid: u32, context: &str) {
        match child_is_alive(child) {
            Ok(true) => {}
            Ok(false) => panic!("sidecar {pid} exited unexpectedly ({context})"),
            Err(error) => panic!("the sidecar {pid} liveness query failed ({context}): {error}"),
        }
    }

    /// Assert that the sidecar handle answers "dead"; a failed query fails.
    #[cfg(feature = "pdfium")]
    pub(crate) fn assert_sidecar_dead(child: &SharedChild, pid: u32, context: &str) {
        match child_is_alive(child) {
            Ok(false) => {}
            Ok(true) => panic!("sidecar {pid} survived ({context})"),
            Err(error) => panic!("the sidecar {pid} liveness query failed ({context}): {error}"),
        }
    }

    /// Whether `child` is still running, read from its own process handle.
    ///
    /// `Ok(false)` is a real observation that the process exited. [`Err`] means
    /// the handle could not be queried; a caller must fail the test with that
    /// error and never treat it as "dead" (BUG-089). There is no deadline
    /// involved, so machine load cannot turn a live sidecar into a failure.
    #[cfg(feature = "pdfium")]
    pub(crate) fn child_is_alive(child: &SharedChild) -> std::io::Result<bool> {
        if LIVENESS_FAILURE.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(std::io::Error::other(
                "injected liveness query failure (BUG-096 test)",
            ));
        }
        let mut child = child.lock().unwrap_or_else(|error| error.into_inner());
        match child.try_wait() {
            Ok(Some(_)) => Ok(false),
            Ok(None) => Ok(true),
            Err(error) => Err(error),
        }
    }

    /// Kills a stand-in sidecar and removes its private directory on drop.
    ///
    /// A panicking assertion unwinds through this guard, so a failed run cannot
    /// leave a `waitfor.exe` process or a work directory behind for the next
    /// test in the same binary (BUG-093).
    #[cfg(feature = "pdfium")]
    pub(crate) struct StandInCleanup {
        child: SharedChild,
        root: Option<PathBuf>,
    }

    #[cfg(feature = "pdfium")]
    impl StandInCleanup {
        /// Guard the child and, when given, the directory reported by
        /// [`SpawnedSidecar`].
        pub(crate) fn new(child: SharedChild, root: Option<PathBuf>) -> Self {
            Self { child, root }
        }
    }

    #[cfg(feature = "pdfium")]
    impl Drop for StandInCleanup {
        fn drop(&mut self) {
            let mut child = self.child.lock().unwrap_or_else(|error| error.into_inner());
            let _ = child.kill();
            let _ = child.wait();
            drop(child);
            if let Some(root) = &self.root {
                let _ = std::fs::remove_dir_all(root);
            }
        }
    }

    /// Report the sidecar to a test that installed [`SidecarSpec::spawned`].
    #[cfg(feature = "pdfium")]
    pub(super) fn record_spawned(child: &super::SidecarChild, root: &std::path::Path) {
        let sender = SIDECAR
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .and_then(|spec| spec.spawned.clone());
        if let Some(sender) = sender {
            let shared = child.shared();
            let pid = child.lock().id();
            let _ = sender.send(SpawnedSidecar {
                pid,
                child: shared,
                root: root.to_path_buf(),
            });
        }
    }

    /// Inject the next job result so no Windows sidecar is started.
    pub(crate) fn set_completion(result: Result<RecognizedPage, OcrError>) {
        COMPLETION.with(|slot| *slot.borrow_mut() = Some(result));
    }

    /// Make the next job wait indefinitely until the UI cancels it.
    pub(crate) fn set_pending(pending: bool) {
        PENDING.with(|flag| flag.set(pending));
    }

    /// Replace the sidecar command for the live-cleanup test.
    #[cfg(feature = "pdfium")]
    pub(crate) fn set_sidecar(spec: SidecarSpec) {
        *SIDECAR.lock().unwrap_or_else(|error| error.into_inner()) = Some(spec);
    }

    /// Remove only the sidecar override; `clear` deliberately leaves it alone
    /// so parallel tests cannot displace a live cleanup test's command.
    #[cfg(feature = "pdfium")]
    pub(crate) fn clear_sidecar() {
        *SIDECAR.lock().unwrap_or_else(|error| error.into_inner()) = None;
    }

    /// Remove the thread-local injected behavior.
    pub(crate) fn clear() {
        COMPLETION.with(|slot| *slot.borrow_mut() = None);
        PENDING.with(|flag| flag.set(false));
    }

    pub(super) fn take() -> Option<OcrResult> {
        COMPLETION.with(|slot| slot.borrow_mut().take())
    }

    pub(super) fn pending() -> bool {
        PENDING.with(|flag| flag.get())
    }

    #[cfg(feature = "pdfium")]
    pub(super) fn work_dir() -> Option<PathBuf> {
        SIDECAR
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .and_then(|spec| spec.work_dir.clone())
    }

    #[cfg(feature = "pdfium")]
    pub(super) fn sidecar_spec() -> Option<SidecarSpec> {
        SIDECAR
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}
