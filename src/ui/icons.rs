use rune::Icon;

use crate::core::models::ArtifactKind;

pub static SPARKLES: Icon = Icon {
    name: "mc-sparkles",
    view: 16.0,
    body: r#"<path d="M8 1.5L9.4 5.6L13.5 7L9.4 8.4L8 12.5L6.6 8.4L2.5 7L6.6 5.6L8 1.5Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/><path d="M12.5 10.5L13.1 12.1L14.7 12.7L13.1 13.3L12.5 14.9L11.9 13.3L10.3 12.7L11.9 12.1L12.5 10.5Z" fill="currentColor"/>"#,
};

pub static FOLDER: Icon = Icon {
    name: "mc-folder",
    view: 16.0,
    body: r#"<path d="M2 4.25C2 3.56 2.56 3 3.25 3H6.3L7.7 4.6H12.75C13.44 4.6 14 5.16 14 5.85V11.75C14 12.44 13.44 13 12.75 13H3.25C2.56 13 2 12.44 2 11.75V4.25Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/>"#,
};

pub static WRENCH: Icon = Icon {
    name: "mc-wrench",
    view: 16.0,
    body: r#"<path d="M10.8 2.4A3.4 3.4 0 0 0 7.1 6.7L3.1 10.7A1.5 1.5 0 1 0 5.2 12.8L9.2 8.8A3.4 3.4 0 0 0 13.5 5.1L11.5 7.1L9.6 6.4L8.9 4.5L10.8 2.4Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/>"#,
};

pub static CHECKLIST: Icon = Icon {
    name: "mc-checklist",
    view: 16.0,
    body: r#"<path d="M2.5 4.5L4 6L6.5 3.5M2.5 10.5L4 12L6.5 9.5M8.5 5H13.5M8.5 11H13.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static CLEAR_CIRCLE: Icon = Icon {
    name: "mc-clear-circle",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="1.25"/><path d="M5.75 5.75L10.25 10.25M10.25 5.75L5.75 10.25" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>"#,
};

pub static LOG_LIST: Icon = Icon {
    name: "mc-log-list",
    view: 16.0,
    body: r#"<rect x="2" y="2.5" width="12" height="11" rx="2" stroke="currentColor" stroke-width="1.25"/><path d="M5 6H11M5 8.5H11M5 11H8.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>"#,
};

pub static REFRESH: Icon = Icon {
    name: "mc-refresh",
    view: 16.0,
    body: r#"<path d="M13 8A5 5 0 1 1 11.4 4.3" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><path d="M11.6 2.2V4.7H9.1" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static SETTINGS: Icon = Icon {
    name: "mc-settings",
    view: 16.0,
    body: r#"<path d="M6.6 2.1L6.2 3.6A4.7 4.7 0 0 0 4.9 4.3L3.4 3.8L2.0 6.2L3.2 7.2A4.8 4.8 0 0 0 3.2 8.8L2.0 9.8L3.4 12.2L4.9 11.7A4.7 4.7 0 0 0 6.2 12.4L6.6 13.9H9.4L9.8 12.4A4.7 4.7 0 0 0 11.1 11.7L12.6 12.2L14.0 9.8L12.8 8.8A4.8 4.8 0 0 0 12.8 7.2L14.0 6.2L12.6 3.8L11.1 4.3A4.7 4.7 0 0 0 9.8 3.6L9.4 2.1H6.6Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><circle cx="8" cy="8" r="2.1" stroke="currentColor" stroke-width="1.2"/>"#,
};

pub static SORT: Icon = Icon {
    name: "mc-sort",
    view: 16.0,
    body: r#"<path d="M2.5 4.5H13.5M4.5 8H11.5M6.5 11.5H9.5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/>"#,
};

pub static PIN: Icon = Icon {
    name: "mc-pin",
    view: 16.0,
    body: r#"<path d="M9.8 2.4L13.6 6.2L12.2 7.6L11.2 7.1L8.5 9.8L8.9 11.3L7.7 12.5L5.4 10.2L2.5 13.5L5.8 10.6L3.5 8.3L4.7 7.1L6.2 7.5L8.9 4.8L8.4 3.8L9.8 2.4Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#,
};

