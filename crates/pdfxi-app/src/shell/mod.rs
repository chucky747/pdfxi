//! Split modules for the native viewer shell.
//!
//! The shell was one `ui.rs` file. These modules keep the same behaviour while
//! giving each surface (title bar, command bar, side panel, document view, find
//! bar, empty state, dialogs, shared widgets) its own file. Every control builds
//! an [`commands::AppCommand`] and routes it through
//! [`crate::ui::PdfxiApp::dispatch`]; no click handler mutates application state
//! directly.

pub(crate) mod assistant_chat;
pub(crate) mod assistant_connect;
#[cfg(test)]
pub(crate) mod assistant_stub;
pub(crate) mod assistant_tools;

pub(crate) mod app_log_window;
pub(crate) mod bookmarks_panel;
pub mod bottom_bar;
pub mod capabilities;
pub mod command_bar;
pub mod commands;
pub mod comments;
pub(crate) mod convert_card;
pub(crate) mod diagnose;
pub mod dialogs;
pub mod document_view;
pub(crate) mod edit_tool;
pub mod empty_state;
pub(crate) mod error_banner;
pub(crate) mod export_card;
pub mod find_bar;
pub mod forms;
pub mod help;
mod new_output;
pub(crate) mod notifications;
pub(crate) mod ocr;
pub(crate) mod organize_card;
pub mod preferences;
pub mod print_dialog;
pub(crate) mod protect_card;
pub mod rail;
pub(crate) mod redact_card;
#[cfg(test)]
mod saving_tests;
pub mod session;
pub(crate) mod shared_files;
pub(crate) mod shared_review;
#[cfg(test)]
mod shots;
pub mod side_panel;
pub(crate) mod sign_request;
pub(crate) mod signature_place;
pub(crate) mod signing;
pub mod title_bar;
pub mod tools_panel;
pub(crate) mod user_error;
pub mod widgets;
