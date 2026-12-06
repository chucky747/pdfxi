//! Capability registry and the controls the shell may draw.
//!
//! A capability is a feature family that is actually implemented today. The
//! shell never draws a control for an unavailable capability: there are no
//! disabled ghosts. Later tasks flip entries on in [`Capabilities::available`]
//! when their feature lands.
//!
//! The registry also owns the small ordered catalogues the shell needs: rail
//! items, command-bar feature buttons, and tools-panel rows. Tests exercise
//! these catalogues directly, so they are behaviour (which commands exist) and
//! not string comparisons against a mock-up.

use crate::design::Icon;

use super::commands::AppCommand;

/// A feature family the shell can expose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    /// The document workspace: open, canvas, thumbnails, zoom, navigation.
    Documents,
    /// Comments, highlights and review markup.
    Comments,
    /// Edit PDF text and images (A-17/A-23; not available yet).
    Edit,
    /// AcroForm filling.
    Forms,
    /// Certificate and e-signature workflows.
    Signing,
    /// Export, convert, combine and organise-page tools.
    Export,
    /// Printing.
    Print,
    /// Password, permissions and redaction.
    Protect,
    /// The OpenCode-backed assistant conversation.
    ///
    /// This is enabled at runtime only while the connection screen reports a
    /// usable service, so no assistant control appears before there is a
    /// service to talk to. The connection screen itself is reached through
    /// [`Capability::AssistantConnect`].
    AiAssistant,
    /// The OpenCode connection screen.
    ///
    /// Always available in this build: the screen is how a user connects, so
    /// hiding it behind a successful connection would make the feature
    /// unreachable. It renders a real connect panel, never a status-only stub.
    AssistantConnect,
    /// The recent-file list.
    Recent,
    /// The local Files library.
    Files,
    /// Starred documents.
    Starred,
    /// The chosen shared folder.
    Shared,
    /// Bookmarks navigation.
    Bookmarks,
}

/// The set of capabilities enabled in this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    bits: u16,
}

impl Default for Capabilities {
    /// Today's build: documents, recent files, and bookmark navigation.
    fn default() -> Self {
        Self::available()
    }
}

impl Capabilities {
    /// Capabilities that are enabled today.
    ///
    /// The document workspace, recent files, bookmarks navigation, the local
    /// Files library, starring, comments, AcroForm filling, the certificate
    /// signing card, edit/export/organise pages and redaction all exist. Shared
    /// is added by the shell when a shared folder is configured;
    /// [`Capability::AiAssistant`] is added by the shell only after the
    /// connection screen reports a usable service.
    ///
    /// Print is deliberately absent: the command bar prints through an
    /// unconditional button (`command_bar.rs`), so no control checks
    /// [`Capability::Print`] and enabling it would have no effect.
    #[must_use]
    pub fn available() -> Self {
        Self::none()
            .with(Capability::Documents)
            .with(Capability::Recent)
            .with(Capability::Bookmarks)
            .with(Capability::Files)
            .with(Capability::Starred)
            .with(Capability::Comments)
            .with(Capability::Forms)
            .with(Capability::Signing)
            .with(Capability::Edit)
            .with(Capability::Export)
            .with(Capability::Protect)
            .with(Capability::AssistantConnect)
    }

    /// No capabilities at all, for tests and for a deliberately bare shell.
    #[must_use]
    pub fn none() -> Self {
        Self { bits: 0 }
    }

    /// Enable one more capability.
    #[must_use]
    pub fn with(mut self, capability: Capability) -> Self {
        self.bits |= 1u16 << (capability as u16);
        self
    }

    /// Disable one capability.
    #[must_use]
    pub fn without(mut self, capability: Capability) -> Self {
        self.bits &= !(1u16 << (capability as u16));
        self
    }

    /// Whether `capability` is enabled.
    #[must_use]
    pub fn contains(self, capability: Capability) -> bool {
        self.bits & (1u16 << (capability as u16)) != 0
    }
}