pub static PIN_FILLED: Icon = Icon {
    name: "mc-pin-filled",
    view: 16.0,
    body: r#"<path d="M9.8 2.4L13.6 6.2L12.2 7.6L11.2 7.1L8.5 9.8L8.9 11.3L7.7 12.5L5.4 10.2L2.5 13.5L5.8 10.6L3.5 8.3L4.7 7.1L6.2 7.5L8.9 4.8L8.4 3.8L9.8 2.4Z" fill="currentColor" stroke="currentColor" stroke-width="1" stroke-linejoin="round"/>"#,
};

pub static EXTERNAL: Icon = Icon {
    name: "mc-external",
    view: 16.0,
    body: r#"<path d="M9.5 2.5H13.5V6.5M13.5 2.5L7.5 8.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/><path d="M12.5 9.5V12.25C12.5 12.94 11.94 13.5 11.25 13.5H3.75C3.06 13.5 2.5 12.94 2.5 12.25V4.75C2.5 4.06 3.06 3.5 3.75 3.5H6.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>"#,
};

pub static PACKAGE: Icon = Icon {
    name: "mc-package",
    view: 16.0,
    body: r#"<path d="M8 2L13.2 5V11L8 14L2.8 11V5L8 2Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M2.8 5L8 8L13.2 5M8 8V14" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#,
};

pub static COG: Icon = Icon {
    name: "mc-cog",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="2.5" stroke="currentColor" stroke-width="1.25"/><circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.25" stroke-dasharray="2.4 2"/>"#,
};

pub static PHONE: Icon = Icon {
    name: "mc-phone",
    view: 16.0,
    body: r#"<rect x="4.25" y="2" width="7.5" height="12" rx="1.6" stroke="currentColor" stroke-width="1.25"/><path d="M7 11.5H9" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>"#,
};

pub static BOLT: Icon = Icon {
    name: "mc-bolt",
    view: 16.0,
    body: r#"<path d="M9.2 1.8L3.8 8.8H7.9L6.8 14.2L12.2 7.2H8.1L9.2 1.8Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#,
};

pub static TERMINAL: Icon = Icon {
    name: "mc-terminal",
    view: 16.0,
    body: r#"<rect x="2" y="3" width="12" height="10" rx="1.8" stroke="currentColor" stroke-width="1.25"/><path d="M4.8 6.5L7 8.2L4.8 9.9M8.4 9.9H11.2" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static PLUS: Icon = Icon {
    name: "mc-plus",
    view: 16.0,
    body: r#"<path d="M8 3.2V12.8M3.2 8H12.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};

pub static MINUS: Icon = Icon {
    name: "mc-minus",
    view: 16.0,
    body: r#"<path d="M3.2 8H12.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};

pub static CHEVRON_RIGHT: Icon = Icon {
    name: "mc-chevron-right",
    view: 16.0,
    body: r#"<path d="M6 4L10 8L6 12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static CHEVRON_DOWN: Icon = Icon {
    name: "mc-chevron-down",
    view: 16.0,
    body: r#"<path d="M4 6L8 10L12 6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static CHECK_CIRCLE: Icon = Icon {
    name: "mc-check-circle",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="1.3"/><path d="M5.4 8.2L7.2 10L10.8 6.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static WARNING: Icon = Icon {
    name: "mc-warning",
    view: 16.0,
    body: r#"<path d="M8 2.3L14 13.2H2L8 2.3Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/><path d="M8 6.4V9.3M8 11.2V11.4" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"/>"#,
};

pub static TRASH: Icon = Icon {
    name: "mc-trash",
    view: 16.0,
    body: r#"<path d="M3 4.5H13M6 4.5V3.1C6 2.77 6.27 2.5 6.6 2.5H9.4C9.73 2.5 10 2.77 10 3.1V4.5M4.5 4.5L5.1 12.6C5.15 13.11 5.58 13.5 6.1 13.5H9.9C10.42 13.5 10.85 13.11 10.9 12.6L11.5 4.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub fn artifact_icon(kind: ArtifactKind) -> &'static Icon {
    match kind {
        ArtifactKind::Javascript => &PACKAGE,
        ArtifactKind::Rust => &COG,
        ArtifactKind::Android => &PHONE,
        ArtifactKind::Swift => &BOLT,
        ArtifactKind::Python => &TERMINAL,
    }
}
