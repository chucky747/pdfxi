//! Offscreen pictures of the real viewer frame, for design review.
//!
//! Nothing here opens a window or uses the mouse. Each frame is tessellated and
//! drawn by a small software rasterizer, so a design change can be looked at
//! without touching the desktop. The pictures are written only when
//! `PDFXI_SHOTS` names a folder. `PDFXI_SHOTS_ONLY` limits them to a comma
//! separated list of screen names, such as `password,find`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{Color32, ColorImage, TextureId, pos2, vec2};

use crate::design::ButtonKind;
use crate::settings::{ThemePreference, WindowControlStyle};
use crate::ui::library::{Library, LibraryEntry};
use crate::ui::{AppCommand, PdfxiApp};

/// Default physical pixels per UI point, matching the 150% desktop in the
/// review.
const SCALE: f32 = 1.5;

/// The 200% review scale (T-0513 asks for one 2x picture in each theme).
const SCALE_2X: f32 = 2.0;

/// A drawn frame: opaque RGB pixels.
pub(crate) struct Frame {
    width: usize,
    height: usize,
    pixels: Vec<Color32>,
}

fn apply_textures(textures: &mut HashMap<TextureId, ColorImage>, delta: &egui::TexturesDelta) {
    for (id, change) in &delta.set {
        let egui::ImageData::Color(image) = &change.image;
        match change.pos {
            None => {
                textures.insert(*id, (**image).clone());
            }
            Some([left, top]) => {
                let target = textures.get_mut(id).expect("patched texture exists");
                for y in 0..image.size[1] {
                    for x in 0..image.size[0] {
                        target[(left + x, top + y)] = image[(x, y)];
                    }
                }
            }
        }
    }
    for id in &delta.free {
        textures.remove(id);
    }
}

fn sample(texture: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = texture.size;
    let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x.fract(), y.fract());
    let mut out = [0.0; 4];
    for (px, py, weight) in [
        (x0, y0, (1.0 - fx) * (1.0 - fy)),
        (x1, y0, fx * (1.0 - fy)),
        (x0, y1, (1.0 - fx) * fy),
        (x1, y1, fx * fy),
    ] {
        for (channel, value) in out.iter_mut().zip(texture[(px, py)].to_array()) {
            *channel += f32::from(value) / 255.0 * weight;
        }
    }
    out
}

fn fill_triangle(
    frame: &mut Frame,
    clip: egui::Rect,
    v: [egui::epaint::Vertex; 3],
    texture: &ColorImage,
    scale: f32,
) {
    let p: Vec<egui::Pos2> = v.iter().map(|vertex| vertex.pos * scale).collect();
    let area = (p[1] - p[0]).x * (p[2] - p[0]).y - (p[1] - p[0]).y * (p[2] - p[0]).x;
    if area.abs() < 1e-6 {
        return;
    }
    let bounds = egui::Rect::from_points(&p).intersect(clip);
    let x_range = bounds.left().floor().max(0.0) as usize
        ..(bounds.right().ceil().max(0.0) as usize).min(frame.width);
    for y in bounds.top().floor().max(0.0) as usize
        ..(bounds.bottom().ceil().max(0.0) as usize).min(frame.height)
    {
        for x in x_range.clone() {
            let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
            if !clip.contains(at) {
                continue;
            }
            let edge = |a: egui::Pos2, b: egui::Pos2| {
                ((b - a).x * (at - a).y - (b - a).y * (at - a).x) / area
            };
            let w = [edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1])];
            if w.iter().any(|part| *part < 0.0) {
                continue;
            }
            let mix = |get: &dyn Fn(&egui::epaint::Vertex) -> f32| {
                (0..3).map(|i| get(&v[i]) * w[i]).sum::<f32>()
            };
            let texel = sample(texture, mix(&|q| q.uv.x), mix(&|q| q.uv.y));
            let color: Vec<f32> = (0..4)
                .map(|i| mix(&|q| f32::from(q.color.to_array()[i])) / 255.0 * texel[i])
                .collect();
            let target = &mut frame.pixels[y * frame.width + x];
            let old = target.to_array();
            let blend = |i: usize| {
                ((color[i] + f32::from(old[i]) / 255.0 * (1.0 - color[3])) * 255.0).round() as u8
            };
            *target = Color32::from_rgb(blend(0), blend(1), blend(2));
        }
    }
}

/// Draw whatever `ui` paints, with the same settling loop as the review
/// pictures.
///
/// Used by the error-banner evidence pictures to draw just that panel (and by
/// the default full frame above). The body never opens a window.
pub(crate) fn draw_with(
    app: &mut PdfxiApp,
    size: egui::Vec2,
    click: Option<egui::Pos2>,
    ui: &mut dyn FnMut(&mut PdfxiApp, &egui::Context),
) -> Frame {
    draw_with_scale(app, size, click, SCALE, ui)
}

/// [`draw_with`] at an explicit physical scale.
pub(crate) fn draw_with_scale(
    app: &mut PdfxiApp,
    size: egui::Vec2,
    click: Option<egui::Pos2>,
    scale: f32,
    ui: &mut dyn FnMut(&mut PdfxiApp, &egui::Context),
) -> Frame {
    draw_with_scale_frames(app, size, click, scale, 8, ui)
}

/// [`draw_with_scale`] with an explicit frame count.
///
/// The picture suite needs eight frames so popups and scroll positions settle.
/// A test that only needs the painted widgets can use fewer.
pub(crate) fn draw_with_scale_frames(
    app: &mut PdfxiApp,
    size: egui::Vec2,
    click: Option<egui::Pos2>,
    scale: f32,
    frames: usize,
    ui: &mut dyn FnMut(&mut PdfxiApp, &egui::Context),
) -> Frame {
    draw_with_scale_frames_pressed(app, size, click, scale, frames, false, ui)
}