/// One entry in the left icon rail, in draw order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RailItem {
    /// Home / workspace overview.
    #[default]
    Home,
    /// Local library folder.
    Files,
    /// Persisted recent files.
    Recent,
    /// Starred documents.
    Starred,
    /// Shared folder.
    Shared,
    /// Page thumbnails.
    Pages,
    /// Comments and review.
    Comments,
    /// OpenCode assistant.
    AiAssistant,
}

impl RailItem {
    /// Capability that must be enabled for this rail item to exist.
    #[must_use]
    pub fn capability(self) -> Capability {
        match self {
            Self::Home | Self::Pages => Capability::Documents,
            Self::Files => Capability::Files,
            Self::Recent => Capability::Recent,
            Self::Starred => Capability::Starred,
            Self::Shared => Capability::Shared,
            Self::Comments => Capability::Comments,
            // The rail entry is the way to the connection screen; the
            // conversation controls use `Capability::AiAssistant`.
            Self::AiAssistant => Capability::AssistantConnect,
        }
    }

    /// Visible label under the icon.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Files => "Files",
            Self::Recent => "Recent",
            Self::Starred => "Starred",
            Self::Shared => "Shared",
            Self::Pages => "Pages",
            Self::Comments => "Comments",
            Self::AiAssistant => "AI Assistant",
        }
    }

    /// Rail icon.
    #[must_use]
    pub fn icon(self) -> Icon {
        match self {
            Self::Home => Icon::Home,
            Self::Files => Icon::Folder,
            Self::Recent => Icon::Recent,
            Self::Starred => Icon::Star,
            Self::Shared => Icon::Shared,
            Self::Pages => Icon::Pages,
            Self::Comments => Icon::Comment,
            Self::AiAssistant => Icon::Sparkle,
        }
    }
}

/// The rail in its fixed order, filtered to enabled capabilities.
#[must_use]
pub fn rail_items(capabilities: Capabilities) -> Vec<RailItem> {
    [
        RailItem::Home,
        RailItem::Files,
        RailItem::Recent,
        RailItem::Starred,
        RailItem::Shared,
        RailItem::Pages,
        RailItem::Comments,
        RailItem::AiAssistant,
    ]
    .into_iter()
    .filter(|item| capabilities.contains(item.capability()))
    .collect()
}

/// A command-bar feature button, drawn only when its capability is enabled.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureButton {
    /// Capability gate.
    pub capability: Capability,
    /// Button label, also the full accessible name in both bar layouts.
    pub label: &'static str,
    /// Shorter label painted when the bar has room for labels. The full
    /// [`Self::label`] stays the accessible name.
    pub painted: &'static str,
    /// Icon.
    pub icon: Icon,
    /// Hover text shown in the labelled and the compact layout.
    ///
    /// `None` means the bar falls back to the label for the compact tooltip and
    /// paints no tooltip on the labelled button.
    pub hover_text: Option<&'static str>,
    /// Command emitted by the button.
    pub command: AppCommand,
}

/// Feature buttons in command-bar order, filtered to enabled capabilities.
#[must_use]
pub fn command_bar_features(capabilities: Capabilities) -> Vec<FeatureButton> {
    [
        FeatureButton {
            capability: Capability::Edit,
            label: "Edit",
            painted: "Edit",
            icon: Icon::Edit,
            hover_text: None,
            command: AppCommand::EditDocument,
        },
        FeatureButton {
            capability: Capability::Comments,
            label: "Comment",
            painted: "Comment",
            icon: Icon::Comment,
            hover_text: None,
            command: AppCommand::Comment,
        },
        FeatureButton {
            capability: Capability::Comments,
            label: "Highlight",
            painted: "Highlight",
            icon: Icon::Highlight,
            hover_text: None,
            command: AppCommand::Highlight,
        },
        FeatureButton {
            capability: Capability::Signing,
            // BUG-013: the button opens the card that holds the signature
            // request form, so it carries the same name as the Tools row
            // instead of the old, ambiguous "Sign" tile. BUG-017: the tile is
            // a navigation entry point, so it dispatches
            // `AppCommand::RequestSignature` exactly like that Tools row.
            // `AppCommand::Sign` stays the card's own Sign button (and the
            // `--tool=sign` deep link): with the card already open it starts a
            // certificate signature, which a top-bar tile must never do.
            label: "Request signature",
            painted: "Sign request",
            icon: Icon::Send,
            hover_text: Some("Request a signature from a recipient"),
            command: AppCommand::RequestSignature,
        },
        FeatureButton {
            capability: Capability::Export,
            label: "Organize",
            painted: "Organize",
            icon: Icon::Organize,
            hover_text: None,
            command: AppCommand::Organize,
        },
        FeatureButton {
            capability: Capability::Export,
            label: "Export",
            painted: "Export",
            icon: Icon::Export,
            hover_text: None,
            command: AppCommand::Export,
        },
        FeatureButton {
            // The pill opens the assistant panel in every state: disconnected,
            // it shows the "Connect to OpenCode" card; connected, the
            // conversation. The conversation itself stays gated by
            // `Capability::AiAssistant` inside the panel.
            capability: Capability::AssistantConnect,
            label: "AI Assistant",
            painted: "Assistant",
            icon: Icon::Sparkle,
            hover_text: None,
            command: AppCommand::AiAssistant,
        },
    ]
    .into_iter()
    .filter(|button| capabilities.contains(button.capability))
    .collect()
}

