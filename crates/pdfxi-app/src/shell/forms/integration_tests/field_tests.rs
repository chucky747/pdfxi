//! BUG-167, BUG-168, BUG-171, BUG-172, BUG-181, BUG-182 and BUG-183.

use super::*;
use egui_kittest::kittest::{NodeT, Queryable};

type Harness<'a> = egui_kittest::Harness<'a, PdfxiApp>;

/// A form with `pages` as extra page entries and `fields` as raw objects.
///
/// Page `n` is object `3 + n`; the fields follow the pages. `annots` lists, for
/// each page, the numbers of its widgets counted from the first field object.
fn open_form(
    label: &str,
    pages: &[(&str, &[usize])],
    fields: &[usize],
    raw: &[String],
) -> PdfxiApp {
    let first = 3 + pages.len();
    let list = |numbers: &[usize]| {
        let refs: Vec<String> = numbers
            .iter()
            .map(|n| format!("{} 0 R", first + n))
            .collect();
        refs.join(" ")
    };
    let kids: Vec<String> = (0..pages.len()).map(|n| format!("{} 0 R", 3 + n)).collect();
    let mut objects = vec![
        format!(
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{}] /DA (/Helv 10 Tf 0 g) >> >>",
            list(fields)
        ),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        ),
    ];
    for (entries, annots) in pages {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R {entries} /Resources << >> /Annots [{}] >>",
            list(annots)
        ));
    }
    objects.extend(raw.iter().cloned());
    let path = TempPath::new(label, "pdf");
    write_pdf(path.path(), &objects);
    reopen_at(path.path())
}

fn reopen_at(path: &std::path::Path) -> PdfxiApp {
    let mut app = PdfxiApp::new();
    let outcome = app.open_document(path);
    assert!(matches!(outcome, crate::OpenOutcome::Opened { .. }));
    app.theme = crate::design::ThemeMode::Light;
    app
}

const PAGE: &str = "/MediaBox [0 0 200 200]";

fn widget(kind: &str, name: &str, rect: &str, more: &str) -> String {
    format!(
        "<< /Type /Annot /Subtype /Widget /FT /{kind} /T ({name}) /Rect [{rect}] /F 4 /P 3 0 R {more} >>"
    )
}

/// A multi-select list tall enough for its four options.
fn list_app() -> PdfxiApp {
    let list = widget(
        "Ch",
        "list",
        "20 100 140 160",
        "/Ff 2097152 /Opt [(alpha) (beta) (gamma) (delta)] \
         /V [(beta) (gamma)] /I [1 2] /DV [(alpha) (delta)]",
    );
    let combo = widget(
        "Ch",
        "combo",
        "20 60 140 80",
        "/Ff 131072 /Opt [(one) (two)] /V (one)",
    );
    open_form("list", &[(PAGE, &[0, 1])], &[0, 1], &[list, combo])
}

fn choices(app: &PdfxiApp, name: &str) -> Vec<String> {
    let model = app.forms.model.as_ref().expect("model");
    let field = model.field(name).expect("field");
    field.value.as_choices().unwrap_or(&[]).to_vec()
}

/// The values in the saved and reopened file.
fn saved_choices(app: &mut PdfxiApp, name: &str) -> Vec<String> {
    let path = TempPath::new("saved", "pdf");
    app.save_active_as(path.path()).expect("save");
    choices(&reopen_at(path.path()), name)
}

fn revisions(app: &PdfxiApp) -> usize {
    let id = app.state().active_tab_id().expect("tab");
    app.sessions[&id].revision_count()
}

/// Which of the first four list lines the saved page marks as selected.
fn marked_lines(app: &PdfxiApp) -> Vec<bool> {
    let page = render_saved_page(app, 4.0);
    (0..4)
        .map(|line| {
            // Near the right end of each 12 pt line, clear of the words.
            let (x, y) = (130.0, 200.0 - 160.0 + 3.0 + 6.0 + 12.0 * line as f32);
            let at = ((y * 4.0) as usize * page.width() as usize + (x * 4.0) as usize) * 4;
            page.pixels()[at] < 235
        })
        .collect()
}