/// [`draw_with_scale_frames`] that can hold the pointer button down.
///
/// With `press` the button stays down from the fourth frame to the end (no
/// release), so a settled pressed state can be captured; without it the
/// pointer performs an ordinary move-press-release.
pub(crate) fn draw_with_scale_frames_pressed(
    app: &mut PdfxiApp,
    size: egui::Vec2,
    click: Option<egui::Pos2>,
    scale: f32,
    frames: usize,
    press: bool,
    ui: &mut dyn FnMut(&mut PdfxiApp, &egui::Context),
) -> Frame {
    let ctx = egui::Context::default();
    let mut textures = HashMap::new();
    let mut output = None;
    for step in 0..frames {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
            time: Some(f64::from(step as u32) * 0.5),
            focused: true,
            ..Default::default()
        };
        if let Some(pos) = click.filter(|_| step >= 4) {
            input.events.push(egui::Event::PointerMoved(pos));
            if press {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            } else if step <= 5 {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step == 4,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            viewport.native_pixels_per_point = Some(scale);
        }
        let run = ctx.run(input, |ctx| ui(app, ctx));
        apply_textures(&mut textures, &run.textures_delta);
        output = Some(run);
    }
    let output = output.expect("at least one frame ran");
    let (width, height) = ((size.x * scale) as usize, (size.y * scale) as usize);
    let mut frame = Frame {
        width,
        height,
        pixels: vec![Color32::BLACK; width * height],
    };
    for primitive in ctx.tessellate(output.shapes, scale) {
        let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
            continue;
        };
        let Some(texture) = textures.get(&mesh.texture_id) else {
            continue;
        };
        let clip = egui::Rect::from_min_max(
            (primitive.clip_rect.min.to_vec2() * scale).to_pos2(),
            (primitive.clip_rect.max.to_vec2() * scale).to_pos2(),
        );
        for corner in mesh.indices.as_chunks::<3>().0 {
            let vertex = |i: usize| mesh.vertices[corner[i] as usize];
            fill_triangle(
                &mut frame,
                clip,
                [vertex(0), vertex(1), vertex(2)],
                texture,
                scale,
            );
        }
    }
    frame
}

/// Write an uncompressed 24-bit bitmap, so no image encoder is needed.
pub(crate) fn write_bmp(path: &Path, frame: &Frame) {
    let row = (frame.width * 3).next_multiple_of(4);
    let size = 54 + row * frame.height;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    for value in [0, 54, 40, frame.width as u32, frame.height as u32] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[1, 0, 24, 0]);
    out.extend_from_slice(&[0; 24]);
    for y in (0..frame.height).rev() {
        let start = out.len();
        for x in 0..frame.width {
            let [r, g, b, _] = frame.pixels[y * frame.width + x].to_array();
            out.extend_from_slice(&[b, g, r]);
        }
        out.resize(start + row, 0);
    }
    std::fs::write(path, out).expect("write the picture");
}

/// One drawn pixel of the last frame, in physical pixels.
///
/// Test-only: lets a widget test compare a painted fill with a palette token
/// without needing a GPU renderer.
pub(crate) fn pixel(frame: &Frame, x: usize, y: usize) -> Color32 {
    assert!(
        x < frame.width && y < frame.height,
        "pixel ({x}, {y}) is outside the {}x{} frame",
        frame.width,
        frame.height
    );
    frame.pixels[y * frame.width + x]
}

