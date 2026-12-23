//! Printing on macOS and Linux through the system print command.
//!
//! Both systems use CUPS, whose `lp` command sends a PDF to the default
//! printer. The document goes to its standard input, so no copy of it is left
//! in a temporary folder.

use std::io::Write as _;
use std::process::Stdio;

use pdfxi_render::{Orientation, PageScaleMode};

use crate::print::PrintModel;

/// The arguments for `lp`; `pages` are zero-based page numbers.
fn arguments(pages: &[usize], model: &PrintModel) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    let mut index = 0;
    while index < pages.len() {
        let first = pages[index];
        while index + 1 < pages.len() && pages[index + 1] == pages[index] + 1 {
            index += 1;
        }
        let last = pages[index];
        list.push(if first == last {
            (first + 1).to_string()
        } else {
            format!("{}-{}", first + 1, last + 1)
        });
        index += 1;
    }
    let scaling: &[&str] = match model.scale {
        PageScaleMode::Fit => &["print-scaling=fit", "fit-to-page"],
        PageScaleMode::Actual | PageScaleMode::CustomPercent(_) => &["print-scaling=none"],
    };
    let orientation = match model.orientation {
        Orientation::Portrait => "orientation-requested=3",
        Orientation::Landscape => "orientation-requested=4",
    };
    let mut arguments = vec![
        "-t".to_owned(),
        "PDFXI document".to_owned(),
        "-n".to_owned(),
        model.copies.max(1).to_string(),
        "-P".to_owned(),
        list.join(","),
    ];
    for option in scaling.iter().copied().chain([orientation]) {
        arguments.push("-o".to_owned());
        arguments.push(option.to_owned());
    }
    arguments.push("-".to_owned());
    arguments
}

/// A plain sentence for what `lp` wrote when it refused the job.
fn failure(output: &str) -> String {
    let output = output.trim();
    if output.contains("No default destination") || output.contains("no default destination") {
        "No default printer is set. Choose one in the system's printer settings.".to_owned()
    } else {
        format!("The system could not print the document: {output}")
    }
}

/// Send the chosen pages of `document` to the default printer.
pub(super) fn print(
    document: &[u8],
    pages: &[usize],
    model: &PrintModel,
) -> Result<String, String> {
    if pages.is_empty() {
        return Err("No pages were selected for printing.".to_owned());
    }
    let mut child = crate::hidden_process::hidden_command("lp")
        .args(arguments(pages, model))
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("The system print command (lp) could not start: {error}"))?;
    // `lp` reads all of its input before it answers. A refused job closes the
    // pipe early; its own message then explains the failed write.
    let written = child
        .stdin
        .take()
        .map_or(Ok(()), |mut input| input.write_all(document));
    let output = child
        .wait_with_output()
        .map_err(|error| format!("The system print command (lp) failed: {error}"))?;
    if !output.status.success() {
        return Err(failure(&String::from_utf8_lossy(&output.stderr)));
    }
    written.map_err(|error| format!("The document could not be sent to the printer: {error}"))?;
    Ok(format!(
        "Sent {} page(s) to the default printer",
        pages.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_print_command_gets_only_the_chosen_pages_and_options() {
        let model = PrintModel {
            copies: 3,
            scale: PageScaleMode::Fit,
            orientation: Orientation::Landscape,
            ..PrintModel::default()
        };
        let line = arguments(&[0, 1, 2, 4, 7, 8], &model).join(" ");
        assert_eq!(
            line,
            "-t PDFXI document -n 3 -P 1-3,5,8-9 -o print-scaling=fit -o fit-to-page \
             -o orientation-requested=4 -"
        );
        let plain = PrintModel {
            scale: PageScaleMode::Actual,
            ..PrintModel::default()
        };
        let line = arguments(&[2], &plain).join(" ");
        assert!(line.contains("-n 1 -P 3 -o print-scaling=none -o orientation-requested=3"));
    }

    #[test]
    fn a_missing_default_printer_is_explained() {
        assert!(failure("lp: Error - No default destination.").contains("printer settings"));
        assert!(failure("lp: Bad file").ends_with("lp: Bad file"));
    }

    #[test]
    fn an_empty_selection_never_prints_the_whole_document() {
        assert!(print(b"%PDF-1.7", &[], &PrintModel::default()).is_err());
    }
}