#[test]
fn a_list_keeps_every_selected_option() {
    let mut app = list_app();
    for (option, expected) in [
        ("delta", vec!["beta", "gamma", "delta"]),
        ("beta", vec!["gamma", "delta"]),
        ("alpha", vec!["alpha", "gamma", "delta"]),
    ] {
        app.dispatch(
            AppCommand::ToggleFormChoice {
                name: "list".to_owned(),
                option: option.to_owned(),
            },
            None,
        );
        assert_eq!(choices(&app, "list"), expected, "{}", app.status());
        assert_eq!(saved_choices(&mut app, "list"), expected);
    }
    assert_eq!(marked_lines(&app), [true, false, true, true]);

    app.reset_form_fields();
    assert_eq!(choices(&app, "list"), ["alpha", "delta"]);
    assert_eq!(saved_choices(&mut app, "list"), ["alpha", "delta"]);
    assert_eq!(marked_lines(&app), [true, false, false, true]);

    // The value a screen reader reads back is accepted as a whole.
    app.set_form_choice("list", Some("beta, gamma"));
    assert_eq!(choices(&app, "list"), ["beta", "gamma"]);
    app.set_form_choice("list", None);
    assert_eq!(saved_choices(&mut app, "list"), Vec::<String>::new());
    assert_eq!(marked_lines(&app), [false; 4]);
}

#[test]
fn imports_keep_every_selected_option_or_change_nothing() {
    let mut app = list_app();
    let xfdf = TempPath::new("list", "xfdf");
    let fdf = TempPath::new("list", "fdf");
    app.export_xfdf_at(Some(xfdf.path())).expect("export");
    app.export_fdf_at(Some(fdf.path())).expect("export");
    for form in ["xfdf", "fdf"] {
        app.set_form_choice("list", Some("alpha"));
        if form == "xfdf" {
            app.import_xfdf_at(Some(xfdf.path())).expect("import");
        } else {
            app.import_fdf_at(Some(fdf.path())).expect("import");
        }
        assert_eq!(choices(&app, "list"), ["beta", "gamma"], "{form}");
        assert_eq!(saved_choices(&mut app, "list"), ["beta", "gamma"]);
    }

    let write = |value: &str| {
        let text = format!(
            "%FDF-1.7\n1 0 obj\n<< /FDF << /Fields [<< /T (combo) /V {value} >>] >> >>\nendobj\n%%EOF\n"
        );
        std::fs::write(fdf.path(), text).expect("write");
    };
    // One option may be written as a plain string.
    write("(two)");
    app.import_fdf_at(Some(fdf.path())).expect("import");
    assert_eq!(choices(&app, "combo"), ["two"]);
    // A field that holds one option refuses two.
    write("[(one) (two)]");
    let before = revisions(&app);
    let error = app
        .import_fdf_at(Some(fdf.path()))
        .expect_err("two options");
    assert!(error.to_string().contains("only one option"), "{error}");
    assert_eq!(choices(&app, "combo"), ["two"]);
    assert_eq!(revisions(&app), before);
}

#[test]
fn the_panel_counts_the_fields_of_the_page_in_view() {
    let parts = [
        widget("Tx", "first", "20 100 140 120", ""),
        "<< /FT /Tx /T (twice) /Kids [7 0 R 8 0 R] >>".to_owned(),
        "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [20 100 140 120] /P 4 0 R >>"
            .to_owned(),
        "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [20 60 140 80] /P 4 0 R >>"
            .to_owned(),
        widget("Tx", "last", "20 20 140 40", "").replace("/P 3 0 R", "/P 4 0 R"),
    ];
    let mut app = open_form(
        "count",
        &[(PAGE, &[0]), (PAGE, &[2, 3, 4])],
        &[0, 1, 4],
        &parts,
    );
    app.forms.panel_open = true;
    let mut harness = panel_harness(app);
    for (page, label) in [
        (0, "3 field(s), 1 on this page"),
        (1, "3 field(s), 2 on this page"),
    ] {
        let tab = harness.state_mut().state.active_tab_mut().expect("tab");
        tab.set_page_count(2);
        tab.set_current_page(page);
        harness.run_steps(3);
        assert!(harness.query_by_label(label).is_some(), "page {page}");
    }
}

