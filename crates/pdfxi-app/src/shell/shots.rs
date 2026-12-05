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

use crate::settings::ThemePreference;
use crate::ui::{AppCommand, PdfxiApp};

/// Physical pixels per UI point, matching the 150% desktop in the review.
const SCALE: f32 = 1.5;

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
) {
    let p: Vec<egui::Pos2> = v.iter().map(|vertex| vertex.pos * SCALE).collect();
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

/// Run the real frame until it settles and draw it.
fn draw(app: &mut PdfxiApp, size: egui::Vec2, click: Option<egui::Pos2>) -> Frame {
    draw_with(app, size, click, &mut |app, ctx| app.frame_ui(ctx))
}

/// Draw whatever `ui` paints, with the same settling loop as [`draw`].
///
/// Used by the error-banner evidence pictures to draw just that panel (and by
/// the default full frame above). The body never opens a window.
pub(crate) fn draw_with(
    app: &mut PdfxiApp,
    size: egui::Vec2,
    click: Option<egui::Pos2>,
    ui: &mut dyn FnMut(&mut PdfxiApp, &egui::Context),
) -> Frame {
    let ctx = egui::Context::default();
    let mut textures = HashMap::new();
    let mut output = None;
    for step in 0..8 {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
            time: Some(f64::from(step) * 0.5),
            focused: true,
            ..Default::default()
        };
        if let Some(pos) = click.filter(|_| step == 4 || step == 5) {
            input.events = vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step == 4,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
        }
        if let Some(viewport) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            viewport.native_pixels_per_point = Some(SCALE);
        }
        let run = ctx.run(input, |ctx| ui(app, ctx));
        apply_textures(&mut textures, &run.textures_delta);
        output = Some(run);
    }
    let output = output.expect("at least one frame ran");
    let (width, height) = ((size.x * SCALE) as usize, (size.y * SCALE) as usize);
    let mut frame = Frame {
        width,
        height,
        pixels: vec![Color32::BLACK; width * height],
    };
    for primitive in ctx.tessellate(output.shapes, SCALE) {
        let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
            continue;
        };
        let Some(texture) = textures.get(&mesh.texture_id) else {
            continue;
        };
        let clip = egui::Rect::from_min_max(
            (primitive.clip_rect.min.to_vec2() * SCALE).to_pos2(),
            (primitive.clip_rect.max.to_vec2() * SCALE).to_pos2(),
        );
        for corner in mesh.indices.as_chunks::<3>().0 {
            let vertex = |i: usize| mesh.vertices[corner[i] as usize];
            fill_triangle(&mut frame, clip, [vertex(0), vertex(1), vertex(2)], texture);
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

/// Every reviewed screen: its name and the app state that shows it.
fn screens() -> Vec<(&'static str, PdfxiApp)> {
    let mut out = vec![("home", PdfxiApp::new()), ("document", with_document())];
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
            let frame = draw(&mut app, window(screen), click(screen));
            write_bmp(&dir.join(format!("{name}-{screen}.bmp")), &frame);
        }
    }
}