/// One row in the right tools panel.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolRow {
    /// Row label, also the search text.
    pub label: &'static str,
    /// Capability gate.
    pub capability: Capability,
    /// Icon.
    pub icon: Icon,
    /// Command emitted by the row.
    pub command: AppCommand,
}

/// Tools-panel rows in draw order, before capability and search filtering.
#[must_use]
pub fn tool_rows() -> Vec<ToolRow> {
    vec![
        ToolRow {
            label: "Edit PDF",
            capability: Capability::Edit,
            icon: Icon::Edit,
            command: AppCommand::EditDocument,
        },
        ToolRow {
            label: "Comment",
            capability: Capability::Comments,
            icon: Icon::Comment,
            command: AppCommand::Comment,
        },
        ToolRow {
            label: "Fill & Sign",
            capability: Capability::Forms,
            icon: Icon::Form,
            command: AppCommand::FillAndSign,
        },
        ToolRow {
            label: "Place signature",
            capability: Capability::Signing,
            icon: Icon::Sign,
            command: AppCommand::PlaceSignature,
        },
        ToolRow {
            label: "Request signature",
            capability: Capability::Signing,
            icon: Icon::Send,
            command: AppCommand::RequestSignature,
        },
        ToolRow {
            label: "Organize Pages",
            capability: Capability::Export,
            icon: Icon::Organize,
            command: AppCommand::Organize,
        },
        ToolRow {
            label: "Export PDF",
            capability: Capability::Export,
            icon: Icon::Export,
            command: AppCommand::Export,
        },
        ToolRow {
            label: "Convert to PDF",
            capability: Capability::Export,
            icon: Icon::Convert,
            command: AppCommand::ConvertToPdf,
        },
        ToolRow {
            label: "Combine Files",
            capability: Capability::Export,
            icon: Icon::Combine,
            command: AppCommand::CombineFiles,
        },
        ToolRow {
            label: "Protect PDF",
            capability: Capability::Protect,
            icon: Icon::Protect,
            command: AppCommand::Protect,
        },
        ToolRow {
            label: "Redact",
            capability: Capability::Protect,
            icon: Icon::Redact,
            command: AppCommand::Redact,
        },
        ToolRow {
            label: "AI Assistant",
            capability: Capability::AssistantConnect,
            icon: Icon::Sparkle,
            command: AppCommand::AiAssistant,
        },
        ToolRow {
            label: "Document properties",
            capability: Capability::Documents,
            icon: Icon::Properties,
            command: AppCommand::DocumentProperties,
        },
    ]
}