/// Every text run painted in a frame: its full text and the format of each
/// section.
///
/// Reading the shapes proves which font a widget actually painted, not only
/// which helper built its string, so a role assertion cannot pass on a widget
/// that reverted to the default face.
pub(crate) fn painted_text(output: &egui::FullOutput) -> Vec<(String, Vec<egui::TextFormat>)> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, Vec<egui::TextFormat>)>) {
        match shape {
            egui::epaint::Shape::Text(text) => out.push((
                text.galley.job.text.clone(),
                text.galley
                    .job
                    .sections
                    .iter()
                    .map(|section| section.format.clone())
                    .collect(),
            )),
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    walk(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/realworld/microsoft-excel-2019-sample.pdf")
}

fn with_document() -> PdfxiApp {
    let mut app = PdfxiApp::new();
    app.open_document(&fixture());
    app
}

fn locked() -> super::session::PasswordPrompt {
    super::session::PasswordPrompt::new(Path::new("bank statement.pdf"))
}

/// A document with `count` unread notifications, so the title-bar bell badge
/// is part of the chrome review. The store is built in memory; no file is
/// written, so repeated picture runs leave nothing behind.
fn with_unread(count: usize) -> PdfxiApp {
    let mut app = with_document();
    let mut store = super::notifications::NotificationStore::load(PathBuf::new());
    for index in 0..count {
        store.record("Document saved", &format!("report-{index}.pdf"));
    }
    app.notifications.store = Some(store);
    assert_eq!(
        app.notification_badge_count(),
        count,
        "the picture must carry exactly {count} unread"
    );
    app
}

/// A document that has been edited, so Undo and Redo both appear in the
/// command bar (BUG-074 review).
fn edited_with_unread() -> PdfxiApp {
    let mut app = with_unread(1);
    app.set_active_document_title("Edited once")
        .expect("the first edit");
    app.set_active_document_title("Edited twice")
        .expect("the second edit");
    app.undo_document().expect("undo the second edit");
    assert!(
        app.can_undo() && app.can_redo(),
        "both history buttons show"
    );
    app
}

/// Every reviewed screen: its name and the app state that shows it.
fn screens() -> Vec<(&'static str, PdfxiApp)> {
    let mut out = vec![
        ("home", PdfxiApp::new()),
        ("document", with_document()),
        // T-0513: the chrome review needs the same frame at all four sizes,
        // with one unread notification so the bell badge is visible.
        ("chrome-400", with_unread(1)),
        ("chrome-800", with_unread(1)),
        ("chrome-1280", with_unread(1)),
        ("chrome-2x", with_unread(1)),
        // Review round: an edited document adds Undo and Redo, and a 12-count
        // badge shows a two-digit value. The macOS layout is pictured too.
        ("chrome-edited-1280", edited_with_unread()),
        ("chrome-edited-2x", edited_with_unread()),
        ("chrome-unread-12", with_unread(12)),
        // BUG-115: a count over 99 must be pictured as the painted `99+`.
        ("chrome-unread-99", with_unread(100)),
    ];
    let mut macos = with_unread(1);
    macos.set_window_controls(WindowControlStyle::MacOs);
    out.push(("chrome-macos", macos));
    let mut password = with_document();
    password.password_prompt = Some(locked());
    out.push(("password", password));
    let mut password_small = with_document();
    password_small.password_prompt = Some(locked());
    out.push(("password-800", password_small));
    let mut password_400 = with_document();
    password_400.password_prompt = Some(locked());
    out.push(("password-400", password_400));
    let mut wrong = with_document();
    wrong.password_prompt = Some(super::session::PasswordPrompt {
        input: "guess".to_owned(),
        error: Some("That password did not work. Try again.".to_owned()),
        ..locked()
    });
    out.push(("password-wrong", wrong));
    for (name, command) in [
        ("find", AppCommand::OpenFind),
        ("protect", AppCommand::Protect),
        ("protect-800", AppCommand::Protect),
        ("protect-400", AppCommand::Protect),
        ("sign", AppCommand::Sign),
        ("sign-800", AppCommand::Sign),
        ("sign-400", AppCommand::Sign),
        ("request-signature", AppCommand::RequestSignature),
        ("place-signature", AppCommand::PlaceSignature),
        ("place-signature-400", AppCommand::PlaceSignature),
        ("print", AppCommand::Print),
        ("print-400", AppCommand::Print),
        ("export", AppCommand::Export),
        ("convert", AppCommand::ConvertToPdf),
        ("convert-400", AppCommand::ConvertToPdf),
        ("combine", AppCommand::CombineFiles),
        ("combine-400", AppCommand::CombineFiles),
        ("organize", AppCommand::Organize),
        ("organize-400", AppCommand::Organize),
        ("redact", AppCommand::Redact),
        ("redact-400", AppCommand::Redact),
        ("edit", AppCommand::EditDocument),
        ("edit-400", AppCommand::EditDocument),
        ("fill-sign", AppCommand::FillAndSign),
        ("fill-sign-400", AppCommand::FillAndSign),
        ("properties", AppCommand::DocumentProperties),
        ("properties-400", AppCommand::DocumentProperties),
        ("help", AppCommand::OpenHelp),
        ("help-400", AppCommand::OpenHelp),
        ("notifications", AppCommand::ToggleNotifications),
        ("notifications-400", AppCommand::ToggleNotifications),
        ("app-log-400", AppCommand::OpenAppLog),
        ("assistant", AppCommand::AiAssistant),
    ] {
        let mut app = with_document();
        app.dispatch(command, None);
        out.push((name, app));
    }
    let mut note = with_document();
    note.begin_note_draft_at(0, 40.0, 40.0);
    out.push(("add-comment-400", note));
    let mut close = with_document();
    let id = close.state.active_tab_id().expect("a tab is open");
    close.pending_close = Some(super::session::PendingClose {
        id,
        title: "report.pdf".to_owned(),
    });
    out.push(("close-prompt", close));
    let mut close_small = with_document();
    let id = close_small.state.active_tab_id().expect("a tab is open");
    close_small.pending_close = Some(super::session::PendingClose {
        id,
        title: "report.pdf".to_owned(),
    });
    out.push(("close-prompt-800", close_small));
    let mut close_400 = with_document();
    let id = close_400.state.active_tab_id().expect("a tab is open");
    close_400.pending_close = Some(super::session::PendingClose {
        id,
        title: "report.pdf".to_owned(),
    });
    out.push(("close-prompt-400", close_400));
    let mut banner = with_document();
    banner.show_open_error("PDFXI could not open \"report.pdf\".");
    out.push(("error-banner", banner));
    let mut banner_400 = with_document();
    banner_400.show_open_error("PDFXI could not open \"report.pdf\".");
    out.push(("error-banner-400", banner_400));
    for name in ["bar-1600", "bar-narrow"] {
        let mut app = with_document();
        app.tools_open = true;
        out.push((name, app));
    }
    let mut more = with_document();
    more.dispatch(AppCommand::AiAssistant, None);
    more.tools_open = true;
    out.push(("bar-more", more));
    out
}

/// Where a screen is clicked before its picture, in points.
fn click(screen: &str) -> Option<egui::Pos2> {
    // The More button of the narrowest bar.
    (screen == "bar-more").then(|| pos2(537.0, 552.0))
}

/// Window size of a screen, in points.
fn window(screen: &str) -> egui::Vec2 {
    if screen.ends_with("-800") {
        return vec2(800.0, 600.0);
    }
    if screen.ends_with("-400") {
        return vec2(800.0, 400.0);
    }
    match screen {
        // 1600x1000 physical pixels at 150%, where the bar used to be cut off.
        "bar-1600" => vec2(1067.0, 667.0),
        "bar-narrow" | "bar-more" => vec2(800.0, 600.0),
        _ => vec2(1280.0, 800.0),
    }
}

/// Physical pixels per point for a screen: 2x only for the explicit 2x review.
fn picture_scale(screen: &str) -> f32 {
    if screen.ends_with("-2x") {
        SCALE_2X
    } else {
        SCALE
    }
}

/// The four T-0515 review configurations: three window sizes at 100% and the
/// widest size at 200%.
const DESIGN_CONFIGS: [(f32, f32, f32); 4] = [
    (800.0, 400.0, 1.0),
    (800.0, 600.0, 1.0),
    (1280.0, 800.0, 1.0),
    (1280.0, 800.0, 2.0),
];

/// A PDF from the committed real-world fixtures.
fn design_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/realworld")
        .join(name)
}

/// An open document from a named fixture rather than the shared default.
fn with_named_document(name: &str) -> PdfxiApp {
    let mut app = PdfxiApp::new();
    app.open_document(&design_fixture(name));
    app
}

/// Seed recents and one star without depending on the user's real library.
fn seed_library(app: &mut PdfxiApp) {
    app.library = Library::new(None);
    for (file, title, page) in [
        ("microsoft-excel-2019-sample.pdf", "Quarterly budget", 3),
        ("powerpoint-slides.pdf", "Board deck", 1),
        ("browser-print.pdf", "Browser handout", 1),
        ("pdfxi-forms-selfmade.pdf", "Volunteer form", 2),
    ] {
        app.library.record_open(&design_fixture(file), title, page);
    }
    app.library
        .toggle_star(&design_fixture("powerpoint-slides.pdf"))
        .expect("starred");
}

/// A Home screen whose recent list is empty, even when the host has a library.
fn empty_home() -> PdfxiApp {
    let mut app = PdfxiApp::new();
    app.library = Library::new(None);
    app.library_loaded = true;
    app
}

/// Every screen and surface the second design pass reviews, with the state
/// that shows it. The existing [`screens`] list stays for the older picture
/// suites; this list adds the panels, dialogs and empty states that were never
/// pictured.
fn design_screens() -> Vec<(&'static str, PdfxiApp)> {
    let mut out = vec![("home-empty", empty_home())];
    let mut recents = empty_home();
    seed_library(&mut recents);
    out.push(("home-recents", recents));

    out.push(("pages", with_document()));

    let mut bookmarks = with_named_document("powerpoint-slides.pdf");
    bookmarks.active_rail = super::capabilities::RailItem::Pages;
    out.push(("bookmarks", bookmarks));

    let mut comments = with_document();
    comments.active_rail = super::capabilities::RailItem::Comments;
    out.push(("comments", comments));

    let mut tools = with_document();
    tools.tools_open = true;
    out.push(("tools", tools));

    let mut files = with_document();
    files.active_rail = super::capabilities::RailItem::Files;
    files.library_loaded = true;
    files.library_entries = [
        ("microsoft-excel-2019-sample.pdf", "Quarterly budget"),
        ("powerpoint-slides.pdf", "Board deck"),
        ("browser-print.pdf", "Browser handout"),
        ("pdfxi-forms-selfmade.pdf", "Volunteer form"),
    ]
    .into_iter()
    .map(|(file, title)| LibraryEntry {
        path: design_fixture(file),
        title: title.to_owned(),
        modified: None,
    })
    .collect();
    files.storage_bytes = 273_000;
    out.push(("files", files));

    let mut recent = with_document();
    recent.active_rail = super::capabilities::RailItem::Recent;
    seed_library(&mut recent);
    out.push(("recent", recent));

    let mut starred = with_document();
    starred.active_rail = super::capabilities::RailItem::Starred;
    seed_library(&mut starred);
    out.push(("starred", starred));

    for (name, command) in [
        ("protect", AppCommand::Protect),
        ("sign", AppCommand::Sign),
        ("redact", AppCommand::Redact),
        ("export", AppCommand::Export),
        ("organize", AppCommand::Organize),
        ("combine", AppCommand::CombineFiles),
        ("convert", AppCommand::ConvertToPdf),
        ("fill-sign", AppCommand::FillAndSign),
        ("properties", AppCommand::DocumentProperties),
        ("print", AppCommand::Print),
        ("find", AppCommand::OpenFind),
        ("help", AppCommand::OpenHelp),
        ("app-log", AppCommand::OpenAppLog),
        ("notifications", AppCommand::ToggleNotifications),
        ("assistant", AppCommand::AiAssistant),
    ] {
        let mut app = with_document();
        app.dispatch(command, None);
        out.push((name, app));
    }

    let mut ocr = with_document();
    ocr.dispatch(AppCommand::EditDocument, None);
    ocr.edit.open_ocr_panel_for_picture();
    out.push(("ocr", ocr));

    let mut password = with_document();
    password.password_prompt = Some(locked());
    out.push(("password", password));

    let mut unsaved = with_document();
    let id = unsaved.state.active_tab_id().expect("a tab is open");
    unsaved.pending_close = Some(super::session::PendingClose {
        id,
        title: "report.pdf".to_owned(),
    });
    out.push(("unsaved", unsaved));

    let mut changed = with_document();
    let id = changed.state.active_tab_id().expect("a tab is open");
    changed.save_conflict = Some(super::session::SaveConflict {
        id,
        // A neutral placeholder, so the picture never shows this machine's
        // checkout path.
        path: PathBuf::from(r"C:\Documents\report.pdf"),
    });
    out.push(("file-changed", changed));

    let mut banner = with_document();
    banner.show_open_error("PDFXI could not open \"report.pdf\".");
    out.push(("error-banner", banner));

    out.push(("settings", with_document()));
    out
}

/// The pointer click a design screen needs before its picture, if any.
///
/// Settings is an egui popup owned by the gear toggle in the title bar, so it
/// is opened with a real click at the gear's centre rather than a state flag.
fn design_click(screen: &str, size: egui::Vec2) -> Option<egui::Pos2> {
    if screen != "settings" {
        return None;
    }
    // Windows caption buttons are 46 points each; the content ends six points
    // before them. The right-to-left row is avatar, bell, help, theme, gear,
    // each 26 points with an 8-point gap, so the gear centre is 149 points
    // left of the content edge.
    const CAPTION: f32 = 46.0;
    const BUTTON: f32 = 26.0;
    const GAP: f32 = 8.0;
    let content_right = size.x - (3.0 * CAPTION + 6.0);
    let x = content_right - 4.0 * (BUTTON + GAP) - BUTTON / 2.0;
    Some(egui::pos2(x, 23.0))
}

/// T-0515: draw the design-review matrix. Nothing is written unless
/// `PDFXI_SHOTS` names a folder.
#[test]
fn design_review_pictures() {
    let Some(dir) = std::env::var_os("PDFXI_SHOTS")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    let only = std::env::var("PDFXI_SHOTS_ONLY").unwrap_or_default();
    let wanted = |screen: &str| only.is_empty() || only.split(',').any(|name| name == screen);
    std::fs::create_dir_all(&dir).expect("picture folder");
    for (theme, theme_name) in [
        (ThemePreference::Dark, "dark"),
        (ThemePreference::Light, "light"),
    ] {
        for (width, height, scale) in DESIGN_CONFIGS {
            let size = egui::vec2(width, height);
            // Build every screen again for each configuration. A reused app
            // keeps one-shot state (the Export reveal, scroll offsets) from the
            // previous context, which made a later picture show a card that the
            // user would never see after invoking it in that window.
            for (screen, mut app) in design_screens() {
                if !wanted(screen) {
                    continue;
                }
                app.set_theme_for_picture(theme);
                let frame = draw_with_scale(
                    &mut app,
                    size,
                    design_click(screen, size),
                    scale,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                write_bmp(
                    &dir.join(format!(
                        "{theme_name}-{screen}-{width:.0}x{height:.0}-{scale:.0}x.bmp"
                    )),
                    &frame,
                );
            }
            if wanted("diagnose") {
                let mut app = with_document();
                app.show_open_error("PDFXI could not open \"report.pdf\".");
                app.set_theme_for_picture(theme);
                let opened = std::cell::Cell::new(false);
                let frame = draw_with_scale(&mut app, size, None, scale, &mut |app, ctx| {
                    if !opened.replace(true) {
                        app.diagnose_open_from_banner(ctx);
                    }
                    app.frame_ui(ctx);
                });
                write_bmp(
                    &dir.join(format!(
                        "{theme_name}-diagnose-{width:.0}x{height:.0}-{scale:.0}x.bmp"
                    )),
                    &frame,
                );
            }
        }
    }
}

/// D-03 layout review: the real shell frame at the DESIGN.md 8.2 reference
/// sizes (as logical points at 150%), the Narrow sample and the Compact
/// degradation size, in both themes, for Home, an open document with the pages
/// drawer and an open document with both drawers.
#[test]
fn layout_review_pictures() {
    let Some(dir) = std::env::var_os("PDFXI_SHOTS")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("picture folder");
    // 1920x1200, 1536x1152, 1200x768 and 800x400 physical at 150%.
    const LAYOUT_CONFIGS: [(f32, f32); 4] = [
        (1280.0, 800.0),
        (1024.0, 768.0),
        (800.0, 512.0),
        (533.0, 267.0),
    ];
    for (theme, theme_name) in [
        (ThemePreference::Dark, "dark"),
        (ThemePreference::Light, "light"),
    ] {
        for (width, height) in LAYOUT_CONFIGS {
            let mut tools = with_document();
            tools.tools_open = true;
            let states = [
                ("home", empty_home()),
                ("pages", with_document()),
                ("tools", tools),
            ];
            for (screen, mut app) in states {
                app.set_theme_for_picture(theme);
                let frame = draw_with_scale(
                    &mut app,
                    egui::vec2(width, height),
                    None,
                    SCALE,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                write_bmp(
                    &dir.join(format!("{theme_name}-{screen}-{width:.0}x{height:.0}.bmp")),
                    &frame,
                );
            }
        }
    }
}

/// D-01 follow-up typography review: the mono data counts (storage, bookmarks)
/// and the inline emphasis (notification titles) at the reference widths in
/// both themes.
#[test]
fn typography_followup_pictures() {
    let Some(dir) = std::env::var_os("PDFXI_SHOTS")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("picture folder");
    for (theme, theme_name) in [
        (ThemePreference::Dark, "dark"),
        (ThemePreference::Light, "light"),
    ] {
        for (width, height) in [(1280.0_f32, 800.0_f32), (800.0, 512.0)] {
            let mut pages = with_named_document("powerpoint-slides.pdf");
            pages.active_rail = super::capabilities::RailItem::Pages;
            pages.storage_bytes = 273_000;
            pages.set_theme_for_picture(theme);
            let frame = draw_with_scale(
                &mut pages,
                egui::vec2(width, height),
                None,
                SCALE,
                &mut |app, ctx| app.frame_ui(ctx),
            );
            write_bmp(
                &dir.join(format!(
                    "{theme_name}-typography-pages-{width:.0}x{height:.0}.bmp"
                )),
                &frame,
            );

            let mut notifications = with_unread(2);
            notifications.dispatch(AppCommand::ToggleNotifications, None);
            notifications.set_theme_for_picture(theme);
            let frame = draw_with_scale(
                &mut notifications,
                egui::vec2(width, height),
                None,
                SCALE,
                &mut |app, ctx| app.frame_ui(ctx),
            );
            write_bmp(
                &dir.join(format!(
                    "{theme_name}-typography-notifications-{width:.0}x{height:.0}.bmp"
                )),
                &frame,
            );
        }
    }
}

/// D-04 interaction review: the observed surfaces (Home hint, Settings radio
/// rows, the Save prompt, an error dialog, the banner and the drawers) at the
/// DESIGN.md 8.2 reference sizes in both themes, plus a component state sheet
/// with hover, pressed, focused, selected and disabled states.
#[test]
fn interaction_review_pictures() {
    use crate::design::ThemeMode;

    let Some(dir) = std::env::var_os("PDFXI_SHOTS")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("picture folder");
    // An optional comma-separated filter, so one surface can be recaptured
    // without paying for the whole matrix. Empty means everything.
    let only = std::env::var("PDFXI_SHOTS_ONLY").unwrap_or_default();
    let wanted = |name: &str| only.is_empty() || only.split(',').any(|wanted| wanted == name);
    // 1920x1200 and 1200x768 physical at 150%.
    const CONFIGS: [(f32, f32); 2] = [(1280.0, 800.0), (800.0, 512.0)];
    const WANTED: [&str; 7] = [
        "home-empty",
        "settings",
        "unsaved",
        "file-changed",
        "error-banner",
        "pages",
        "tools",
    ];

    for (theme, theme_name) in [
        (ThemePreference::Dark, "dark"),
        (ThemePreference::Light, "light"),
    ] {
        for (width, height) in CONFIGS {
            let size = egui::vec2(width, height);
            for (screen, mut app) in design_screens() {
                if !WANTED.contains(&screen) || !wanted(screen) {
                    continue;
                }
                app.set_theme_for_picture(theme);
                let frame = draw_with_scale(
                    &mut app,
                    size,
                    design_click(screen, size),
                    SCALE,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                write_bmp(
                    &dir.join(format!("{theme_name}-{screen}-{width:.0}x{height:.0}.bmp")),
                    &frame,
                );
            }
        }

        // A focused title tab, so the inside ring is visible in a full frame.
        if wanted("tab-focus") {
            let mut app = with_document();
            app.set_theme_for_picture(theme);
            let tab = app.state.active_tab_id().expect("a tab is open");
            let frame = draw_with_scale(
                &mut app,
                egui::vec2(1280.0, 800.0),
                None,
                SCALE,
                &mut |app, ctx| {
                    // Keep requesting: the tab strip can move focus on the
                    // frames before it is laid out.
                    ctx.memory_mut(|memory| {
                        memory.request_focus(egui::Id::new(("title-tab", tab)));
                    });
                    app.frame_ui(ctx);
                },
            );
            write_bmp(
                &dir.join(format!("{theme_name}-tab-focus-1280x800.bmp")),
                &frame,
            );
        }

        let mode = if theme == ThemePreference::Dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };

        // One sheet capture. Hover/press need the pointer over the "Hover me"
        // button; press needs enough frames after the first pointer-down frame
        // for the m-fast transition to settle and be painted.
        fn sheet_frame(
            mode: ThemeMode,
            reduced: bool,
            over_button: bool,
            press: bool,
            frames: usize,
        ) -> Frame {
            let palette = crate::design::Palette::for_mode(mode);
            let target: std::rc::Rc<std::cell::Cell<Option<egui::Rect>>> =
                std::rc::Rc::new(std::cell::Cell::new(None));
            let draw_target = std::rc::Rc::clone(&target);
            let mut scene = move |_app: &mut PdfxiApp, ctx: &egui::Context| {
                crate::design::apply(ctx, mode);
                crate::design::motion::set_reduced(ctx, reduced);
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(palette.panel))
                    .show(ctx, |ui| {
                        super::widgets::tests::state_sheet(ui, palette, &draw_target);
                    });
            };
            let size = egui::vec2(560.0, 480.0);
            let _ = draw_with_scale_frames(&mut PdfxiApp::new(), size, None, SCALE, 1, &mut scene);
            let pointer = over_button.then(|| target.get().expect("hover target").center());
            draw_with_scale_frames_pressed(
                &mut PdfxiApp::new(),
                size,
                pointer,
                SCALE,
                frames,
                press,
                &mut scene,
            )
        }

        for (name, frame) in [
            ("states-hover", sheet_frame(mode, false, true, false, 8)),
            // Seven frames: two follow the first pointer-down frame, so the
            // pressed fill is painted, not the idle one.
            ("states-pressed", sheet_frame(mode, false, true, true, 7)),
            // Reduced motion: the busy indicator is the static Working… label.
            ("states-reduced", sheet_frame(mode, true, false, false, 3)),
        ] {
            if !wanted("states") && !wanted(name) {
                continue;
            }
            write_bmp(&dir.join(format!("{theme_name}-{name}.bmp")), &frame);
        }
    }
}

/// D-05 component review: explicit sheets for the shared component language
/// (buttons, tool rows, pills, menu, status line, inputs, card, banner) at
/// Standard 1280x800 and Minimum 800x512 in both themes, plus a full frame
/// with a modified document tab.
/// Drawer pictures for the BUG-187 and BUG-188 visual review.
#[test]
fn drawer_pictures() {
    let Some(folder) = std::env::var_os("PDFXI_DRAWER_SHOTS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&folder).expect("pictures");
    for (theme, label) in [
        (ThemePreference::Light, "light"),
        (ThemePreference::Dark, "dark"),
    ] {
        for width in [1200, 640] {
            for state in ["open", "question"] {
                let mut app = with_document();
                app.set_theme_for_picture(theme);
                app.active_rail = crate::ui::RailItem::Pages;
                if state == "question" {
                    app.password_prompt = Some(locked());
                }
                let frame = draw_with_scale(
                    &mut app,
                    vec2(width as f32, 760.0),
                    None,
                    1.0,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                write_bmp(&folder.join(format!("{label}-{width}-{state}.bmp")), &frame);
            }
        }
    }
}

#[test]
fn component_review_pictures() {
    use crate::design::{ThemeMode, apply};

    let Some(dir) = std::env::var_os("PDFXI_SHOTS")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("picture folder");
    // 1920x1200 and 1200x768 physical at 150%.
    const CONFIGS: [(f32, f32); 2] = [(1280.0, 800.0), (800.0, 512.0)];

    for (theme, theme_name) in [
        (ThemePreference::Dark, "dark"),
        (ThemePreference::Light, "light"),
    ] {
        let mode = if theme == ThemePreference::Dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        for (width, height) in CONFIGS {
            for (sheet_name, sheet) in [
                (
                    "components-a",
                    component_sheet_a as fn(&mut egui::Ui, crate::design::Palette),
                ),
                ("components-b", component_sheet_b),
            ] {
                let mut scene = |_app: &mut PdfxiApp, ctx: &egui::Context| {
                    apply(ctx, mode);
                    let palette = crate::design::Palette::for_mode(mode);
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(palette.panel))
                        .show(ctx, |ui| {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                sheet(ui, palette);
                            });
                        });
                };
                let frame = draw_with_scale_frames(
                    &mut PdfxiApp::new(),
                    egui::vec2(width, height),
                    None,
                    SCALE,
                    3,
                    &mut scene,
                );
                write_bmp(
                    &dir.join(format!(
                        "{theme_name}-{sheet_name}-{width:.0}x{height:.0}.bmp"
                    )),
                    &frame,
                );
            }
        }

        // Two tabs, the active one modified: the dot, the active rule and the
        // always-shown close x in one real frame.
        let mut app = with_document();
        let second = app.state.open_tab("notes.pdf");
        app.state
            .tab_mut(second)
            .expect("the second tab")
            .set_dirty(true);
        app.set_theme_for_picture(theme);
        let frame = draw_with_scale(
            &mut app,
            egui::vec2(1280.0, 800.0),
            None,
            SCALE,
            &mut |app, ctx| app.frame_ui(ctx),
        );
        write_bmp(
            &dir.join(format!("{theme_name}-tabs-modified-1280x800.bmp")),
            &frame,
        );
    }
}

/// Sheet A of the component review: buttons, tool rows, pills, menu and the
/// status line.
fn component_sheet_a(ui: &mut egui::Ui, palette: crate::design::Palette) {
    use super::widgets::{
        shell_button, shell_compact_button, shell_icon_button, shell_menu_item, shell_tool_row,
    };
    use crate::design::typography::TypeRole;
    use crate::design::{Icon, components};

    ui.label(TypeRole::Heading.rich_in(ui, "Buttons"));
    ui.horizontal_wrapped(|ui| {
        let _ = shell_button(ui, palette, "Save", ButtonKind::Main);
        let _ = shell_button(ui, palette, "Cancel", ButtonKind::Normal);
        let _ = shell_button(ui, palette, "Delete", ButtonKind::Danger);
    });
    ui.horizontal_wrapped(|ui| {
        let _ = shell_compact_button(ui, palette, "Compact", ButtonKind::Main);
        let _ = shell_compact_button(ui, palette, "Compact", ButtonKind::Normal);
        let _ = shell_icon_button(ui, palette, Icon::Search, 28.0, "Search");
    });
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(false, |ui| {
            let _ = shell_button(ui, palette, "Disabled", ButtonKind::Main);
            let _ = shell_button(ui, palette, "Disabled", ButtonKind::Normal);
        });
    });
    ui.add_space(8.0);

    ui.label(TypeRole::Heading.rich_in(ui, "Tool rows"));
    let _ = shell_tool_row(ui, palette, Icon::Pages, "Pages", false);
    let _ = shell_tool_row(ui, palette, Icon::Tools, "Tools", true);
    ui.add_space(8.0);

    ui.label(TypeRole::Heading.rich_in(ui, "Pills and badges"));
    ui.horizontal_wrapped(|ui| {
        let slot = |ui: &mut egui::Ui| {
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(72.0, components::PILL_HEIGHT),
                egui::Sense::hover(),
            );
            rect
        };
        for (label, kind) in [
            ("Status", components::BadgeKind::Neutral),
            ("12", components::BadgeKind::Accent),
            ("3", components::BadgeKind::Danger),
        ] {
            let rect = slot(ui);
            let _ = components::paint_pill(ui, rect, label, kind, &palette);
        }
        let (badge_slot, _) = ui.allocate_exact_size(
            egui::vec2(24.0, components::BADGE_HEIGHT),
            egui::Sense::hover(),
        );
        let _ = components::paint_badge(ui, badge_slot.right_top(), "2", &palette);
    });
    ui.add_space(8.0);

    // Side by side so the sheet still fits 800x512.
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(300.0);
            ui.label(TypeRole::Heading.rich_in(ui, "Menu"));
            let _ = shell_menu_item(ui, palette, "Menu row", false);
            let _ = shell_menu_item(ui, palette, "Selected row", true);
            ui.add_enabled_ui(false, |ui| {
                let _ = shell_menu_item(ui, palette, "Disabled row", false);
            });
        });
        ui.vertical(|ui| {
            ui.label(TypeRole::Heading.rich_in(ui, "Status line"));
            let (rect, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::hover());
            ui.painter().text(
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                "Saved report.pdf",
                TypeRole::Body.font_id_in(ui),
                palette.text_muted,
            );
            let (rect, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::hover());
            ui.painter().text(
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                "Error: the document could not be saved",
                TypeRole::Body.font_id_in(ui),
                palette.danger,
            );
        });
    });
}