#[test]
fn locked_controls_are_disabled_for_a_screen_reader() {
    let options = "/Opt [(one) (two)] /V (one)";
    let parts = [
        widget(
            "Ch",
            "locked",
            "20 150 140 170",
            &format!("/Ff 131073 {options}"),
        ),
        widget(
            "Ch",
            "open",
            "20 110 140 130",
            &format!("/Ff 131072 {options}"),
        ),
        widget("Btn", "locked-box", "20 70 40 90", "/Ff 1"),
        widget("Btn", "open-box", "20 30 40 50", ""),
    ];
    let app = open_form("locks", &[(PAGE, &[0, 1, 2, 3])], &[0, 1, 2, 3], &parts);
    let mut harness = overlay_harness(app, 1.5, crate::PageSize::new(200.0, 200.0));
    harness.run_steps(3);
    let set_value = egui::accesskit::Action::SetValue;
    let mut targets = Vec::new();
    for (name, locked) in [("locked", true), ("open", false)] {
        let label = format!("Form field {name}");
        let node = harness.get_by_label(&label);
        let node = node.accesskit_node();
        assert_eq!(node.is_disabled(), locked, "{name}");
        assert_eq!(node.data().supports_action(set_value), !locked, "{name}");
        assert_eq!(
            node.value().as_deref(),
            Some("one"),
            "{name} keeps its value"
        );
        targets.push(node.id());
    }
    for (name, locked) in [("locked-box", true), ("open-box", false)] {
        let label = format!("Form field {name}");
        let node = harness.get_by_label(&label);
        assert_eq!(node.accesskit_node().is_disabled(), locked, "{name}");
    }
    let before = revisions(harness.state());
    for (target, added) in targets.into_iter().zip([0, 1]) {
        harness.event(egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: set_value,
                target,
                data: Some(egui::accesskit::ActionData::Value("two".into())),
            },
        ));
        harness.run_steps(2);
        assert_eq!(revisions(harness.state()), before + added);
    }
    assert_eq!(choices(harness.state(), "locked"), ["one"]);
    assert_eq!(choices(harness.state(), "open"), ["two"]);
}

#[test]
fn reset_unblocks_printing_only_for_an_emptied_password() {
    for (default, blocked) in [("", false), ("/DV (kept secret)", true)] {
        let field = widget(
            "Tx",
            "secret",
            "20 100 140 120",
            &format!("/Ff 8192 /V (typed secret) {default}"),
        );
        let mut app = open_form("reset", &[(PAGE, &[0])], &[0], &[field]);
        assert!(app.raster_password_refusal().is_some());
        app.reset_form_fields();
        assert_eq!(
            app.raster_password_refusal().is_some(),
            blocked,
            "{default}"
        );
        assert_eq!(app.flatten_password_refusal().is_some(), blocked);
        // The cached answer agrees with a fresh read of the saved file.
        let path = TempPath::new("reset-saved", "pdf");
        app.save_active_as(path.path()).expect("save");
        let reopened = reopen_at(path.path());
        assert_eq!(reopened.raster_password_refusal().is_some(), blocked);
    }
}

#[test]
fn a_control_lies_on_its_printed_field_on_cropped_and_turned_pages() {
    let paint = "0 0 1 rg 0 0 60 20 re f\n";
    for turn in [0, 90, 180, 270] {
        let field = widget("Tx", "field", "70 100 130 120", "/V (x) /AP << /N 5 0 R >>");
        let stream = format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 60 20] /Length {} >>\nstream\n{paint}endstream",
            paint.len()
        );
        let page = format!("/MediaBox [0 0 300 300] /CropBox [50 40 210 160] /Rotate {turn}");
        let app = open_form("crop", &[(&page, &[0])], &[0], &[field, stream]);
        let printed = render_saved_page(&app, 4.0);
        let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, 0.0_f32, 0.0_f32);
        for (n, pixel) in printed.pixels().as_chunks::<4>().0.iter().enumerate() {
            // Blue in either channel order: exactly one strong end channel.
            if (pixel[0] > 200) != (pixel[2] > 200) && pixel[1] < 60 {
                let (x, y) = (n % printed.width() as usize, n / printed.width() as usize);
                left = left.min(x as f32 / 4.0);
                top = top.min(y as f32 / 4.0);
                right = right.max((x + 1) as f32 / 4.0);
                bottom = bottom.max((y + 1) as f32 / 4.0);
            }
        }
        assert!(right > left, "the field is printed at {turn}");
        let size =
            crate::PageSize::new(printed.width() as f32 / 4.0, printed.height() as f32 / 4.0);
        for zoom in [0.5, 1.0, 2.5] {
            let layout = overlay_layout(zoom, size);
            let place = layout
                .page_rect_to_canvas(0, CanvasRect::new(left, top, right - left, bottom - top))
                .expect("page");
            let place = egui::Rect::from_min_size(
                egui::pos2(place.x, place.y),
                egui::vec2(place.width, place.height),
            );
            let app = reopen(&app);
            let mut view = overlay_harness(app, zoom, size);
            view.run_steps(2);
            let control = view.get_by_label("Form field field").rect();
            for (a, b) in [(control.min, place.min), (control.max, place.max)] {
                assert!(
                    (a - b).length() < 0.6 * zoom.max(1.0) + 0.5,
                    "turn {turn}, zoom {zoom}: control {control:?}, printed {place:?}"
                );
            }
            click_at(&mut view, place.center());
            assert_eq!(view.state().active_form_field(), Some("field"));
        }
    }
}