/// Rows that are both enabled and match `query` (case-insensitive substring).
#[must_use]
pub fn tool_rows_for(capabilities: Capabilities, query: &str) -> Vec<ToolRow> {
    let needle = query.trim().to_lowercase();
    tool_rows()
        .into_iter()
        .filter(|row| capabilities.contains(row.capability))
        .filter(|row| needle.is_empty() || row.label.to_lowercase().contains(&needle))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BUG-013: the top bar named the signature-request entry point "Sign",
    /// which read as a certificate-signing action. BUG-017: the tile also
    /// dispatched `AppCommand::Sign`, so with the card already open a click on
    /// the top bar started a certificate signature. The tile now carries the
    /// Tools row's name, the hover explanation, and the same
    /// `request-signature` command; `AppCommand::Sign` belongs to the card's
    /// own Sign button only.
    #[test]
    fn command_bar_sign_button_is_the_request_signature_action() {
        let buttons = command_bar_features(Capabilities::none().with(Capability::Signing));
        assert_eq!(
            buttons.len(),
            1,
            "only the signing button is gated on Signing"
        );
        let button = &buttons[0];
        assert_eq!(button.label, "Request signature");
        assert_eq!(
            button.hover_text,
            Some("Request a signature from a recipient")
        );
        assert_eq!(
            button.command,
            AppCommand::RequestSignature,
            "the top-bar tile must never dispatch the card's signing command"
        );
        assert_eq!(button.command.label(), "request-signature");
        assert_ne!(button.command, AppCommand::Sign);

        // The old "Sign" tile must not come back in any capability set.
        for capabilities in [Capabilities::none(), Capabilities::available()] {
            assert!(
                command_bar_features(capabilities)
                    .iter()
                    .all(|button| button.label != "Sign"),
                "the ambiguous Sign tile must not be drawn"
            );
        }
    }

    /// BUG-017: no top-bar feature button may dispatch `AppCommand::Sign`.
    /// That command signs with a loaded certificate when the Sign card is
    /// already open, which is only ever the card's own Sign button's job.
    #[test]
    fn no_command_bar_feature_dispatches_the_signing_command() {
        for capabilities in [Capabilities::none(), Capabilities::available()] {
            for button in command_bar_features(capabilities) {
                assert_ne!(
                    button.command,
                    AppCommand::Sign,
                    "the {} tile must not start a certificate signature",
                    button.label
                );
            }
        }
    }

    /// BUG-074: the review saw Open, Files and Document properties sharing the
    /// document glyph, both signature tools sharing the swoosh, and Protect and
    /// Redact sharing the shield. Each reported action now has its own icon.
    #[test]
    fn reported_chrome_actions_have_distinct_icons() {
        let rows = tool_rows();
        let icon = |label: &str| {
            rows.iter()
                .find(|row| row.label == label)
                .map(|row| row.icon)
                .unwrap_or_else(|| panic!("missing tool row {label}"))
        };
        let rail_icon = |item: RailItem| item.icon();

        assert_ne!(Icon::File, Icon::Folder, "Open and Files");
        assert_ne!(Icon::File, Icon::Properties, "Open and Document properties");
        assert_ne!(
            Icon::Folder,
            Icon::Properties,
            "Files and Document properties"
        );
        assert_eq!(icon("Document properties"), Icon::Properties);
        assert_eq!(rail_icon(RailItem::Files), Icon::Folder);

        let fill = icon("Fill & Sign");
        let place = icon("Place signature");
        let request = icon("Request signature");
        assert_ne!(fill, place, "Fill & Sign and Place signature");
        assert_ne!(fill, request, "Fill & Sign and Request signature");
        assert_ne!(place, request, "Place signature and Request signature");

        assert_ne!(icon("Protect PDF"), icon("Redact"), "Protect and Redact");
    }

    /// The other feature buttons keep their labels and paint no new tooltip.
    #[test]
    fn other_command_bar_features_keep_their_labels() {
        let labels: Vec<&str> = command_bar_features(Capabilities::available())
            .iter()
            .map(|button| button.label)
            .collect();
        assert_eq!(
            labels,
            vec![
                "Edit",
                "Comment",
                "Highlight",
                "Request signature",
                "Organize",
                "Export",
                "AI Assistant",
            ]
        );
        assert!(
            command_bar_features(Capabilities::available())
                .iter()
                .filter(|button| button.label != "Request signature")
                .all(|button| button.hover_text.is_none())
        );
    }
}