/// Sheet B of the component review: inputs, a card and the error banner.
fn component_sheet_b(ui: &mut egui::Ui, palette: crate::design::Palette) {
    use super::widgets::{ChoiceMark, shell_button, shell_checkbox, shell_choice_row, text_box};
    use crate::design::typography::TypeRole;
    use crate::design::{ButtonKind, radii};

    ui.label(TypeRole::Heading.rich_in(ui, "Inputs"));
    // Two columns keep the sheet inside 800x512.
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            let mut name = "cedar-basin-survey.pdf".to_owned();
            ui.label(TypeRole::Label.rich_in(ui, "File name"));
            let _ = ui.add(text_box(&mut name).desired_width(260.0));
            let mut empty = String::new();
            let _ = ui.add(
                text_box(&mut empty)
                    .hint_text("Search the log")
                    .desired_width(260.0),
            );
            let mut bad = "wrong".to_owned();
            ui.scope(|ui| {
                ui.visuals_mut().widgets.inactive.bg_stroke =
                    egui::Stroke::new(1.0_f32, palette.danger);
                ui.visuals_mut().widgets.hovered.bg_stroke =
                    egui::Stroke::new(1.0_f32, palette.danger);
                let _ = ui.add(
                    text_box(&mut bad)
                        .text_color(palette.danger)
                        .desired_width(260.0),
                );
                ui.colored_label(palette.danger, "That password is not right.");
            });
        });
        ui.vertical(|ui| {
            egui::ComboBox::from_id_salt("component-sheet-combo")
                .selected_text("Single page")
                .show_ui(ui, |ui| {
                    let _ = super::widgets::shell_menu_item(ui, palette, "Single page", true);
                    let _ = super::widgets::shell_menu_item(ui, palette, "Two pages", false);
                });
            let _ = shell_checkbox(ui, palette, true, "Inline choice");
            let _ = shell_choice_row(ui, palette, ChoiceMark::Radio, true, "Light theme");
            let _ = shell_choice_row(ui, palette, ChoiceMark::Radio, false, "Dark theme");
        });
    });
    ui.add_space(8.0);

    ui.label(TypeRole::Heading.rich_in(ui, "Card"));
    crate::design::components::card_frame(&palette).show(ui, |ui| {
        ui.set_width(320.0);
        ui.label(TypeRole::Heading.rich_in(ui, "Card title"));
        ui.label("Body copy explains the choice in one sentence.");
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let _ = shell_button(ui, palette, "Save", ButtonKind::Main);
                let _ = shell_button(ui, palette, "Cancel", ButtonKind::Normal);
            });
        });
    });
    ui.add_space(8.0);

    // The shipped banner structure (error_banner.rs): full-width soft accent
    // surface, 2 pt danger left rule, danger message and four 32 pt actions
    // right-aligned.
    ui.label(TypeRole::Heading.rich_in(ui, "Error banner"));
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 89.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, radii::corner(radii::R2), palette.accent_soft);
    ui.painter().rect_filled(
        egui::Rect::from_min_size(rect.min, egui::vec2(2.0, rect.height())),
        0.0,
        palette.danger,
    );
    ui.painter().text(
        rect.left_top() + egui::vec2(12.0, 12.0),
        egui::Align2::LEFT_TOP,
        "PDFXI could not open \"report.pdf\".",
        TypeRole::Body.font_id_in(ui),
        palette.danger,
    );
    let actions = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 12.0, rect.bottom() - 40.0),
        egui::pos2(rect.right() - 12.0, rect.bottom() - 8.0),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let _ = shell_button(&mut row, palette, "Dismiss", ButtonKind::Normal);
    let _ = shell_button(&mut row, palette, "Copy", ButtonKind::Normal);
    let _ = shell_button(&mut row, palette, "Details", ButtonKind::Normal);
    let _ = shell_button(&mut row, palette, "Diagnose", ButtonKind::Normal);
}