/// The active document in a new viewer.
fn reopen(app: &PdfxiApp) -> PdfxiApp {
    let id = app.state().active_tab_id().expect("tab");
    let path = TempPath::new("again", "pdf");
    std::fs::write(
        path.path(),
        app.sessions[&id].document().save().expect("save"),
    )
    .expect("write");
    reopen_at(path.path())
}

fn full_harness(app: PdfxiApp, size: egui::Vec2) -> Harness<'static> {
    egui_kittest::Harness::builder()
        .with_size(size)
        .build_state(|ctx, app: &mut PdfxiApp| app.frame_ui(ctx), app)
}

fn open_popup(app: &mut PdfxiApp, name: &str) {
    app.forms.panel_open = true;
    app.focus_form_widget(name, 0, [400.0, 200.0]);
}

#[test]
fn enter_commits_typed_choice_text_on_a_later_frame() {
    let combo = widget(
        "Ch",
        "editable",
        "20 100 140 120",
        "/Ff 393216 /Opt [(one) (two)] /V (one)",
    );
    let mut app = open_form("typed", &[(PAGE, &[0])], &[0], &[combo]);
    open_popup(&mut app, "editable");
    let mut harness = full_harness(app, egui::vec2(1000.0, 700.0));
    harness.run_steps(3);
    let before = revisions(harness.state());
    let box_at = |harness: &Harness<'_>| {
        let node = harness
            .get_all_by_role(egui::accesskit::Role::TextInput)
            .find(|node| node.accesskit_node().value().as_deref() == Some("one"));
        node.expect("text box").rect().center()
    };

    // Leaving the box without an edit writes nothing.
    let at = box_at(&harness);
    click_at(&mut harness, at);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(revisions(harness.state()), before);

    open_popup(harness.state_mut(), "editable");
    harness.run_steps(3);
    let at = box_at(&harness);
    click_at(&mut harness, at);
    harness.event(egui::Event::Text(" typed".to_owned()));
    harness.run_steps(4);
    assert_eq!(revisions(harness.state()), before, "typing is only a draft");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    let typed = choices(harness.state(), "editable");
    assert_eq!(typed.len(), 1);
    assert!(typed[0].contains("typed"), "{typed:?}");
    assert_eq!(revisions(harness.state()), before + 1);
    assert_eq!(harness.state().form_choice_popup(), None);
    assert_eq!(saved_choices(harness.state_mut(), "editable"), typed);

    // Escape drops the draft.
    open_popup(harness.state_mut(), "editable");
    harness.run_steps(3);
    harness.state_mut().forms.choice_text = "dropped".to_owned();
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert_eq!(choices(harness.state(), "editable"), typed);
}

/// BUG-222: a click on another control dropped the typed text.
#[test]
fn a_click_on_another_control_saves_the_typed_choice_first() {
    let combo = |name: &str, place: &str| {
        let extra = "/Ff 393216 /Opt [(one) (two)] /V (one)";
        widget("Ch", name, place, extra)
    };
    let mut app = open_form(
        "typed-click",
        &[(PAGE, &[0, 1, 2, 3])],
        &[0, 1, 2, 3],
        &[
            combo("editable", "20 100 140 120"),
            combo("second", "20 140 140 160"),
            widget("Tx", "note", "20 180 140 200", "/V (text)"),
            widget("Btn", "tick", "20 220 40 240", "/V /Off /AS /Off"),
        ],
    );
    open_popup(&mut app, "editable");
    let mut harness = full_harness(app, egui::vec2(1200.0, 900.0));
    harness.run_steps(3);
    for other in ["second", "note", "tick"] {
        for escape in [false, true] {
            open_popup(harness.state_mut(), "editable");
            harness.run_steps(3);
            let before = revisions(harness.state());
            let value = choices(harness.state(), "editable");
            // The text box of the list, found by the text it holds.
            let text_box = harness
                .get_all_by_role(egui::accesskit::Role::TextInput)
                .find(|node| node.value().as_deref() == Some(value[0].as_str()))
                .expect("the text box")
                .rect();
            click_at(&mut harness, text_box.center());
            harness.event(egui::Event::Text(" more".to_owned()));
            harness.run_steps(2);
            let typed = harness.state().forms.choice_text.clone();
            assert!(typed.contains(" more"), "{typed}");
            if escape {
                harness.key_press(egui::Key::Escape);
                harness.run_steps(2);
            }
            let label = format!("Form field {other}");
            let at = harness.get_by_label(&label).rect().center();
            click_at(&mut harness, at);
            harness.run_steps(3);
            let app = harness.state();
            assert_eq!(app.active_form_field(), Some(other), "the click works");
            let open = (other == "second").then_some(other);
            assert_eq!(app.form_choice_popup(), open, "the first list is closed");
            // The tick itself is a change of its own.
            let ticked = usize::from(other == "tick");
            if escape {
                assert_eq!(choices(app, "editable"), value, "Escape drops the text");
                assert_eq!(revisions(app), before + ticked);
            } else {
                assert_eq!(choices(app, "editable"), [typed], "the text is saved");
                assert_eq!(revisions(app), before + 1 + ticked, "in one step");
            }
            assert_eq!(choices(app, "second"), ["one"], "and only in its field");
        }
    }
}

fn option_rect(harness: &Harness<'_>, option: &str) -> egui::Rect {
    let role = egui::accesskit::Role::RadioButton;
    harness.get_by_role_and_label(role, option).rect()
}

fn long_list_app() -> PdfxiApp {
    let options: Vec<String> = (1..=200).map(|n| format!("(Country {n})")).collect();
    let combo = widget(
        "Ch",
        "country",
        "20 100 140 120",
        &format!("/Ff 131072 /Opt [{}]", options.join(" ")),
    );
    open_form("long", &[(PAGE, &[0])], &[0], &[combo])
}

#[test]
fn a_long_option_list_scrolls_and_keeps_clear_in_reach() {
    let size = egui::vec2(800.0, 512.0);
    for pointer in [false, true] {
        let mut app = long_list_app();
        open_popup(&mut app, "country");
        let mut harness = full_harness(app, size);
        harness.run_steps(4);
        let page = super::super::super::widgets::page_card_area(&harness.ctx);
        let clear = harness.get_by_label("Clear").rect();
        assert!(
            page.expand(1.0).contains_rect(clear),
            "{clear:?} in {page:?}"
        );
        if pointer {
            let row = option_rect(&harness, "Country 2").center();
            harness.event(egui::Event::PointerMoved(row));
            harness.step();
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -20_000.0),
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_steps(20);
        } else {
            harness.key_press(egui::Key::End);
            harness.run_steps(20);
        }
        let last = option_rect(&harness, "Country 200");
        assert!(last.bottom() <= clear.top() && last.top() >= page.top());
        if pointer {
            click_at(&mut harness, last.center());
        } else {
            harness.key_press(egui::Key::Enter);
        }
        harness.run_steps(3);
        assert_eq!(choices(harness.state(), "country"), ["Country 200"]);

        // The list opens at the selected option, and Clear works.
        open_popup(harness.state_mut(), "country");
        harness.run_steps(20);
        let selected = option_rect(&harness, "Country 200");
        let clear = harness.get_by_label("Clear").rect();
        assert!(selected.bottom() <= clear.top() && selected.top() >= page.top());
        click_at(&mut harness, clear.center());
        harness.run_steps(3);
        assert!(choices(harness.state(), "country").is_empty());
    }
}