/// The Diagnose preview opens from the error banner, which needs a live
/// `egui::Context`, so it is drawn here rather than from [`screens`].
#[test]
fn diagnose_review_picture() {
    let Some(dir) = std::env::var_os("PDFXI_SHOTS")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("picture folder");
    for (theme, name) in [
        (ThemePreference::Dark, "dark"),
        (ThemePreference::Light, "light"),
    ] {
        let mut app = with_document();
        app.show_open_error("PDFXI could not open \"report.pdf\".");
        app.set_theme_for_picture(theme);
        let opened = std::cell::Cell::new(false);
        let frame = draw_with(&mut app, window("diagnose-400"), None, &mut |app, ctx| {
            if !opened.replace(true) {
                app.diagnose_open_from_banner(ctx);
            }
            app.frame_ui(ctx);
        });
        write_bmp(&dir.join(format!("{name}-diagnose-400.bmp")), &frame);
    }
}

#[test]
fn review_pictures() {
    let Some(dir) = std::env::var_os("PDFXI_SHOTS")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    let only = std::env::var("PDFXI_SHOTS_ONLY").unwrap_or_default();
    std::fs::create_dir_all(&dir).expect("picture folder");
    for (theme, name) in [
        (ThemePreference::Dark, "dark"),
        (ThemePreference::Light, "light"),
    ] {
        for (screen, mut app) in screens() {
            if !only.is_empty() && !only.split(',').any(|wanted| wanted == screen) {
                continue;
            }
            app.set_theme_for_picture(theme);
            let frame = draw_with_scale(
                &mut app,
                window(screen),
                click(screen),
                picture_scale(screen),
                &mut |app, ctx| app.frame_ui(ctx),
            );
            write_bmp(&dir.join(format!("{name}-{screen}.bmp")), &frame);
        }
    }
}