#[test]
fn several_options_are_chosen_without_reopening_the_list() {
    let mut app = list_app();
    open_popup(&mut app, "list");
    let mut harness = full_harness(app, egui::vec2(1000.0, 700.0));
    harness.run_steps(3);
    // Focus starts on beta, the first selected option.
    harness.key_press(egui::Key::Space);
    harness.run_steps(3);
    assert_eq!(choices(harness.state(), "list"), ["gamma"]);
    harness.key_press(egui::Key::ArrowUp);
    harness.run_steps(3);
    harness.key_press(egui::Key::Space);
    harness.run_steps(3);
    assert_eq!(choices(harness.state(), "list"), ["alpha", "gamma"]);
    let delta = harness.get_by_label("delta").rect().center();
    click_at(&mut harness, delta);
    harness.run_steps(3);
    assert_eq!(
        choices(harness.state(), "list"),
        ["alpha", "gamma", "delta"]
    );
    assert_eq!(harness.state().form_choice_popup(), Some("list"));
}

/// Many text fields, more than the panel can show at once.
fn many_fields_app() -> PdfxiApp {
    let numbers: Vec<usize> = (0..40).collect();
    let parts: Vec<String> = numbers
        .iter()
        .map(|n| widget("Tx", &format!("field {n}"), "20 100 140 120", ""))
        .collect();
    open_form("many", &[(PAGE, &numbers)], &numbers, &parts)
}

#[test]
fn a_panel_with_many_fields_scrolls_to_its_buttons() {
    let mut app = many_fields_app();
    app.forms.panel_open = true;
    let mut harness = full_harness(app, egui::vec2(800.0, 512.0));
    harness.run_steps(4);
    let page = super::super::super::widgets::page_card_area(&harness.ctx);
    let title = harness.get_by_label("field 1").rect();
    harness.event(egui::Event::PointerMoved(title.center()));
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -20_000.0),
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(20);
    for label in ["Reset", "Import XFDF", "Export FDF"] {
        let button = harness.get_by_label(label).rect();
        assert!(
            page.contains_rect(button),
            "{label}: {button:?} in {page:?}"
        );
        assert!(
            button.height() < 40.0 && button.width() > 40.0,
            "{button:?}"
        );
    }
    let reset = harness.get_by_label("Reset").rect().center();
    click_at(&mut harness, reset);
    harness.run_steps(2);
    let status = harness.state().status();
    assert!(status.starts_with("Reset 40 field(s)"), "{status}");
}

#[test]
fn field_pictures() {
    let Some(folder) = std::env::var_os("PDFXI_FIELD_SHOTS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&folder).expect("pictures");
    for (theme, label) in [
        (crate::ui::ThemePreference::Light, "light"),
        (crate::ui::ThemePreference::Dark, "dark"),
    ] {
        for width in [1200, 640] {
            for state in ["list", "long", "typed", "cropped", "many"] {
                let mut app = match state {
                    "list" => list_app(),
                    "long" => long_list_app(),
                    "many" => many_fields_app(),
                    "typed" => {
                        let more = "/Ff 393216 /Opt [(one) (two)] /V (one)";
                        let combo = widget("Ch", "editable", "20 100 140 120", more);
                        open_form("typed", &[(PAGE, &[0])], &[0], &[combo])
                    }
                    _ => {
                        let field = widget("Tx", "field", "170 200 290 220", "/V (on its line)");
                        let page = "/MediaBox [0 0 400 400] /CropBox [150 100 350 300]";
                        let mut app = open_form("cropped", &[(page, &[0])], &[0], &[field]);
                        app.set_form_text("field", "on its own line");
                        app
                    }
                };
                app.set_theme_for_picture(theme);
                match state {
                    "list" => app.focus_form_widget("list", 0, [330.0, 260.0]),
                    "long" => app.focus_form_widget("country", 0, [330.0, 260.0]),
                    "typed" => app.focus_form_widget("editable", 0, [330.0, 260.0]),
                    _ => {}
                }
                app.forms.panel_open = true;
                let frame = crate::ui::shell::shots::draw_with_scale(
                    &mut app,
                    egui::vec2(width as f32, 760.0),
                    None,
                    1.0,
                    &mut |app, ctx| app.frame_ui(ctx),
                );
                crate::ui::shell::shots::write_bmp(
                    &folder.join(format!("{label}-{width}-{state}.bmp")),
                    &frame,
                );
            }
        }
    }
}