/// The painted pixel at a point in a software frame.
fn frame_pixel(frame: &Frame, x: f32, y: f32) -> egui::Color32 {
    let x = x.round().clamp(0.0, (frame.width - 1) as f32) as usize;
    let y = y.round().clamp(0.0, (frame.height - 1) as f32) as usize;
    frame.pixels[y * frame.width + x]
}

/// Composite a premultiplied `fg` over an opaque `bg`, matching the software
/// rasterizer's blend.
fn composite_over(fg: egui::Color32, bg: egui::Color32) -> egui::Color32 {
    let alpha = f32::from(fg.a()) / 255.0;
    let channel = |front: u8, back: u8| {
        (f32::from(front) + f32::from(back) * (1.0 - alpha))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    egui::Color32::from_rgb(
        channel(fg.r(), bg.r()),
        channel(fg.g(), bg.g()),
        channel(fg.b(), bg.b()),
    )
}

/// One expected button on a reviewed card: its painted label and its kind.
type ButtonExpectation = (&'static str, ButtonKind);

/// A reviewed card: screen name, app state and the buttons it must paint.
type ButtonCase = (&'static str, PdfxiApp, Vec<ButtonExpectation>);

/// T-0515: the primary and danger actions on every reviewed card paint the
/// kind their call site passes. The test reads the kind recorded by the real
/// `shell_button` call and samples the rendered frame, so a screen cannot show
/// one kind while claiming another.
#[test]
fn primary_and_danger_actions_paint_their_kind() {
    use crate::design::{Palette, ThemeMode};
    use crate::ui::shell::widgets::{painted_buttons, reset_painted_buttons};

    let cases = || -> Vec<ButtonCase> {
        let mut cases = Vec::new();

        let mut protect = with_document();
        protect.dispatch(AppCommand::Protect, None);
        protect.protect.decrypted_path = Some(PathBuf::from(r"C:\Documents\decrypted.pdf"));
        // A decrypted copy exists in this state, so the card paints both
        // normal actions next to the primary and danger pair.
        cases.push((
            "protect",
            protect,
            vec![
                ("Protect and save as...", ButtonKind::Main),
                ("Remove protection...", ButtonKind::Danger),
                ("Cancel", ButtonKind::Normal),
                ("Open decrypted copy", ButtonKind::Normal),
            ],
        ));

        let mut sign = with_document();
        sign.dispatch(AppCommand::Sign, None);
        sign.signing.pfx_path = Some(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../pdfxi-security/tests/fixtures/pfx/leaf-aes256.pfx"),
        );
        sign.signing.password = "pdfxi-test-pfx".to_owned();
        sign.load_signing_identity();
        cases.push((
            "sign",
            sign,
            vec![
                ("Sign", ButtonKind::Main),
                ("Load identity", ButtonKind::Normal),
                ("Certificate identity help", ButtonKind::Normal),
                ("Close", ButtonKind::Normal),
            ],
        ));

        let mut place = with_document();
        place.dispatch(AppCommand::PlaceSignature, None);
        place.signature_place.typed = "Ada Lovelace".to_owned();
        cases.push((
            "place-signature",
            place,
            vec![
                ("Place typed signature", ButtonKind::Main),
                ("Signature placement help", ButtonKind::Normal),
            ],
        ));

        let mut changed = with_document();
        let id = changed.state.active_tab_id().expect("a tab is open");
        changed.save_conflict = Some(super::session::SaveConflict {
            id,
            path: PathBuf::from(r"C:\Documents\report.pdf"),
        });
        cases.push((
            "file-changed",
            changed,
            vec![
                ("Save As...", ButtonKind::Main),
                ("Overwrite", ButtonKind::Danger),
                ("Cancel", ButtonKind::Normal),
            ],
        ));

        let mut unsaved = with_document();
        let id = unsaved.state.active_tab_id().expect("a tab is open");
        unsaved.pending_close = Some(super::session::PendingClose {
            id,
            title: "report.pdf".to_owned(),
        });
        cases.push((
            "unsaved",
            unsaved,
            vec![
                ("Save", ButtonKind::Main),
                ("Discard", ButtonKind::Danger),
                ("Cancel", ButtonKind::Normal),
            ],
        ));

        let mut password = with_document();
        password.password_prompt = Some(locked());
        cases.push(("password", password, vec![("Open", ButtonKind::Main)]));

        let mut app_log = with_document();
        app_log.dispatch(AppCommand::OpenAppLog, None);
        cases.push((
            "app-log",
            app_log,
            vec![
                ("Clear", ButtonKind::Danger),
                ("Open folder", ButtonKind::Normal),
                ("Refresh", ButtonKind::Normal),
                ("Copy", ButtonKind::Normal),
                ("Close", ButtonKind::Normal),
            ],
        ));

        let mut confirm = with_document();
        confirm.dispatch(AppCommand::OpenAppLog, None);
        confirm.app_log_ui.clear_pending = true;
        cases.push((
            "app-log-confirm",
            confirm,
            vec![
                ("Clear the log", ButtonKind::Danger),
                ("Keep the log", ButtonKind::Normal),
            ],
        ));

        let mut export = with_document();
        export.dispatch(AppCommand::Export, None);
        cases.push(("export", export, vec![("Export", ButtonKind::Main)]));

        let mut assistant = with_document();
        assistant.dispatch(AppCommand::AiAssistant, None);
        assistant.assistant.disconnect();
        assistant
            .assistant
            .set_pair_inputs("http://127.0.0.1:1".to_owned(), "code".to_owned());
        // Show the full Connect screen without a live service: Disconnect only
        // exists in the Connected state and is named as unsampled in the
        // evidence. Pair and check is reachable from the disconnected screen.
        cases.push((
            "assistant",
            assistant,
            vec![
                ("Connect to OpenCode", ButtonKind::Main),
                ("Pair and check", ButtonKind::Normal),
            ],
        ));

        cases
    };

    let mut cases = cases();
    // The kind is theme-independent; the dark-theme fills are covered by
    // `button_styles_have_distinct_fills` and the contrast tests. Sampling one
    // theme keeps this rendered test affordable in the fast suite.
    for (theme, mode) in [(ThemePreference::Light, ThemeMode::Light)] {
        let palette = Palette::for_mode(mode);
        for (screen, app, expected) in cases.iter_mut() {
            app.set_theme_for_picture(theme);
            reset_painted_buttons();
            let frame = draw_with_scale_frames(
                app,
                // Tall enough that every card's action row is painted, not
                // clipped under a pinned footer; the kind is what this test
                // checks, not the short-window layout (covered elsewhere).
                // The Sign card's request section sits below this fast
                // viewport, so its two normal buttons are named as unsampled
                // in the evidence instead of making this test render a 1600pt
                // frame (measured 78 s).
                egui::vec2(1280.0, 1000.0),
                None,
                1.0,
                2,
                &mut |app, ctx| app.frame_ui(ctx),
            );
            let painted = painted_buttons();
            for &(label, kind) in expected.iter() {
                let entry = painted
                    .iter()
                    .rev()
                    .find(|painted| painted.label == label)
                    .unwrap_or_else(|| {
                        panic!(
                            "{screen} ({mode:?}): {label} was not painted; labels were {:?}",
                            painted
                                .iter()
                                .map(|entry| entry.label.as_str())
                                .collect::<Vec<_>>()
                        )
                    });
                assert_eq!(
                    entry.kind, kind,
                    "{screen} ({mode:?}): {label} was built as {:?}",
                    entry.kind
                );
                let style = palette.button_style(kind);
                let expected_fill = if !entry.enabled {
                    style.disabled.fill
                } else if entry.focused {
                    // `Style::style` chooses the active (pressed) visuals for a
                    // focused widget, so a modal's auto-focused action paints
                    // the pressed fill even without a pointer.
                    style.pressed.fill
                } else if entry.hovered {
                    style.hovered.fill
                } else {
                    style.idle.fill
                };
                let sampled = frame_pixel(&frame, entry.rect.center().x, entry.rect.top() + 4.0);
                // The action row's background, sampled clear of the button, so
                // a focused (pressed) fill's alpha can be composited exactly.
                let background =
                    frame_pixel(&frame, entry.rect.left() - 6.0, entry.rect.center().y);
                let expected = composite_over(expected_fill, background);
                assert_eq!(
                    sampled, expected,
                    "{screen} ({mode:?}): {label} painted {sampled:?}, not the {kind:?} fill \
                     {expected_fill:?} over {background:?} ({expected:?})"
                );
            }
        }
    }
}
