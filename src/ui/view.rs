use rune::tok::{self, motion, space};
use rune::{
    Color, Cx, El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, text,
};
use rune_kit::{
    Badge, BadgeVariant, Button, ButtonVariant, Checkbox, CheckboxColors, ControlSize, Dialog,
    Divider, IconButton, IconButtonVariant, Kit, Progress, SegmentedControl, Spinner, Switch,
    TextInput, glyphs,
};

use crate::core::cleaner::open_trash;
use crate::core::config::{abbreviate_home, suggested_watched_folders};
use crate::core::models::{
    CleanMode, NotificationSchedule, RepoGroup, SystemCleanupItem, format_bytes,
};
use crate::core::scheduler::scheduler_backend_name;
use crate::core::updater::{InstallChannel, RELEASES_LATEST_URL, current_version};
use crate::ui::icons;
use crate::ui::state::{ActiveModal, AppState, ThresholdField, TriState, UpdateStatus};

struct Palette {
    dark: bool,
    bg: Color,
    card_bg: Color,
    card_border: Color,
    row_hover: Color,
    divider: Color,
    pill_bg: Color,
    text: Color,
    text_secondary: Color,
    text_muted: Color,
    accent: Color,
    amber: Color,
    green: Color,
    red: Color,
}

impl Palette {
    fn for_mode(dark: bool) -> Self {
        let t = tok::theme(dark);
        if dark {
            Self {
                dark,
                bg: Color::srgb_u8(22, 24, 28),
                card_bg: Color::srgba_u8(32, 35, 41, 240),
                card_border: Color::srgba_u8(255, 255, 255, 24),
                row_hover: Color::srgba_u8(255, 255, 255, 12),
                divider: Color::srgba_u8(255, 255, 255, 18),
                pill_bg: Color::srgba_u8(255, 255, 255, 20),
                text: t.text,
                text_secondary: t.text_secondary,
                text_muted: Color::srgb_u8(152, 160, 174),
                accent: Color::srgb_u8(64, 152, 255),
                amber: Color::srgb_u8(249, 166, 56),
                green: Color::srgb_u8(76, 209, 122),
                red: Color::srgb_u8(245, 97, 97),
            }
        } else {
            Self {
                dark,
                bg: Color::srgb_u8(243, 245, 249),
                card_bg: Color::srgba_u8(255, 255, 255, 248),
                card_border: Color::srgba_u8(15, 23, 42, 24),
                row_hover: Color::srgba_u8(15, 23, 42, 9),
                divider: Color::srgba_u8(15, 23, 42, 18),
                pill_bg: Color::srgba_u8(15, 23, 42, 16),
                text: t.text,
                text_secondary: t.text_secondary,
                text_muted: Color::srgb_u8(115, 123, 138),
                accent: Color::srgb_u8(14, 116, 245),
                amber: Color::srgb_u8(214, 115, 10),
                green: Color::srgb_u8(28, 148, 76),
                red: Color::srgb_u8(210, 46, 52),
            }
        }
    }

    fn kit(&self) -> Kit {
        let mut k = Kit::neutral(self.dark);
        k.c.bg_accent = self.accent;
        k.c.border_focus = self.accent;
        let base_cb = CheckboxColors::kit(&k);
        k.metrics.checkbox = Some(CheckboxColors {
            fill: self.accent,
            border: self.accent,
            mark: Color::WHITE,
            radius: 4.5,
            ..base_cb
        });
        k
    }
}

fn sans(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn mono(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).mono()
}

fn tabular(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).features("'tnum' 1")
}

pub fn handle_key(s: &mut AppState, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key == Key::Escape {
        if matches!(s.active_modal, Some(ActiveModal::Settings)) {
            s.close_settings();
            return true;
        }
        if matches!(s.active_modal, Some(ActiveModal::Update)) {
            s.close_update_modal();
            return true;
        }
        if s.active_modal.is_some() {
            s.active_modal = None;
            return true;
        }
        if s.is_search_expanded {
            s.search_edit = TextEdit::new("");
            s.is_search_expanded = false;
            return true;
        }
        return false;
    }

    if event.is_command('f') {
        if s.active_modal.is_none() {
            s.is_search_expanded = true;
            tx.focus("repo-search-input", true);
            return true;
        }
    } else if event.is_command(',') {
        match s.active_modal {
            Some(ActiveModal::Settings) => s.close_settings(),
            None => s.active_modal = Some(ActiveModal::Settings),
            Some(_) => {}
        }
        return true;
    } else if event.is_command('r') {
        if s.active_modal.is_none()
            && !s.is_scanning
            && !s.is_cleaning
            && !s.config.watched_folders.is_empty()
        {
            s.scan_now();
        }
        return true;
    } else if event.is_command('a') {
        if s.active_modal.is_none() && !s.is_search_expanded {
            s.toggle_all_targets_selection();
            return true;
        }
    } else if event.mods.cmd && matches!(event.key, Key::Backspace | Key::Delete) {
        if s.active_modal.is_none()
            && !s.is_search_expanded
            && s.has_selection()
            && !s.is_cleaning
            && !s.is_scanning
        {
            s.active_modal = Some(ActiveModal::ConfirmClean);
            return true;
        }
    } else if s.active_modal.is_none()
        && !s.is_search_expanded
        && !event.mods.cmd
        && !event.mods.ctrl
        && !event.mods.alt
    {
        match &event.key {
            Key::Down => {
                s.move_focus(1);
                return true;
            }
            Key::Up => {
                s.move_focus(-1);
                return true;
            }
            Key::Right => {
                s.set_focused_repo_expanded(true);
                return true;
            }
            Key::Left => {
                s.set_focused_repo_expanded(false);
                return true;
            }
            Key::Text(ch) if ch == " " && s.focused_repo_id.is_some() => {
                s.toggle_focused_repo_selection();
                return true;
            }
            _ => {}
        }
    }
    false
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let p = Palette::for_mode(cx.system_dark());
    let k = p.kit();
    let mut overlays = Vec::new();

    let header = toolbar(s, &p, &k, cx.chrome_insets());
    let tree_scroll = cleanup_targets(s, &p, &k);
    let footer = cleanup_footer(s, &p, &k);

    build_confirm_clean_dialog(s, &p, &k, &mut overlays);
    build_settings_dialog(s, &p, &k, &mut overlays);
    build_update_dialog(s, &p, &k, &mut overlays);
    build_exclude_confirm_dialog(s, &p, &k, &mut overlays);
    build_exclude_error_dialog(s, &p, &k, &mut overlays);

    let window = col()
        .key("window")
        .role("window")
        .w_full()
        .h_full()
        .fill(p.bg)
        .child(header)
        .child(tree_scroll)
        .child(thin_divider(&p, 0.0))
        .child(footer);

    rune_kit::root(window, overlays)
}

fn toolbar(s: &AppState, p: &Palette, k: &Kit, insets: rune::ChromeInsets) -> El {
    let leading = insets.leading + 20.0;
    let trailing = insets.trailing + 20.0;

    let title_block = col()
        .key("title-block")
        .gap(1.0)
        .child(
            text("MacClean")
                .key("app-title")
                .font(sans(16.0, 600.0))
                .color(p.text),
        )
        .child(
            text(s.status_message.as_str())
                .key("status-subtitle")
                .font(sans(11.5, 400.0))
                .color(p.text_secondary),
        );

    let search_widget = if s.is_search_expanded {
        row()
            .key("search-expanded")
            .h(30.0)
            .px(8.0)
            .center_y()
            .gap(6.0)
            .radius(15.0)
            .fill(p.card_bg)
            .border(1.0, p.card_border)
            .child(icon(&glyphs::SEARCH, 13.0).color(p.text_secondary))
            .child(
                el().key("search-input-wrap").w(165.0).child(
                    TextInput::new(&s.search_edit)
                        .label("Filter repositories")
                        .placeholder("Filter repos...")
                        .plain()
                        .on_edit(|s: &mut AppState| &mut s.search_edit)
                        .build(k)
                        .key("repo-search-input"),
                ),
            )
            .child(
                IconButton::new(&glyphs::CIRCLE_X)
                    .label("Clear and close search")
                    .variant(IconButtonVariant::Ghost)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut AppState| {
                        s.search_edit = TextEdit::new("");
                        s.is_search_expanded = false;
                    })
                    .build(k)
                    .key("search-clear"),
            )
    } else {
        toolbar_icon_button(
            p,
            k,
            "search-open",
            "Search repos",
            &glyphs::SEARCH,
            false,
            |s: &mut AppState, tx: &mut Tx| {
                s.is_search_expanded = true;
                tx.focus("repo-search-input", true);
            },
        )
    };

    let rescan_disabled = s.is_scanning || s.is_cleaning || s.config.watched_folders.is_empty();
    let rescan_btn = if s.is_scanning || s.is_cleaning {
        row()
            .key("btn-rescan-busy")
            .h(30.0)
            .px(10.0)
            .center_y()
            .gap(6.0)
            .radius(15.0)
            .fill(p.card_bg)
            .border(1.0, p.card_border)
            .child(Spinner::new().size(13.0).color(p.accent).build(k))
            .child(
                Button::new("Cancel")
                    .variant(ButtonVariant::GhostMuted)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut AppState| s.cancel_active_operation())
                    .build(k)
                    .key("btn-cancel-op"),
            )
    } else {
        toolbar_icon_button(
            p,
            k,
            "btn-rescan",
            "Rescan watched folders",
            &icons::REFRESH,
            rescan_disabled,
            |s: &mut AppState, _| s.scan_now(),
        )
    };

    let settings_btn = toolbar_icon_button(
        p,
        k,
        "btn-settings",
        if cfg!(target_os = "macos") {
            "Settings (⌘,)"
        } else {
            "Settings (Ctrl+,)"
        },
        &icons::SETTINGS,
        false,
        |s: &mut AppState, _| s.active_modal = Some(ActiveModal::Settings),
    );

    let mut actions = row().key("toolbar-actions").center_y().gap(7.0);
    if let Some(update_pill) = toolbar_update_button(s, p, k) {
        actions = actions.child(update_pill);
    }
    let actions = actions
        .child(search_widget)
        .child(rescan_btn)
        .child(settings_btn);

    row()
        .key("toolbar")
        .w_full()
        .h(56.0)
        .pl(leading)
        .pr(trailing)
        .center_y()
        .justify_between()
        .window_drag()
        .child(title_block)
        .child(actions)
}

fn toolbar_update_button(s: &AppState, p: &Palette, k: &Kit) -> Option<El> {
    if !s.should_show_toolbar_update_button() {
        return None;
    }

    match &s.update_status {
        UpdateStatus::Available(release) => {
            let label = if s.can_self_install_update() {
                format!("Update v{}", release.version)
            } else {
                format!("v{} available", release.version)
            };
            Some(
                row()
                    .key("btn-update-available")
                    .role("button")
                    .label(label.clone())
                    .focusable(true)
                    .h(30.0)
                    .px(10.0)
                    .center_y()
                    .gap(6.0)
                    .radius(15.0)
                    .fill(p.accent.alpha(0.14))
                    .border(1.0, p.accent.alpha(0.38))
                    .hover(p.accent.alpha(0.22))
                    .on_press(|s: &mut AppState| s.open_update_modal())
                    .child(icon(&icons::ARROW_UP_CIRCLE, 13.5).color(p.accent))
                    .child(text(label).font(sans(12.0, 600.0)).color(p.accent)),
            )
        }
        UpdateStatus::Downloading { .. }
        | UpdateStatus::Verifying(_)
        | UpdateStatus::Installing(_) => {
            let label = match &s.update_status {
                UpdateStatus::Downloading { .. } => "Updating...",
                UpdateStatus::Verifying(_) => "Verifying...",
                UpdateStatus::Installing(_) => "Installing...",
                _ => "Updating...",
            };
            Some(
                row()
                    .key("btn-update-progress")
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .h(30.0)
                    .px(10.0)
                    .center_y()
                    .gap(6.0)
                    .radius(15.0)
                    .fill(p.card_bg)
                    .border(1.0, p.card_border)
                    .hover(p.row_hover)
                    .on_press(|s: &mut AppState| s.open_update_modal())
                    .child(Spinner::new().size(12.0).color(p.accent).build(k))
                    .child(text(label).font(sans(12.0, 500.0)).color(p.text)),
            )
        }
        UpdateStatus::OpenedInstaller { .. } => Some(
            row()
                .key("btn-update-available")
                .role("button")
                .label("Installer ready")
                .focusable(true)
                .h(30.0)
                .px(10.0)
                .center_y()
                .gap(6.0)
                .radius(15.0)
                .fill(p.green.alpha(0.14))
                .border(1.0, p.green.alpha(0.38))
                .hover(p.green.alpha(0.22))
                .on_press(|s: &mut AppState| s.open_update_modal())
                .child(icon(&icons::CHECK_CIRCLE, 13.5).color(p.green))
                .child(
                    text("Installer ready")
                        .font(sans(12.0, 600.0))
                        .color(p.green),
                ),
        ),
        _ => None,
    }
}

fn toolbar_icon_button(
    p: &Palette,
    k: &Kit,
    key: &'static str,
    help: impl Into<String>,
    glyph: &'static rune::Icon,
    disabled: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let label = help.into();
    el().key(format!("{key}-pill"))
        .size(30.0, 30.0)
        .center()
        .radius(15.0)
        .fill(p.card_bg)
        .border(1.0, p.card_border)
        .child(
            IconButton::new(glyph)
                .label(label.clone())
                .help(label)
                .variant(IconButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .disabled(disabled)
                .on_press(on_press)
                .build(k)
                .key(key),
        )
}

fn cleanup_targets(s: &AppState, p: &Palette, k: &Kit) -> El {
    let filtered = s.filtered_repos();
    let filtered_total = s.filtered_repos_total_bytes();
    let sys_total = s.system_total_bytes();
    let has_available_sys = s.system_items.iter().any(|i| i.is_available);

    let root_row = row()
        .key("root-header")
        .w_full()
        .px(14.0)
        .py(12.0)
        .center_y()
        .gap(10.0)
        .hover(p.row_hover)
        .on_press(|s: &mut AppState| s.is_root_expanded = !s.is_root_expanded)
        .child(disclosure_chevron(
            p,
            "root-chevron",
            s.is_root_expanded,
            |s: &mut AppState| s.is_root_expanded = !s.is_root_expanded,
        ))
        .child(tri_checkbox(
            k,
            "root-checkbox",
            "Select all cleanup targets",
            s.root_checkbox_state(),
            filtered.is_empty() && !has_available_sys,
            |s: &mut AppState| s.toggle_all_targets_selection(),
        ))
        .child(icon(&icons::SPARKLES, 15.0).color(p.accent))
        .child(
            text("All Cleanup Targets")
                .key("root-title")
                .font(sans(14.0, 600.0))
                .color(p.text),
        )
        .child(el().grow(1.0))
        .child(
            text(format_bytes(filtered_total + sys_total))
                .key("root-total")
                .font(tabular(13.0, 600.0))
                .color(p.text_secondary),
        );

    let mut card = col()
        .key("targets-card")
        .w_full()
        .radius(14.0)
        .fill(p.card_bg)
        .border(1.0, p.card_border)
        .clip_rounded(14.0)
        .child(root_row);

    if s.is_root_expanded {
        card = card
            .child(thin_divider(p, 0.0))
            .child(repositories_section(s, p, k, &filtered, filtered_total))
            .child(thin_divider(p, 32.0))
            .child(system_section(s, p, k, sys_total, has_available_sys));
    }

    let mut viewport = col()
        .key("targets-scroll-viewport")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(ScrollSpec::default())
        .px(20.0)
        .pt(4.0)
        .pb(16.0)
        .gap(10.0);

    if s.is_disk_space_low() && !s.low_disk_banner_dismissed {
        viewport = viewport.child(low_disk_banner(s, p, k));
    }

    viewport = viewport.child(card);

    rune_kit::scroll_bar(k, "targets-scroll-area", "targets-scrollbar", viewport)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
}

fn low_disk_banner(s: &AppState, p: &Palette, k: &Kit) -> El {
    let free = s
        .disk_space
        .map(|ds| format_bytes(ds.available_bytes))
        .unwrap_or_default();
    let thresh = s.config.notifications.low_disk_threshold_gb;
    let reclaimable = s.total_reclaimable_stale_bytes();
    let msg = if reclaimable > 0 {
        format!(
            "Low disk space: {free} free (below {thresh} GB threshold). {} stale ready to clean.",
            format_bytes(reclaimable)
        )
    } else {
        format!("Low disk space: {free} free (below {thresh} GB threshold).")
    };

    row()
        .key("low-disk-banner")
        .w_full()
        .px(12.0)
        .py(9.0)
        .center_y()
        .gap(10.0)
        .radius(10.0)
        .fill(p.amber.alpha(0.12))
        .border(1.0, p.amber.alpha(0.32))
        .child(icon(&icons::WARNING, 15.0).color(p.amber))
        .child(
            text(msg)
                .font(sans(12.0, 500.0))
                .color(p.text)
                .wrap()
                .grow(1.0),
        )
        .child(
            Button::new("Configure")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut AppState| s.active_modal = Some(ActiveModal::Settings))
                .build(k)
                .key("low-disk-configure"),
        )
        .child(
            IconButton::new(&glyphs::CIRCLE_X)
                .label("Dismiss low disk warning")
                .variant(IconButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut AppState| s.low_disk_banner_dismissed = true)
                .build(k)
                .key("low-disk-dismiss"),
        )
}

fn repositories_section(
    s: &AppState,
    p: &Palette,
    k: &Kit,
    filtered: &[&RepoGroup],
    filtered_total: u64,
) -> El {
    let filter_labels = ["Stale", "All"];
    let filter_idx = if s.config.show_stale_only {
        Some(0)
    } else {
        Some(1)
    };
    let filter_toggle = SegmentedControl::new(&filter_labels, filter_idx)
        .key("filter-stale-segmented")
        .label("Filter stale repositories")
        .fit()
        .on_pick(|s: &mut AppState, idx: usize, _: &mut Tx| {
            let stale_only = idx == 0;
            if s.config.show_stale_only != stale_only {
                s.config.show_stale_only = stale_only;
                s.save_config();
            }
        })
        .build(k);

    let sort_btn = Button::new(s.repo_sort.label())
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .leading_with(|ink| icon(&icons::SORT, 12.0).color(ink))
        .help("Cycle repository sort order (Largest / Oldest / Name)")
        .on_press(|s: &mut AppState| s.cycle_repo_sort())
        .build(k)
        .key("btn-repo-sort");

    let all_expanded = s.are_all_filtered_repos_expanded();
    let expand_all_btn = Button::new(if all_expanded { "Collapse" } else { "Expand" })
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .help(if all_expanded {
            "Collapse all repositories"
        } else {
            "Expand all repositories"
        })
        .disabled(filtered.is_empty())
        .on_press(|s: &mut AppState| s.toggle_expand_all_repos())
        .build(k)
        .key("btn-expand-all");

    let header = row()
        .key("repos-header")
        .w_full()
        .pl(32.0)
        .pr(14.0)
        .py(9.0)
        .center_y()
        .gap(10.0)
        .hover(p.row_hover)
        .on_press(|s: &mut AppState| s.is_repos_section_expanded = !s.is_repos_section_expanded)
        .child(disclosure_chevron(
            p,
            "repos-chevron",
            s.is_repos_section_expanded,
            |s: &mut AppState| s.is_repos_section_expanded = !s.is_repos_section_expanded,
        ))
        .child(tri_checkbox(
            k,
            "repos-checkbox",
            "Select all repositories",
            s.repositories_checkbox_state(),
            filtered.is_empty(),
            |s: &mut AppState| s.toggle_all_filtered_repos_selection(),
        ))
        .child(icon(&icons::FOLDER, 14.0).color(p.accent))
        .child(text("Repositories").font(sans(13.5, 600.0)).color(p.text))
        .child(count_pill(p, filtered.len()))
        .child(el().grow(1.0))
        .child(filter_toggle)
        .child(sort_btn)
        .child(expand_all_btn)
        .child(
            el().min_w(68.0).justify_end().child(
                text(format_bytes(filtered_total))
                    .font(tabular(12.5, 500.0))
                    .color(p.text_secondary),
            ),
        );

    let mut section = col().key("repos-section").w_full().child(header);

    if s.is_repos_section_expanded {
        if filtered.is_empty() {
            section = section.child(empty_repos_view(s, p, k));
        } else {
            let now = s.now();
            let max_repo_bytes = filtered
                .iter()
                .map(|r| r.total_size_bytes())
                .max()
                .unwrap_or(1)
                .max(1);
            let last_idx = filtered.len().saturating_sub(1);
            for (idx, repo) in filtered.iter().enumerate() {
                section = section.child(repo_row(s, p, k, repo, now, max_repo_bytes));
                if idx < last_idx {
                    section = section.child(thin_divider(p, 50.0));
                }
            }
        }
    }

    section
}

fn repo_row(
    s: &AppState,
    p: &Palette,
    k: &Kit,
    repo: &RepoGroup,
    now: std::time::SystemTime,
    max_repo_bytes: u64,
) -> El {
    let is_expanded = s.is_repo_expanded(&repo.id);
    let repo_id_expand = repo.id.clone();
    let repo_id_chevron = repo.id.clone();
    let repo_id_check = repo.id.clone();
    let repo_id_pin = repo.id.clone();
    let repo_id_exclude = repo.id.clone();
    let days = repo.days_since_activity(now);
    let total_bytes = repo.total_size_bytes();
    let total_shared = repo.total_shared_clone_bytes();
    let selected_bytes = repo.selected_size_bytes();
    let has_stale = repo.has_stale_artifacts();

    let mut name_row = row().center_y().gap(6.0).child(
        text(repo.display_name.as_str())
            .font(sans(13.5, 500.0))
            .color(p.text),
    );
    if repo.is_pinned {
        name_row = name_row.child(
            Badge::new("Pinned")
                .colors(p.amber.alpha(0.16), p.amber, None)
                .build(k),
        );
    }
    if total_shared > 0 && !is_expanded {
        name_row = name_row.child(
            Badge::new(format!("+{} cloned", format_bytes(total_shared)))
                .variant(BadgeVariant::Neutral)
                .build(k),
        );
    }

    // When collapsed, surface unique ecosystem badges inline so users know what is inside.
    if !is_expanded {
        let mut seen_kinds = Vec::new();
        for art in &repo.artifacts {
            if !seen_kinds.contains(&art.kind) {
                seen_kinds.push(art.kind);
                name_row = name_row.child(
                    Badge::new(art.kind.display_name())
                        .colors(p.accent.alpha(0.12), p.accent, None)
                        .build(k),
                );
            }
        }
        if repo.artifacts.len() > 1 {
            name_row = name_row.child(
                text(format!("{} folders", repo.artifacts.len()))
                    .font(sans(11.0, 400.0))
                    .color(p.text_muted),
            );
        }
    }

    let info_col = col().min_w(0.0).gap(1.0).child(name_row).child(
        text(abbreviate_home(&repo.parent_path))
            .font(sans(11.5, 400.0))
            .color(p.text_muted),
    );

    let exclude_btn = IconButton::new(&glyphs::EYE_OFF)
        .label(format!("Never clean {}", repo.display_name))
        .help("Never clean (add .noclean file)")
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .disabled(s.is_scanning || s.is_cleaning)
        .on_press(move |s: &mut AppState| s.request_exclude_repo(&repo_id_exclude))
        .build(k)
        .key(format!("exclude-{}", repo.id));

    let (age_bg, age_fg) = if has_stale {
        (p.amber.alpha(0.14), p.amber)
    } else {
        (p.pill_bg, p.text_secondary)
    };
    let age_pill = el().px(8.0).py(2.5).radius(10.0).fill(age_bg).child(
        text(format!("{days}d ago"))
            .font(tabular(11.5, 500.0))
            .color(age_fg),
    );

    let bar_ratio = (total_bytes as f32 / max_repo_bytes as f32).clamp(0.04, 1.0);
    let size_bar = size_proportion_bar(
        p,
        bar_ratio,
        if has_stale { p.accent } else { p.text_muted },
    );

    let size_label = if selected_bytes > 0 && selected_bytes < total_bytes {
        format!(
            "{} / {}",
            format_bytes(selected_bytes),
            format_bytes(total_bytes)
        )
    } else {
        format_bytes(total_bytes)
    };

    let pin_icon = if repo.is_pinned {
        &icons::PIN_FILLED
    } else {
        &icons::PIN
    };
    let pin_btn = el()
        .key(format!("pin-{}", repo.id))
        .role("button")
        .label(if repo.is_pinned {
            "Unpin repo"
        } else {
            "Pin repo (never auto-select)"
        })
        .focusable(true)
        .size(24.0, 24.0)
        .center()
        .radius(6.0)
        .hover(p.row_hover)
        .on_press(move |s: &mut AppState| s.toggle_pin(&repo_id_pin))
        .child(icon(pin_icon, 12.5).color(if repo.is_pinned {
            p.amber
        } else {
            p.text_muted
        }));

    let is_focused = s.focused_repo_id.as_deref() == Some(repo.id.as_str());
    let mut header = row()
        .key(format!("repo-row-{}", repo.id))
        .w_full()
        .pl(50.0)
        .pr(14.0)
        .py(9.0)
        .center_y()
        .gap(10.0)
        .hover(p.row_hover)
        .on_press(move |s: &mut AppState| s.toggle_repo_expanded(&repo_id_expand));
    if is_focused {
        header = header.fill(p.accent.alpha(0.09));
    }
    let header = header
        .child(disclosure_chevron(
            p,
            format!("repo-chev-{}", repo.id),
            is_expanded,
            move |s: &mut AppState| s.toggle_repo_expanded(&repo_id_chevron),
        ))
        .child(tri_checkbox(
            k,
            format!("repo-cb-{}", repo.id),
            format!("Select all artifacts in {}", repo.display_name),
            AppState::repo_checkbox_state(repo),
            false,
            move |s: &mut AppState| s.toggle_repo_selection(&repo_id_check),
        ))
        .child(info_col)
        .child(el().grow(1.0))
        .child(age_pill)
        .child(size_bar)
        .child(
            el().min_w(72.0)
                .justify_end()
                .child(text(size_label).font(tabular(12.5, 500.0)).color(p.text)),
        )
        .child(exclude_btn)
        .child(pin_btn);

    let mut group = col()
        .key(format!("repo-group-{}", repo.id))
        .w_full()
        .child(header);

    if is_expanded {
        let mut leaves = col().w_full().pb(6.0);
        for art in &repo.artifacts {
            let repo_id_row = repo.id.clone();
            let art_id_row = art.id.clone();
            let repo_id_cb = repo.id.clone();
            let art_id_cb = art.id.clone();
            let reveal_path = art.path.clone();

            let mut leaf = row()
                .key(format!("artifact-{}", art.id))
                .w_full()
                .pl(96.0)
                .pr(14.0)
                .py(6.0)
                .center_y()
                .gap(9.0)
                .hover(p.row_hover)
                .on_press(move |s: &mut AppState| {
                    s.toggle_artifact_selection(&repo_id_row, &art_id_row)
                })
                .child(tri_checkbox(
                    k,
                    format!("art-cb-{}", art.id),
                    format!("Select {}", art.relative_path),
                    if art.is_selected {
                        TriState::Checked
                    } else {
                        TriState::Unchecked
                    },
                    false,
                    move |s: &mut AppState| s.toggle_artifact_selection(&repo_id_cb, &art_id_cb),
                ))
                .child(icon(icons::artifact_icon(art.kind), 13.0).color(p.text_secondary))
                .child(
                    text(art.relative_path.as_str())
                        .font(mono(12.5, 400.0))
                        .color(p.text),
                )
                .child(
                    Badge::new(art.kind.display_name())
                        .colors(p.accent.alpha(0.13), p.accent, None)
                        .build(k),
                );

            if !art.is_stale {
                leaf = leaf.child(
                    Badge::new("Recent")
                        .colors(p.green.alpha(0.15), p.green, None)
                        .build(k),
                );
            }
            if art.shared_clone_bytes > 0 {
                leaf = leaf.child(
                    Badge::new(format!(
                        "+{} APFS cloned",
                        format_bytes(art.shared_clone_bytes)
                    ))
                    .variant(BadgeVariant::Neutral)
                    .build(k),
                );
            }

            let reveal_label = if cfg!(target_os = "macos") {
                "Reveal in Finder"
            } else if cfg!(target_os = "windows") {
                "Reveal in Explorer"
            } else {
                "Reveal in File Manager"
            };

            let reveal_btn = IconButton::new(&icons::EXTERNAL)
                .label(reveal_label)
                .help(reveal_label)
                .variant(IconButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(move |_: &mut AppState, tx: &mut Tx| {
                    let _ = tx.reveal_path(&reveal_path);
                })
                .build(k)
                .key(format!("reveal-{}", art.id));

            leaf = leaf
                .child(el().grow(1.0))
                .child(
                    text(format_bytes(art.size_bytes))
                        .font(tabular(12.5, 400.0))
                        .color(p.text_secondary),
                )
                .child(reveal_btn);

            leaves = leaves.child(leaf);
        }
        group = group.child(leaves);
    }

    group
}

fn system_section(
    s: &AppState,
    p: &Palette,
    k: &Kit,
    sys_total: u64,
    has_available_sys: bool,
) -> El {
    let available = s.available_system_items();
    let available_count = available.len();

    let mut header = row()
        .key("system-header")
        .w_full()
        .pl(32.0)
        .pr(14.0)
        .py(10.0)
        .center_y()
        .gap(10.0)
        .hover(p.row_hover)
        .on_press(|s: &mut AppState| s.is_system_section_expanded = !s.is_system_section_expanded)
        .child(disclosure_chevron(
            p,
            "system-chevron",
            s.is_system_section_expanded,
            |s: &mut AppState| s.is_system_section_expanded = !s.is_system_section_expanded,
        ))
        .child(tri_checkbox(
            k,
            "system-checkbox",
            "Select all system cleanup tasks",
            s.system_checkbox_state(),
            !has_available_sys,
            |s: &mut AppState| s.toggle_all_system_items_selection(),
        ))
        .child(icon(&icons::WRENCH, 14.0).color(p.accent))
        .child(
            text("System & Package Managers")
                .font(sans(13.5, 600.0))
                .color(p.text),
        )
        .child(count_pill(p, available_count))
        .child(el().grow(1.0));

    if sys_total > 0 {
        header = header.child(
            text(format_bytes(sys_total))
                .font(tabular(12.5, 500.0))
                .color(p.text_secondary),
        );
    }

    let mut section = col().key("system-section").w_full().child(header);

    if s.is_system_section_expanded {
        if available.is_empty() {
            section = section.child(
                el().w_full().pl(78.0).pr(14.0).py(16.0).child(
                    text(if s.is_scanning {
                        "Checking package manager caches..."
                    } else {
                        "No package manager caches or cleanup tools detected."
                    })
                    .font(sans(12.0, 400.0))
                    .color(p.text_muted),
                ),
            );
        } else {
            let max_sys_bytes = available
                .iter()
                .filter_map(|i| i.estimated_size_bytes)
                .max()
                .unwrap_or(1)
                .max(1);
            let last_idx = available.len().saturating_sub(1);
            for (idx, item) in available.iter().enumerate() {
                section = section.child(system_item_row(p, k, item, max_sys_bytes));
                if idx < last_idx {
                    section = section.child(thin_divider(p, 78.0));
                }
            }
        }
    }

    section
}

fn system_item_row(p: &Palette, k: &Kit, item: &SystemCleanupItem, max_sys_bytes: u64) -> El {
    let kind_row = item.id;
    let kind_cb = item.id;
    let is_available = item.is_available;

    let mut title_row = row().center_y().gap(6.0).child(
        text(item.title.as_str())
            .font(sans(13.5, 500.0))
            .color(if is_available { p.text } else { p.text_muted }),
    );
    if item.id.is_cli_task() {
        title_row = title_row.child(
            Badge::new("CLI")
                .colors(p.amber.alpha(0.14), p.amber, None)
                .build(k),
        );
    }
    if item.shared_clone_bytes > 0 {
        title_row = title_row.child(
            Badge::new(format!(
                "+{} APFS cloned",
                format_bytes(item.shared_clone_bytes)
            ))
            .variant(BadgeVariant::Neutral)
            .build(k),
        );
    }

    let show_subtitle =
        !item.subtitle.is_empty() && !item.command_description.contains(item.subtitle.as_str());
    let mut detail_col = col().min_w(0.0).gap(2.0).child(title_row);
    if show_subtitle {
        detail_col = detail_col.child(
            text(item.subtitle.as_str())
                .font(sans(11.5, 400.0))
                .color(p.text_secondary),
        );
    }
    let detail_col = detail_col.child(
        text(item.command_description.as_str())
            .font(mono(11.0, 400.0))
            .color(if show_subtitle {
                p.text_muted
            } else {
                p.text_secondary
            }),
    );

    let mut r = row()
        .key(format!("sys-{}", item.id.id()))
        .w_full()
        .pl(78.0)
        .pr(14.0)
        .py(9.0)
        .center_y()
        .gap(10.0);

    if is_available {
        r = r
            .hover(p.row_hover)
            .on_press(move |s: &mut AppState| s.toggle_system_item(kind_row));
    }

    r = r
        .child(tri_checkbox(
            k,
            format!("sys-cb-{}", item.id.id()),
            format!("Select {}", item.title),
            if item.is_selected {
                TriState::Checked
            } else {
                TriState::Unchecked
            },
            !is_available,
            move |s: &mut AppState| s.toggle_system_item(kind_cb),
        ))
        .child(detail_col)
        .child(el().grow(1.0));

    if let Some(size) = item.estimated_size_bytes {
        let ratio = (size as f32 / max_sys_bytes as f32).clamp(0.04, 1.0);
        r = r.child(size_proportion_bar(p, ratio, p.accent)).child(
            el().min_w(72.0).justify_end().child(
                text(format_bytes(size))
                    .font(tabular(12.5, 500.0))
                    .color(p.text),
            ),
        );
    } else {
        r = r.child(
            text(if is_available {
                "CLI task"
            } else {
                "Unavailable"
            })
            .font(sans(11.5, 400.0))
            .color(p.text_muted),
        );
    }

    r
}

fn size_proportion_bar(p: &Palette, ratio: f32, fill: Color) -> El {
    let track_w = 48.0;
    let fill_w = (track_w * ratio).clamp(3.0, track_w);
    el().w(track_w)
        .h(4.0)
        .radius(2.0)
        .fill(p.pill_bg)
        .clip_rounded(2.0)
        .child(el().w(fill_w).h(4.0).radius(2.0).fill(fill))
}

fn empty_repos_view(s: &AppState, p: &Palette, k: &Kit) -> El {
    let headline = if s.is_scanning {
        "Scanning..."
    } else if s.config.watched_folders.is_empty() {
        "Choose folders to scan"
    } else if !s.search_query().trim().is_empty() {
        "No repositories match your filter"
    } else if s.config.show_stale_only && !s.repos.is_empty() {
        "All repositories are active"
    } else {
        "No matching build artifacts found"
    };

    let hint = if s.is_scanning {
        "Inspecting repositories and caches..."
    } else if s.config.watched_folders.is_empty() {
        "Pick a parent folder containing your repositories to start."
    } else if !s.search_query().trim().is_empty() {
        "Try clearing the search query."
    } else if s.config.show_stale_only && !s.repos.is_empty() {
        "Switch to All to inspect recently active repositories."
    } else {
        "Try adding another watched folder or rescanning."
    };

    let mut box_col = col()
        .key("empty-repos")
        .w_full()
        .py(28.0)
        .px(20.0)
        .center()
        .gap(8.0)
        .child(
            icon(
                if s.is_scanning {
                    &glyphs::SEARCH
                } else {
                    &icons::CHECK_CIRCLE
                },
                22.0,
            )
            .color(p.text_muted),
        )
        .child(text(headline).font(sans(13.5, 500.0)).color(p.text))
        .child(text(hint).font(sans(12.0, 400.0)).color(p.text_secondary));

    if !s.is_scanning {
        if s.config.watched_folders.is_empty() {
            let mut actions = row().center_y().gap(8.0).child(
                Button::new("Add Folder...")
                    .variant(ButtonVariant::Contrast)
                    .control_size(ControlSize::Small)
                    .leading_with(|ink| icon(&icons::PLUS, 13.0).color(ink))
                    .on_press(|s: &mut AppState, tx: &mut Tx| s.add_watched_folder_dialog(tx))
                    .build(k)
                    .key("empty-add-folder"),
            );
            for suggestion in suggested_watched_folders().into_iter().take(3) {
                let label = format!("+ {}", abbreviate_home(&suggestion));
                let path = suggestion.clone();
                actions = actions.child(
                    Button::new(label)
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .on_press(move |s: &mut AppState| s.add_watched_folder_path(path.clone()))
                        .build(k)
                        .key(format!("empty-suggest-{suggestion}")),
                );
            }
            box_col = box_col.child(actions);
        } else if !s.search_query().trim().is_empty() {
            box_col = box_col.child(
                Button::new("Clear filter")
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut AppState| {
                        s.search_edit = TextEdit::new("");
                        s.is_search_expanded = false;
                    })
                    .build(k)
                    .key("empty-clear-filter"),
            );
        } else if s.config.show_stale_only && !s.repos.is_empty() {
            box_col = box_col.child(
                Button::new(format!("Show all repositories ({})", s.repos.len()))
                    .variant(ButtonVariant::Outline)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut AppState| s.toggle_show_stale_only())
                    .build(k)
                    .key("empty-show-all"),
            );
        }
    }

    box_col
}

fn cleanup_footer(s: &AppState, p: &Palette, k: &Kit) -> El {
    let selected_count = s.selected_artifact_count() + s.selected_system_count();
    let selected_bytes = s.selected_bytes();
    let summary_text = if selected_count > 0 {
        format!(
            "{} selected ({} item{})",
            format_bytes(selected_bytes),
            selected_count,
            if selected_count == 1 { "" } else { "s" }
        )
    } else {
        format!("{} selected", format_bytes(0))
    };

    let clean_label = if s.is_cleaning {
        "Cleaning..."
    } else {
        "Clean selected"
    };
    let clean_disabled = !s.has_selection() || s.is_cleaning || s.is_scanning;

    let mode_toggle = el()
        .key("footer-mode-toggle")
        .role("button")
        .label("Toggle cleanup mode")
        .focusable(true)
        .on_press(|s: &mut AppState| {
            let next = match s.config.clean_mode {
                CleanMode::MoveToTrash => CleanMode::DeletePermanently,
                CleanMode::DeletePermanently => CleanMode::MoveToTrash,
            };
            s.set_clean_mode(next);
        })
        .child(
            Badge::new(s.config.clean_mode.display_name())
                .variant(if s.config.clean_mode == CleanMode::DeletePermanently {
                    BadgeVariant::Warning
                } else {
                    BadgeVariant::Neutral
                })
                .build(k),
        );

    let mut left_group = row()
        .center_y()
        .gap(10.0)
        .child(
            text(summary_text)
                .key("selected-summary")
                .font(tabular(14.0, 600.0))
                .color(p.text),
        )
        .child(mode_toggle);

    if let Some(ds) = s.disk_space {
        let disk_text = if s.config.clean_mode == CleanMode::DeletePermanently && selected_bytes > 0
        {
            format!(
                "{} -> {} free",
                format_bytes(ds.available_bytes),
                format_bytes(ds.available_bytes.saturating_add(selected_bytes))
            )
        } else {
            format!("{} free", format_bytes(ds.available_bytes))
        };
        let disk_color = if s.is_disk_space_low() {
            p.amber
        } else {
            p.text_muted
        };
        left_group = left_group.child(
            text(disk_text)
                .key("footer-disk-free")
                .font(tabular(
                    12.0,
                    if s.is_disk_space_low() { 500.0 } else { 400.0 },
                ))
                .color(disk_color),
        );
    }

    if s.config.notifications.enabled {
        let hint = match s.config.notifications.schedule {
            NotificationSchedule::Off => "· Low-disk alerts active",
            NotificationSchedule::Daily => "· Daily check active",
            NotificationSchedule::Weekly => "· Weekly check active",
            NotificationSchedule::Custom => "· Custom cron active",
        };
        left_group = left_group.child(
            text(hint)
                .key("footer-cron-hint")
                .font(sans(11.5, 400.0))
                .color(p.text_muted),
        );
    }

    let mut right_group = row().center_y().gap(8.0);
    if s.last_cleanup_trashed && !s.is_cleaning {
        right_group = right_group.child(
            Button::new(if cfg!(target_os = "windows") {
                "Open Recycle Bin"
            } else {
                "Open Trash"
            })
            .variant(ButtonVariant::Outline)
            .control_size(ControlSize::Regular)
            .on_press(|_: &mut AppState| {
                let _ = open_trash();
            })
            .build(k)
            .key("btn-open-trash"),
        );
    }

    right_group = right_group.child(
        Button::new(clean_label)
            .variant(if s.config.clean_mode == CleanMode::DeletePermanently {
                ButtonVariant::Danger
            } else {
                ButtonVariant::Contrast
            })
            .control_size(ControlSize::Regular)
            .leading_with(|ink| icon(&icons::TRASH, 14.0).color(ink))
            .help(s.config.clean_mode.display_name())
            .disabled(clean_disabled)
            .on_press(|s: &mut AppState| s.active_modal = Some(ActiveModal::ConfirmClean))
            .build(k)
            .key("btn-clean-selected"),
    );

    row()
        .key("footer")
        .w_full()
        .px(20.0)
        .py(14.0)
        .center_y()
        .justify_between()
        .child(left_group)
        .child(right_group)
}

fn build_confirm_clean_dialog(s: &AppState, p: &Palette, k: &Kit, overlays: &mut Vec<El>) {
    let selected_artifacts: Vec<_> = s
        .filtered_repos()
        .into_iter()
        .flat_map(|r| r.artifacts.iter().filter(|a| a.is_selected))
        .collect();
    let selected_system: Vec<_> = s
        .system_items
        .iter()
        .filter(|i| i.is_available && i.is_selected)
        .collect();

    let title = format!(
        "Clean {} folder(s) and {} system task(s)?",
        selected_artifacts.len(),
        selected_system.len()
    );
    let desc = format!(
        "Estimated size: {}. Mode: {}.",
        format_bytes(s.selected_bytes()),
        s.config.clean_mode.display_name()
    );

    let mut preview_list = col().w_full().gap(5.0);
    let mode_tag = if s.config.clean_mode == CleanMode::DeletePermanently {
        "Delete"
    } else {
        "Trash"
    };
    for art in selected_artifacts.iter().take(12) {
        preview_list = preview_list.child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    Badge::new(mode_tag)
                        .variant(if s.config.clean_mode == CleanMode::DeletePermanently {
                            BadgeVariant::Warning
                        } else {
                            BadgeVariant::Neutral
                        })
                        .build(k),
                )
                .child(
                    text(abbreviate_home(&art.path.to_string_lossy()))
                        .font(mono(11.5, 400.0))
                        .color(p.text),
                )
                .child(el().grow(1.0))
                .child(
                    text(format_bytes(art.size_bytes))
                        .font(tabular(11.5, 400.0))
                        .color(p.text_secondary),
                ),
        );
    }
    if selected_artifacts.len() > 12 {
        preview_list = preview_list.child(
            text(format!(
                "... and {} more folder(s)",
                selected_artifacts.len() - 12
            ))
            .font(sans(11.5, 400.0))
            .color(p.text_muted),
        );
    }
    for item in &selected_system {
        let is_cli = item.id.is_cli_task();
        preview_list = preview_list.child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    Badge::new(if is_cli { "CLI" } else { mode_tag })
                        .variant(
                            if is_cli || s.config.clean_mode == CleanMode::DeletePermanently {
                                BadgeVariant::Warning
                            } else {
                                BadgeVariant::Neutral
                            },
                        )
                        .build(k),
                )
                .child(
                    text(if is_cli {
                        item.command_description.as_str()
                    } else {
                        item.title.as_str()
                    })
                    .font(if is_cli {
                        mono(11.5, 400.0)
                    } else {
                        sans(12.0, 500.0)
                    })
                    .color(p.text),
                )
                .child(el().grow(1.0))
                .child(
                    text(
                        item.estimated_size_bytes
                            .map(format_bytes)
                            .unwrap_or_else(|| "CLI".into()),
                    )
                    .font(tabular(11.5, 400.0))
                    .color(p.text_secondary),
                ),
        );
    }

    let preview_box = col()
        .w_full()
        .px(10.0)
        .py(9.0)
        .radius(8.0)
        .fill(p.bg)
        .border(1.0, p.card_border)
        .child(preview_list);

    let footer = row()
        .w_full()
        .justify_end()
        .gap(space::S2)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Outline)
                .on_press(|s: &mut AppState| s.active_modal = None)
                .build(k)
                .key("confirm-clean-cancel"),
        )
        .child(
            Button::new(s.config.clean_mode.display_name())
                .variant(ButtonVariant::Danger)
                .on_press(|s: &mut AppState| s.clean_selected())
                .build(k)
                .key("confirm-clean-proceed"),
        );

    let shared_clone_bytes = s.selected_shared_clone_bytes();
    let mut confirm_body = col()
        .w_full()
        .gap(10.0)
        .child(preview_box)
        .child(
            text(if s.config.clean_mode == CleanMode::DeletePermanently {
                "Permanent deletion cannot be undone."
            } else {
                "Folders and directory caches move to Trash (empty Trash to reclaim disk space). CLI tasks run immediately."
            })
            .font(sans(12.0, 400.0))
            .color(p.text_secondary)
            .wrap(),
        );
    if shared_clone_bytes > 0 {
        confirm_body = confirm_body.child(
            text(format!(
                "Note: {} of selected data is shared via APFS copy-on-write clones and will only be freed once all clones (such as ~/.bun/install/cache or other repos) are also removed.",
                format_bytes(shared_clone_bytes)
            ))
            .font(sans(11.5, 400.0))
            .color(p.text_muted)
            .wrap(),
        );
    }

    Dialog::alert("confirm-clean-dialog", title)
        .open(matches!(s.active_modal, Some(ActiveModal::ConfirmClean)))
        .width(520.0)
        .fit()
        .body_padded(true)
        .description(desc)
        .child(confirm_body)
        .footer(footer)
        .on_close(|s: &mut AppState| s.active_modal = None)
        .build(k, overlays);
}

fn build_exclude_confirm_dialog(s: &AppState, p: &Palette, k: &Kit, overlays: &mut Vec<El>) {
    let path_str = match &s.active_modal {
        Some(ActiveModal::ExcludeConfirm(e)) => e.root_path.to_string_lossy().into_owned(),
        _ => String::new(),
    };

    let footer = row()
        .w_full()
        .justify_end()
        .gap(space::S2)
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Outline)
                .on_press(|s: &mut AppState| s.active_modal = None)
                .build(k)
                .key("exclude-cancel"),
        )
        .child(
            Button::new("Add .noclean")
                .variant(ButtonVariant::Contrast)
                .on_press(|s: &mut AppState| s.confirm_exclude_repo())
                .build(k)
                .key("exclude-confirm"),
        );

    Dialog::alert("exclude-confirm-dialog", "Never clean this repo?")
        .open(matches!(
            s.active_modal,
            Some(ActiveModal::ExcludeConfirm(_))
        ))
        .width(460.0)
        .fit()
        .body_padded(true)
        .child(
            text(format!(
                "MacClean will add an empty .noclean file to {path_str}. Git may show it as untracked. MacClean will skip this repo until you remove the file and scan again."
            ))
            .font(sans(13.0, 400.0))
            .color(p.text_secondary)
            .wrap(),
        )
        .footer(footer)
        .on_close(|s: &mut AppState| s.active_modal = None)
        .build(k, overlays);
}

fn build_exclude_error_dialog(s: &AppState, p: &Palette, k: &Kit, overlays: &mut Vec<El>) {
    let msg = match &s.active_modal {
        Some(ActiveModal::ExcludeError(msg)) => msg.clone(),
        _ => String::new(),
    };
    let footer = row().w_full().justify_end().child(
        Button::new("OK")
            .variant(ButtonVariant::Contrast)
            .on_press(|s: &mut AppState| s.active_modal = None)
            .build(k)
            .key("exclude-error-ok"),
    );

    Dialog::alert("exclude-error-dialog", "Couldn't add .noclean")
        .open(matches!(s.active_modal, Some(ActiveModal::ExcludeError(_))))
        .width(400.0)
        .fit()
        .body_padded(true)
        .child(text(msg).font(sans(13.0, 400.0)).color(p.red).wrap())
        .footer(footer)
        .on_close(|s: &mut AppState| s.active_modal = None)
        .build(k, overlays);
}

fn build_update_dialog(s: &AppState, p: &Palette, k: &Kit, overlays: &mut Vec<El>) {
    let is_open = matches!(s.active_modal, Some(ActiveModal::Update));
    let release = s.update_release();
    let title = match release {
        Some(r) => format!("MacClean v{} is available", r.version),
        None => "Software Update".to_string(),
    };
    let html_url = release
        .map(|r| r.html_url.clone())
        .unwrap_or_else(|| RELEASES_LATEST_URL.to_string());
    let can_install = s.can_self_install_update();

    let mut body = col().w_full().gap(12.0);

    if let Some(rel) = release {
        let header_badges = row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                Badge::new(format!("v{} -> v{}", current_version(), rel.version))
                    .colors(p.accent.alpha(0.14), p.accent, None)
                    .build(k),
            )
            .child(
                Badge::new(s.install_channel.display_name())
                    .variant(BadgeVariant::Neutral)
                    .build(k),
            );
        body = body.child(header_badges);

        let notes_box = col()
            .w_full()
            .px(12.0)
            .py(10.0)
            .radius(8.0)
            .fill(p.bg)
            .border(1.0, p.card_border)
            .gap(4.0)
            .child(
                text("Release notes")
                    .font(sans(11.5, 600.0))
                    .color(p.text_secondary),
            )
            .child(
                text(rel.body.as_str())
                    .font(sans(12.5, 400.0))
                    .color(p.text)
                    .wrap(),
            );
        body = body.child(notes_box);
    }

    match &s.update_status {
        UpdateStatus::Downloading {
            release,
            downloaded_bytes,
            total_bytes,
        } => {
            let fraction = total_bytes
                .filter(|&t| t > 0)
                .map(|t| (*downloaded_bytes as f32 / t as f32).clamp(0.0, 1.0));
            let asset_name = release
                .asset
                .as_ref()
                .map(|a| a.name.as_str())
                .unwrap_or("installer");
            let progress_label = match total_bytes {
                Some(total) if *total > 0 => format!(
                    "Downloading {asset_name} ({} / {})",
                    format_bytes(*downloaded_bytes),
                    format_bytes(*total)
                ),
                _ => format!(
                    "Downloading {asset_name} ({})",
                    format_bytes(*downloaded_bytes)
                ),
            };
            body = body.child(
                col()
                    .key("update-download-progress")
                    .w_full()
                    .gap(8.0)
                    .child(
                        text(progress_label)
                            .font(tabular(12.5, 500.0))
                            .color(p.text),
                    )
                    .child(
                        Progress::new(fraction)
                            .label("Downloading update")
                            .color(p.accent)
                            .track_color(p.pill_bg)
                            .height(6.0)
                            .build(k),
                    ),
            );
        }
        UpdateStatus::Verifying(_) => {
            body = body.child(
                row()
                    .key("update-verifying")
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(Spinner::new().size(14.0).color(p.accent).build(k))
                    .child(
                        text("Verifying SHA-256 checksum...")
                            .font(sans(12.5, 500.0))
                            .color(p.text),
                    ),
            );
        }
        UpdateStatus::Installing(_) => {
            body = body.child(
                row()
                    .key("update-installing")
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(Spinner::new().size(14.0).color(p.accent).build(k))
                    .child(
                        text("Installing update and restarting MacClean...")
                            .font(sans(12.5, 500.0))
                            .color(p.text),
                    ),
            );
        }
        UpdateStatus::OpenedInstaller { installer_path, .. } => {
            body = body.child(
                row()
                    .key("update-opened-installer")
                    .w_full()
                    .px(12.0)
                    .py(10.0)
                    .center_y()
                    .gap(8.0)
                    .radius(8.0)
                    .fill(p.green.alpha(0.12))
                    .border(1.0, p.green.alpha(0.32))
                    .child(icon(&icons::CHECK_CIRCLE, 15.0).color(p.green))
                    .child(
                        text(format!(
                            "Verified installer opened ({}). Finish installing from Finder.",
                            abbreviate_home(&installer_path.to_string_lossy())
                        ))
                        .font(sans(12.0, 500.0))
                        .color(p.text)
                        .wrap()
                        .grow(1.0),
                    ),
            );
        }
        UpdateStatus::Error { message, .. } => {
            body = body.child(
                row()
                    .key("update-error-box")
                    .w_full()
                    .px(12.0)
                    .py(10.0)
                    .center_y()
                    .gap(8.0)
                    .radius(8.0)
                    .fill(p.red.alpha(0.12))
                    .border(1.0, p.red.alpha(0.32))
                    .child(icon(&icons::WARNING, 15.0).color(p.red))
                    .child(
                        text(message.as_str())
                            .font(sans(12.0, 500.0))
                            .color(p.red)
                            .wrap()
                            .grow(1.0),
                    ),
            );
        }
        UpdateStatus::Available(rel) => {
            if can_install {
                let asset_summary = rel
                    .asset
                    .as_ref()
                    .map(|a| match a.size {
                        Some(sz) => format!("{} ({})", a.name, format_bytes(sz)),
                        None => a.name.clone(),
                    })
                    .unwrap_or_else(|| "installer".into());
                let verification = if s.install_channel == InstallChannel::MacOsApp {
                    "Ed25519 signature and SHA-256 checksum"
                } else {
                    "SHA-256 checksum"
                };
                body = body.child(
                    text(format!(
                        "MacClean will download {asset_summary}, verify its {verification}, and install the update."
                    ))
                    .font(sans(12.0, 400.0))
                    .color(p.text_secondary)
                    .wrap(),
                );
            } else if s.install_channel == InstallChannel::Nix {
                let copy_label = if s.update_copied_command {
                    "Copied"
                } else {
                    "Copy"
                };
                let (heading, instructions, command) = s.nix_update.instructions();
                let mut panel = col()
                    .key("update-nix-instructions")
                    .w_full()
                    .px(12.0)
                    .py(10.0)
                    .radius(8.0)
                    .fill(p.bg)
                    .border(1.0, p.card_border)
                    .gap(8.0)
                    .child(text(heading).font(sans(12.5, 600.0)).color(p.text))
                    .child(
                        text(instructions)
                            .font(sans(12.0, 400.0))
                            .color(p.text_secondary)
                            .wrap(),
                    );
                if s.nix_update == crate::core::nix_update::NixUpdate::Store {
                    panel = panel.child(
                        Button::new("Open Nix App Store")
                            .variant(ButtonVariant::Outline)
                            .control_size(ControlSize::Small)
                            .on_press(|s: &mut AppState| {
                                if let Err(error) = mac_app_updater::open_store_updates() {
                                    s.update_status = UpdateStatus::Error {
                                        release: s.update_release().cloned(),
                                        message: error.to_string(),
                                    };
                                }
                            })
                            .build(k)
                            .key("update-open-store"),
                    );
                }
                if let Some(cmd) = command {
                    let cmd_copy = cmd.clone();
                    panel = panel.child(
                        row()
                            .w_full()
                            .px(10.0)
                            .py(6.0)
                            .center_y()
                            .justify_between()
                            .gap(8.0)
                            .radius(6.0)
                            .fill(p.card_bg)
                            .border(1.0, p.card_border)
                            .child(text(cmd).wrap().font(mono(12.0, 500.0)).color(p.text))
                            .child(
                                Button::new(copy_label)
                                    .variant(ButtonVariant::Outline)
                                    .control_size(ControlSize::Small)
                                    .leading_with(|ink| icon(&icons::COPY, 12.0).color(ink))
                                    .on_press(move |s: &mut AppState, tx: &mut Tx| {
                                        tx.copy(cmd_copy.clone());
                                        s.update_copied_command = true;
                                    })
                                    .build(k)
                                    .key("update-copy-nix-cmd"),
                            ),
                    );
                }
                body = body.child(panel);
            } else if s.install_channel == InstallChannel::Flatpak {
                let bundle = rel
                    .asset
                    .as_ref()
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| format!("MacClean-{}-x86_64.flatpak", rel.version));
                let cmd = format!("flatpak install --user {bundle}");
                let cmd_copy = cmd.clone();
                let copy_label = if s.update_copied_command {
                    "Copied"
                } else {
                    "Copy"
                };
                body = body.child(
                    col()
                        .key("update-flatpak-instructions")
                        .w_full()
                        .px(12.0)
                        .py(10.0)
                        .radius(8.0)
                        .fill(p.bg)
                        .border(1.0, p.card_border)
                        .gap(8.0)
                        .child(
                            text("Managed by Flatpak")
                                .font(sans(12.5, 600.0))
                                .color(p.text),
                        )
                        .child(
                            text("Download the latest .flatpak bundle from GitHub Releases and install it with:")
                                .font(sans(12.0, 400.0))
                                .color(p.text_secondary)
                                .wrap(),
                        )
                        .child(
                            row()
                                .w_full()
                                .px(10.0)
                                .py(6.0)
                                .center_y()
                                .justify_between()
                                .gap(8.0)
                                .radius(6.0)
                                .fill(p.card_bg)
                                .border(1.0, p.card_border)
                                .child(
                                    text(cmd)
                                        .font(mono(11.5, 500.0))
                                        .color(p.text),
                                )
                                .child(
                                    Button::new(copy_label)
                                        .variant(ButtonVariant::Outline)
                                        .control_size(ControlSize::Small)
                                        .leading_with(|ink| icon(&icons::COPY, 12.0).color(ink))
                                        .on_press(move |s: &mut AppState, tx: &mut Tx| {
                                            tx.copy(cmd_copy.clone());
                                            s.update_copied_command = true;
                                        })
                                        .build(k)
                                        .key("update-copy-flatpak-cmd"),
                                ),
                        ),
                );
            } else {
                body = body.child(
                    text(format!(
                        "In-app installation is not enabled for {} builds. Open GitHub Releases to download v{}.",
                        s.install_channel.display_name(),
                        rel.version
                    ))
                    .font(sans(12.0, 400.0))
                    .color(p.text_secondary)
                    .wrap(),
                );
            }
        }
        _ => {}
    }

    let url_for_open = html_url.clone();
    let footer = match &s.update_status {
        UpdateStatus::Downloading { .. } => row()
            .w_full()
            .justify_end()
            .gap(space::S2)
            .child(
                Button::new("Hide")
                    .variant(ButtonVariant::Outline)
                    .on_press(|s: &mut AppState| s.close_update_modal())
                    .build(k)
                    .key("update-close-btn"),
            )
            .child(
                Button::new("Cancel")
                    .variant(ButtonVariant::Danger)
                    .on_press(|s: &mut AppState| s.cancel_update_install())
                    .build(k)
                    .key("update-cancel-btn"),
            ),
        UpdateStatus::Verifying(_) | UpdateStatus::Installing(_) => {
            row().w_full().justify_end().child(
                Button::new("Installing...")
                    .variant(ButtonVariant::Outline)
                    .disabled(true)
                    .build(k)
                    .key("update-busy-btn"),
            )
        }
        UpdateStatus::OpenedInstaller { .. } => row().w_full().justify_end().child(
            Button::new("Done")
                .variant(ButtonVariant::Contrast)
                .on_press(|s: &mut AppState| s.close_update_modal())
                .build(k)
                .key("update-close-btn"),
        ),
        _ if can_install => {
            let install_label = if matches!(s.update_status, UpdateStatus::Error { .. }) {
                "Retry Install"
            } else {
                "Download & Install"
            };
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    row()
                        .center_y()
                        .gap(4.0)
                        .child(
                            Button::new("Release notes")
                                .variant(ButtonVariant::GhostMuted)
                                .control_size(ControlSize::Small)
                                .leading_with(|ink| icon(&icons::EXTERNAL, 12.0).color(ink))
                                .on_press(move |_: &mut AppState, tx: &mut Tx| {
                                    let _ = tx.open_url(&url_for_open);
                                })
                                .build(k)
                                .key("update-open-release"),
                        )
                        .child(
                            Button::new("Skip")
                                .variant(ButtonVariant::GhostMuted)
                                .control_size(ControlSize::Small)
                                .on_press(|s: &mut AppState| s.skip_available_update())
                                .build(k)
                                .key("update-skip-btn"),
                        ),
                )
                .child(
                    row()
                        .center_y()
                        .gap(space::S2)
                        .child(
                            Button::new("Later")
                                .variant(ButtonVariant::Outline)
                                .on_press(|s: &mut AppState| s.close_update_modal())
                                .build(k)
                                .key("update-close-btn"),
                        )
                        .child(
                            Button::new(install_label)
                                .variant(ButtonVariant::Contrast)
                                .leading_with(|ink| icon(&icons::ARROW_UP_CIRCLE, 13.5).color(ink))
                                .on_press(|s: &mut AppState| s.start_update_install())
                                .build(k)
                                .key("update-install-btn"),
                        ),
                )
        }
        _ => row()
            .w_full()
            .center_y()
            .justify_between()
            .child(
                Button::new("Skip this version")
                    .variant(ButtonVariant::GhostMuted)
                    .control_size(ControlSize::Small)
                    .on_press(|s: &mut AppState| s.skip_available_update())
                    .build(k)
                    .key("update-skip-btn"),
            )
            .child(
                row()
                    .center_y()
                    .gap(space::S2)
                    .child(
                        Button::new("Close")
                            .variant(ButtonVariant::Outline)
                            .on_press(|s: &mut AppState| s.close_update_modal())
                            .build(k)
                            .key("update-close-btn"),
                    )
                    .child(
                        Button::new("Open Release Page")
                            .variant(ButtonVariant::Contrast)
                            .leading_with(|ink| icon(&icons::EXTERNAL, 12.5).color(ink))
                            .on_press(move |_: &mut AppState, tx: &mut Tx| {
                                let _ = tx.open_url(&url_for_open);
                            })
                            .build(k)
                            .key("update-open-release"),
                    ),
            ),
    };

    Dialog::new("update-dialog", title)
        .open(is_open)
        .width(520.0)
        .fit()
        .body_padded(true)
        .child(body)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_update_modal())
        .build(k, overlays);
}

fn build_settings_dialog(s: &AppState, p: &Palette, k: &Kit, overlays: &mut Vec<El>) {
    // 1. Watched folders
    let mut folders_col = col().w_full().gap(6.0);
    if s.config.watched_folders.is_empty() {
        folders_col = folders_col.child(
            text("No folders selected")
                .font(sans(12.5, 400.0))
                .color(p.text_muted),
        );
    } else {
        for folder in &s.config.watched_folders {
            let folder_rm = folder.clone();
            folders_col = folders_col.child(
                row()
                    .key(format!("watched-{folder}"))
                    .w_full()
                    .px(10.0)
                    .py(7.0)
                    .center_y()
                    .gap(8.0)
                    .radius(8.0)
                    .fill(p.pill_bg)
                    .child(icon(&icons::FOLDER, 14.0).color(p.accent))
                    .child(
                        text(abbreviate_home(folder))
                            .font(mono(12.0, 400.0))
                            .color(p.text),
                    )
                    .child(el().grow(1.0))
                    .child(
                        IconButton::new(&icons::MINUS)
                            .label(format!("Remove {folder}"))
                            .help("Remove folder")
                            .variant(IconButtonVariant::Ghost)
                            .control_size(ControlSize::Small)
                            .on_press(move |s: &mut AppState| s.remove_watched_folder(&folder_rm))
                            .build(k)
                            .key(format!("rm-folder-{folder}")),
                    ),
            );
        }
    }

    let add_folder_btn = Button::new("Add folder...")
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .leading_with(|ink| icon(&icons::PLUS, 13.0).color(ink))
        .on_press(|s: &mut AppState, tx: &mut Tx| s.add_watched_folder_dialog(tx))
        .build(k)
        .key("btn-add-folder");

    let folders_section = settings_section(
        p,
        "Watched folders",
        col()
            .w_full()
            .gap(8.0)
            .child(folders_col)
            .child(add_folder_btn),
    );

    // 2. Age thresholds
    let t = &s.config.thresholds;
    let thresholds_col = col()
        .w_full()
        .gap(6.0)
        .child(threshold_row(
            p,
            k,
            "JS / Bun",
            ThresholdField::Js,
            t.js_days,
        ))
        .child(threshold_row(
            p,
            k,
            "Rust",
            ThresholdField::Rust,
            t.rust_days,
        ))
        .child(threshold_row(
            p,
            k,
            "Android",
            ThresholdField::Android,
            t.android_days,
        ))
        .child(threshold_row(
            p,
            k,
            "Swift",
            ThresholdField::Swift,
            t.swift_days,
        ))
        .child(threshold_row(
            p,
            k,
            "Python",
            ThresholdField::Python,
            t.python_days,
        ))
        .child(threshold_row(
            p,
            k,
            "Nix GC",
            ThresholdField::NixGc,
            t.nix_gc_days,
        ));
    let thresholds_section = settings_section(p, "Age thresholds", thresholds_col);

    // 3. Cleanup behavior
    let mode_labels = [
        CleanMode::MoveToTrash.display_name(),
        CleanMode::DeletePermanently.display_name(),
    ];
    let selected_mode = match s.config.clean_mode {
        CleanMode::MoveToTrash => Some(0),
        CleanMode::DeletePermanently => Some(1),
    };
    let mode_control = SegmentedControl::new(&mode_labels, selected_mode)
        .key("clean-mode-segmented")
        .label("Cleanup mode")
        .fit()
        .on_pick(|s: &mut AppState, idx: usize, _: &mut Tx| {
            let mode = if idx == 1 {
                CleanMode::DeletePermanently
            } else {
                CleanMode::MoveToTrash
            };
            s.set_clean_mode(mode);
        })
        .build(k);

    let stale_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            col()
                .gap(1.0)
                .child(
                    text("Stale repos only")
                        .font(sans(13.0, 500.0))
                        .color(p.text),
                )
                .child(
                    text("Hide repositories with no stale artifacts")
                        .font(sans(11.5, 400.0))
                        .color(p.text_secondary),
                ),
        )
        .child(
            Switch::new(s.config.show_stale_only)
                .key("switch-stale-only")
                .label("Stale repos only")
                .hide_label()
                .on_toggle(|s: &mut AppState| s.toggle_show_stale_only())
                .build(k),
        );

    let cleanup_section = settings_section(
        p,
        "Cleanup",
        col()
            .w_full()
            .gap(12.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .child(text("Mode").font(sans(13.0, 500.0)).color(p.text))
                    .child(mode_control),
            )
            .child(Divider::horizontal().build(k))
            .child(stale_row),
    );

    // 4. Proactive Alerts (below General in the scrollable Settings dialog)
    let notif = &s.config.notifications;
    let cron_valid = s.is_custom_cron_valid();
    let status_badge = if !notif.enabled {
        Badge::new("Paused")
            .colors(p.pill_bg, p.text_secondary, None)
            .build(k)
    } else if notif.schedule == NotificationSchedule::Custom && !cron_valid {
        Badge::new("Invalid cron")
            .colors(p.red.alpha(0.15), p.red, None)
            .build(k)
    } else {
        Badge::new(format!("{} active", scheduler_backend_name()))
            .colors(p.green.alpha(0.15), p.green, None)
            .build(k)
    };

    let monitoring_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(12.0)
        .child(
            col()
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text("Enable background checks")
                        .font(sans(13.0, 500.0))
                        .color(p.text),
                )
                .child(
                    text("Runs a lightweight background check and sends native notifications")
                        .font(sans(11.5, 400.0))
                        .color(p.text_secondary)
                        .wrap(),
                ),
        )
        .child(
            Switch::new(notif.enabled)
                .key("switch-notifications-enabled")
                .label("Enable background checks")
                .hide_label()
                .on_toggle(|s: &mut AppState| s.toggle_notifications_enabled())
                .build(k),
        );

    let monitoring_section = settings_section(p, "Background monitoring", monitoring_row);

    // Low disk threshold presets + stepper (matching threshold_row)
    let low_disk_gb = notif.low_disk_threshold_gb;
    let mut disk_presets = row().center_y().gap(4.0);
    for preset in [10u32, 20, 50] {
        let is_active = low_disk_gb == preset;
        disk_presets = disk_presets.child(
            Button::new(format!("{preset} GB"))
                .variant(if is_active {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::GhostMuted
                })
                .control_size(ControlSize::Small)
                .disabled(!notif.enabled)
                .on_press(move |s: &mut AppState| s.set_low_disk_threshold_gb(preset))
                .build(k)
                .key(format!("preset-low-disk-{preset}")),
        );
    }

    let low_disk_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(10.0)
        .child(
            col()
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text("Low disk space alert")
                        .font(sans(13.0, 500.0))
                        .color(if notif.enabled { p.text } else { p.text_muted }),
                )
                .child(
                    text("Notify when free space drops below threshold")
                        .font(sans(11.5, 400.0))
                        .color(p.text_secondary),
                ),
        )
        .child(
            row().center_y().gap(6.0).child(disk_presets).child(
                row()
                    .center_y()
                    .gap(4.0)
                    .child(
                        IconButton::new(&icons::MINUS)
                            .label("Decrease low disk threshold")
                            .variant(IconButtonVariant::Neutral)
                            .control_size(ControlSize::Small)
                            .disabled(!notif.enabled || low_disk_gb <= 5)
                            .on_press(|s: &mut AppState| s.adjust_low_disk_threshold_gb(-5))
                            .build(k)
                            .key("dec-low-disk"),
                    )
                    .child(
                        el().w(48.0).center().child(
                            text(format!("{low_disk_gb} GB"))
                                .font(tabular(12.5, 500.0))
                                .color(if notif.enabled { p.text } else { p.text_muted }),
                        ),
                    )
                    .child(
                        IconButton::new(&icons::PLUS)
                            .label("Increase low disk threshold")
                            .variant(IconButtonVariant::Neutral)
                            .control_size(ControlSize::Small)
                            .disabled(!notif.enabled || low_disk_gb >= 500)
                            .on_press(|s: &mut AppState| s.adjust_low_disk_threshold_gb(5))
                            .build(k)
                            .key("inc-low-disk"),
                    ),
            ),
        );

    // Periodic reminder segmented control
    let sched_labels = [
        NotificationSchedule::Off.display_name(),
        NotificationSchedule::Daily.display_name(),
        NotificationSchedule::Weekly.display_name(),
        NotificationSchedule::Custom.display_name(),
    ];
    let sched_idx = match notif.schedule {
        NotificationSchedule::Off => Some(0),
        NotificationSchedule::Daily => Some(1),
        NotificationSchedule::Weekly => Some(2),
        NotificationSchedule::Custom => Some(3),
    };
    let sched_control = SegmentedControl::new(&sched_labels, sched_idx)
        .key("notif-schedule-segmented")
        .label("Periodic reminder schedule")
        .fit()
        .aria_disabled(!notif.enabled)
        .on_pick(|s: &mut AppState, idx: usize, _: &mut Tx| {
            if !s.config.notifications.enabled {
                return;
            }
            let next = match idx {
                0 => NotificationSchedule::Off,
                1 => NotificationSchedule::Daily,
                2 => NotificationSchedule::Weekly,
                _ => NotificationSchedule::Custom,
            };
            s.set_notification_schedule(next);
        })
        .build(k);

    let sched_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(10.0)
        .child(
            col()
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text("Periodic reminder")
                        .font(sans(13.0, 500.0))
                        .color(if notif.enabled { p.text } else { p.text_muted }),
                )
                .child(
                    text("Scheduled cleanup check frequency")
                        .font(sans(11.5, 400.0))
                        .color(p.text_secondary),
                ),
        )
        .child(sched_control);

    let sched_detail_row = match notif.schedule {
        NotificationSchedule::Off => row().w_full().child(
            text("Only low-disk alerts will fire")
                .font(sans(11.5, 400.0))
                .color(p.text_muted),
        ),
        NotificationSchedule::Daily => row().w_full().child(
            text("Reminds at most once every 24 hours")
                .font(sans(11.5, 400.0))
                .color(p.text_muted),
        ),
        NotificationSchedule::Weekly => row().w_full().child(
            text("Reminds at most once every 7 days")
                .font(sans(11.5, 400.0))
                .color(p.text_muted),
        ),
        NotificationSchedule::Custom => row()
            .w_full()
            .center_y()
            .justify_between()
            .gap(10.0)
            .child(
                text(if cron_valid {
                    "Cron (min hour day month weekday)"
                } else {
                    "Invalid 5-field cron (e.g. 0 9 * * 1)"
                })
                .font(sans(11.5, 400.0))
                .color(if cron_valid { p.text_muted } else { p.red }),
            )
            .child(
                el().w(140.0)
                    .px(8.0)
                    .py(4.0)
                    .radius(6.0)
                    .fill(p.card_bg)
                    .border(
                        1.0,
                        if cron_valid {
                            p.card_border
                        } else {
                            p.red.alpha(0.7)
                        },
                    )
                    .child(
                        TextInput::new(&s.cron_edit)
                            .label("Custom cron expression")
                            .placeholder("0 9 * * 1")
                            .plain()
                            .on_edit(|s: &mut AppState| &mut s.cron_edit)
                            .build(k)
                            .key("custom-cron-input"),
                    ),
            ),
    };

    // Minimum reclaimable segmented control
    let min_labels = ["Any", "1 GB", "5 GB"];
    let min_idx = match notif.min_reclaimable_gb {
        0 => Some(0),
        1 => Some(1),
        _ => Some(2),
    };
    let min_control = SegmentedControl::new(&min_labels, min_idx)
        .key("notif-min-reclaimable-segmented")
        .label("Minimum reclaimable space")
        .fit()
        .aria_disabled(!notif.enabled)
        .on_pick(|s: &mut AppState, idx: usize, _: &mut Tx| {
            if !s.config.notifications.enabled {
                return;
            }
            let gb = match idx {
                0 => 0,
                1 => 1,
                _ => 5,
            };
            s.set_min_reclaimable_gb(gb);
        })
        .build(k);

    let min_reclaimable_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(10.0)
        .child(
            col()
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text("Ignore small cleanups")
                        .font(sans(13.0, 500.0))
                        .color(if notif.enabled { p.text } else { p.text_muted }),
                )
                .child(
                    text("Only send scheduled reminders above this size")
                        .font(sans(11.5, 400.0))
                        .color(p.text_secondary),
                ),
        )
        .child(min_control);

    let triggers_section = settings_section(
        p,
        "Triggers",
        col()
            .w_full()
            .gap(10.0)
            .child(low_disk_row)
            .child(Divider::horizontal().build(k))
            .child(sched_row)
            .child(sched_detail_row)
            .child(Divider::horizontal().build(k))
            .child(min_reclaimable_row),
    );

    let general_heading = text("General")
        .key("settings-heading-general")
        .font(sans(14.0, 600.0))
        .color(p.text);

    let proactive_heading = row()
        .key("settings-heading-proactive")
        .w_full()
        .center_y()
        .justify_between()
        .child(
            text("Proactive Alerts")
                .font(sans(14.0, 600.0))
                .color(p.text),
        )
        .child(status_badge);

    // 5. Updates
    let updates_heading = row()
        .key("settings-heading-updates")
        .w_full()
        .center_y()
        .justify_between()
        .child(text("Updates").font(sans(14.0, 600.0)).color(p.text))
        .child(
            Badge::new(format!(
                "v{} · {}",
                current_version(),
                s.install_channel.display_name()
            ))
            .variant(BadgeVariant::Neutral)
            .build(k),
        );

    let auto_check_subtitle = if s.install_channel == InstallChannel::Nix {
        "Notify when a new GitHub release is available (never modifies /nix/store)"
    } else if s.install_channel.supports_in_app_install() {
        "Check GitHub Releases in the background and show an Update button when available"
    } else {
        "Notify when a new GitHub release is available"
    };

    let auto_check_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(12.0)
        .child(
            col()
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text("Check for updates automatically")
                        .font(sans(13.0, 500.0))
                        .color(p.text),
                )
                .child(
                    text(auto_check_subtitle)
                        .font(sans(11.5, 400.0))
                        .color(p.text_secondary)
                        .wrap(),
                ),
        )
        .child(
            Switch::new(s.config.updates.auto_check)
                .key("switch-auto-updates")
                .label("Check for updates automatically")
                .hide_label()
                .on_toggle(|s: &mut AppState| s.toggle_auto_check_updates())
                .build(k),
        );

    let (update_status_text, update_status_color) = match &s.update_status {
        UpdateStatus::Idle => (
            format!("Current version: v{}", current_version()),
            p.text_secondary,
        ),
        UpdateStatus::Checking => ("Checking GitHub Releases...".into(), p.text_secondary),
        UpdateStatus::UpToDate { latest_version } => {
            (format!("Up to date (v{latest_version})"), p.green)
        }
        UpdateStatus::Available(r) => (format!("MacClean v{} is available", r.version), p.accent),
        UpdateStatus::Downloading { .. } => ("Downloading update...".into(), p.accent),
        UpdateStatus::Verifying(_) => ("Verifying SHA-256 checksum...".into(), p.accent),
        UpdateStatus::Installing(_) => ("Installing update...".into(), p.accent),
        UpdateStatus::OpenedInstaller { .. } => ("Verified installer opened".into(), p.green),
        UpdateStatus::Error { message, .. } => (format!("Update check failed: {message}"), p.red),
    };

    let mut update_actions = row().center_y().gap(6.0);
    if s.update_release().is_some() {
        update_actions = update_actions.child(
            Button::new("View update")
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut AppState| s.open_update_modal())
                .build(k)
                .key("btn-settings-view-update"),
        );
    }
    update_actions = update_actions.child(
        Button::new(if matches!(s.update_status, UpdateStatus::Checking) {
            "Checking..."
        } else {
            "Check now"
        })
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .disabled(s.is_update_busy())
        .on_press(|s: &mut AppState| s.check_for_updates(true))
        .build(k)
        .key("btn-check-updates"),
    );

    let update_status_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(10.0)
        .child(
            text(update_status_text)
                .key("settings-update-status")
                .font(sans(12.0, 500.0))
                .color(update_status_color)
                .wrap()
                .grow(1.0),
        )
        .child(update_actions);

    let updates_section = settings_section(
        p,
        "Release channel",
        col()
            .w_full()
            .gap(10.0)
            .child(auto_check_row)
            .child(Divider::horizontal().build(k))
            .child(update_status_row),
    );

    let mut footer_left = row().center_y().gap(8.0).child(
        Button::new("Send test notification")
            .variant(ButtonVariant::Outline)
            .control_size(ControlSize::Small)
            .on_press(|s: &mut AppState| s.send_test_notification())
            .build(k)
            .key("btn-test-notification"),
    );
    if let Some((msg, is_err)) = &s.notification_feedback {
        footer_left = footer_left.child(
            text(msg.as_str())
                .font(sans(11.5, 400.0))
                .color(if *is_err { p.red } else { p.green }),
        );
    }

    let footer = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(footer_left)
        .child(
            Button::new("Done")
                .variant(ButtonVariant::Contrast)
                .on_press(|s: &mut AppState| s.close_settings())
                .build(k)
                .key("settings-done"),
        );

    Dialog::new("settings-dialog", "Settings")
        .open(matches!(s.active_modal, Some(ActiveModal::Settings)))
        .width(560.0)
        .height(580.0)
        .body_padded(true)
        .body_scrollable(true)
        .child(
            col()
                .w_full()
                .gap(16.0)
                .child(general_heading)
                .child(folders_section)
                .child(thresholds_section)
                .child(cleanup_section)
                .child(Divider::horizontal().build(k))
                .child(proactive_heading)
                .child(monitoring_section)
                .child(triggers_section)
                .child(Divider::horizontal().build(k))
                .child(updates_heading)
                .child(updates_section),
        )
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_settings())
        .build(k, overlays);
}

fn settings_section(p: &Palette, title: &'static str, body: El) -> El {
    col()
        .w_full()
        .gap(8.0)
        .child(text(title).font(sans(11.5, 600.0)).color(p.text_secondary))
        .child(
            col()
                .w_full()
                .px(12.0)
                .py(12.0)
                .radius(10.0)
                .fill(p.bg)
                .border(1.0, p.card_border)
                .child(body),
        )
}

fn threshold_row(
    p: &Palette,
    k: &Kit,
    label: &'static str,
    field: ThresholdField,
    days: u32,
) -> El {
    let mut presets = row().center_y().gap(4.0);
    for preset in [7u32, 14, 30, 90] {
        let is_active = days == preset;
        presets = presets.child(
            Button::new(format!("{preset}d"))
                .variant(if is_active {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::GhostMuted
                })
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut AppState| s.set_threshold(field, preset))
                .build(k)
                .key(format!("preset-{label}-{preset}")),
        );
    }

    row()
        .w_full()
        .center_y()
        .justify_between()
        .child(text(label).font(sans(13.0, 400.0)).color(p.text))
        .child(
            row().center_y().gap(8.0).child(presets).child(
                row()
                    .center_y()
                    .gap(4.0)
                    .child(
                        IconButton::new(&icons::MINUS)
                            .label(format!("Decrease {label} threshold"))
                            .variant(IconButtonVariant::Neutral)
                            .control_size(ControlSize::Small)
                            .disabled(days <= 1)
                            .on_press(move |s: &mut AppState| s.adjust_threshold(field, -1))
                            .build(k)
                            .key(format!("dec-{label}")),
                    )
                    .child(
                        el().w(40.0).center().child(
                            text(format!("{days}d"))
                                .font(tabular(12.5, 500.0))
                                .color(p.text),
                        ),
                    )
                    .child(
                        IconButton::new(&icons::PLUS)
                            .label(format!("Increase {label} threshold"))
                            .variant(IconButtonVariant::Neutral)
                            .control_size(ControlSize::Small)
                            .disabled(days >= 365)
                            .on_press(move |s: &mut AppState| s.adjust_threshold(field, 1))
                            .build(k)
                            .key(format!("inc-{label}")),
                    ),
            ),
        )
}

fn tri_checkbox(
    k: &Kit,
    key: impl Into<String>,
    label: impl Into<String>,
    state: TriState,
    disabled: bool,
    on_toggle: impl Fn(&mut AppState) + 'static,
) -> El {
    let key_str = key.into();
    el().key(key_str).child(
        Checkbox::new(state == TriState::Checked)
            .indeterminate(state == TriState::Indeterminate)
            .label(label)
            .hide_label()
            .disabled(disabled)
            .on_toggle(on_toggle)
            .build(k),
    )
}

fn disclosure_chevron(
    p: &Palette,
    key: impl Into<String>,
    expanded: bool,
    on_press: impl Fn(&mut AppState) + 'static,
) -> El {
    el().key(key.into())
        .role("button")
        .label(if expanded { "Collapse" } else { "Expand" })
        .focusable(true)
        .size(18.0, 18.0)
        .center()
        .radius(4.0)
        .motion(motion::SNAPPY)
        .hover(p.row_hover)
        .on_press(on_press)
        .child(
            icon(
                if expanded {
                    &icons::CHEVRON_DOWN
                } else {
                    &icons::CHEVRON_RIGHT
                },
                12.0,
            )
            .color(p.text_secondary),
        )
}

fn count_pill(p: &Palette, count: usize) -> El {
    el().px(7.0).py(2.0).radius(999.0).fill(p.pill_bg).child(
        text(count.to_string())
            .font(tabular(11.0, 500.0))
            .color(p.text_secondary),
    )
}

fn thin_divider(p: &Palette, leading: f32) -> El {
    el().w_full()
        .pl(leading)
        .child(el().w_full().h(1.0).fill(p.divider))
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};

    use super::*;

    #[test]
    fn headless_demo_renders_and_toggles_selection() {
        let mut state = AppState::default();
        state.apply_demo_scene();
        let initial_selected = state.selected_artifact_count();
        assert_eq!(initial_selected, 5);

        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state, view, (960.0, 640.0), env);
        rt.frame(0.0);

        assert!(rt.find("btn-clear-selection").is_none());
        assert!(rt.find("btn-select-stale").is_none());
        assert!(rt.find("btn-activity-log").is_none());

        // Clicking repos-checkbox when indeterminate selects all 6 artifacts, then clicking again clears them.
        let (x, y) = rt.find("repos-checkbox").expect("repos checkbox exists");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.selected_artifact_count(), 6);

        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.selected_artifact_count(), 0);
        assert!(!rt.state.has_selection());
    }

    #[test]
    fn headless_opens_settings_and_confirm_dialogs() {
        let mut state = AppState::default();
        state.apply_demo_scene();
        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state, view, (960.0, 640.0), env);
        rt.frame(0.0);

        let (x, y) = rt.find("btn-settings").expect("settings button");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.active_modal, Some(ActiveModal::Settings));

        let (dx, dy) = rt.find("settings-done").expect("settings done button");
        rt.pointer_down(dx, dy);
        rt.pointer_up(dx, dy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.active_modal, None);

        let (cx, cy) = rt
            .find("btn-clean-selected")
            .expect("clean selected button");
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.active_modal, Some(ActiveModal::ConfirmClean));
    }

    #[test]
    fn headless_toggles_footer_mode_and_threshold_presets() {
        let tmp = tempfile::tempdir().unwrap();
        let store = crate::core::config::ConfigStore::with_path(tmp.path().join("config.json"));
        let mut state = AppState::with_config_store(store);
        state.apply_demo_scene();
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state, view, (960.0, 640.0), env);
        rt.frame(0.0);

        // Toggle clean mode right from the footer badge.
        assert_eq!(rt.state.config.clean_mode, CleanMode::MoveToTrash);
        let (mx, my) = rt.find("footer-mode-toggle").expect("footer mode toggle");
        rt.pointer_down(mx, my);
        rt.pointer_up(mx, my);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.config.clean_mode, CleanMode::DeletePermanently);

        // Open Settings and click the 90d Rust preset.
        let (sx, sy) = rt.find("btn-settings").expect("settings button");
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(1.0 / 60.0);
        let (px, py) = rt.find("preset-Rust-90").expect("Rust 90d preset");
        rt.pointer_down(px, py);
        rt.pointer_up(px, py);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.config.thresholds.rust_days, 90);
    }

    #[test]
    fn headless_proactive_alerts_settings_and_low_disk_banner() {
        let tmp = tempfile::tempdir().unwrap();
        let store = crate::core::config::ConfigStore::with_path(tmp.path().join("config.json"));
        let mut state = AppState::with_config_store(store);
        state.apply_demo_scene();
        // Demo disk space is 48.2 GB; enabling alerts with a 50 GB threshold triggers the banner.
        state.config.notifications.enabled = true;
        state.config.notifications.low_disk_threshold_gb = 50;

        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state, view, (960.0, 640.0), env);
        rt.frame(0.0);

        assert!(rt.find("low-disk-banner").is_some());
        assert!(rt.find("footer-cron-hint").is_some());

        // Clicking Configure on the banner opens Settings with General + Proactive Alerts headings.
        let (cx, cy) = rt
            .find("low-disk-configure")
            .expect("low disk configure button");
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.active_modal, Some(ActiveModal::Settings));
        assert!(rt.find("settings-heading-general").is_some());
        assert!(rt.find("settings-heading-proactive").is_some());

        // Clicking test notification sets feedback without invoking OS tools in demo mode.
        let (tx, ty) = rt
            .find("btn-test-notification")
            .expect("test notification button");
        rt.pointer_down(tx, ty);
        rt.pointer_up(tx, ty);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.notification_feedback,
            Some(("Test notification sent".into(), false))
        );

        // Close Settings and dismiss the low-disk banner.
        let (dx, dy) = rt.find("settings-done").expect("settings done");
        rt.pointer_down(dx, dy);
        rt.pointer_up(dx, dy);
        rt.frame(1.0 / 60.0);

        let (bx, by) = rt.find("low-disk-dismiss").expect("low disk dismiss");
        rt.pointer_down(bx, by);
        rt.pointer_up(bx, by);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("low-disk-banner").is_none());
    }

    #[test]
    fn headless_macos_update_button_and_in_app_install_flow() {
        let tmp = tempfile::tempdir().unwrap();
        let store = crate::core::config::ConfigStore::with_path(tmp.path().join("config.json"));
        let mut state = AppState::with_config_store(store);
        state.apply_demo_update_scene(InstallChannel::MacOsApp);
        state.active_modal = None;

        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state, view, (960.0, 640.0), env);
        rt.frame(0.0);

        // Toolbar shows the Update button when an update is available.
        let (ux, uy) = rt
            .find("btn-update-available")
            .expect("toolbar update button");
        rt.pointer_down(ux, uy);
        rt.pointer_up(ux, uy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.active_modal, Some(ActiveModal::Update));

        // macOS .app offers direct Download & Install, not Nix instructions.
        assert!(rt.find("update-nix-instructions").is_none());
        let (ix, iy) = rt
            .find("update-install-btn")
            .expect("download & install button");
        rt.pointer_down(ix, iy);
        rt.pointer_up(ix, iy);
        rt.frame(1.0 / 60.0);

        assert!(matches!(
            rt.state.update_status,
            UpdateStatus::Downloading { .. }
        ));
        assert!(rt.find("update-download-progress").is_some());

        // Cancelling returns cleanly to Available.
        let (cx, cy) = rt.find("update-cancel-btn").expect("cancel update button");
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);
        assert!(matches!(rt.state.update_status, UpdateStatus::Available(_)));
    }

    #[test]
    fn nix_copy_button_only_appears_for_known_commands() {
        use crate::core::nix_update::NixUpdate;
        for manager in [
            NixUpdate::Store,
            NixUpdate::Unknown,
            NixUpdate::Profile("nix profile upgrade default-bin".into()),
            NixUpdate::Flake("cleaner".into()),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let store = crate::core::config::ConfigStore::with_path(tmp.path().join("config.json"));
            let mut state = AppState::with_config_store(store);
            state.apply_demo_update_scene(InstallChannel::Nix);
            let has_command = matches!(manager, NixUpdate::Profile(_) | NixUpdate::Flake(_));
            let managed = manager == NixUpdate::Store;
            state.nix_update = manager;
            let env = Env {
                system_dark: false,
                scale: 2.0,
            };
            let mut rt = Runtime::new(state, view, (960.0, 640.0), env);
            rt.frame(0.0);
            assert!(rt.find("update-nix-instructions").is_some());
            assert!(rt.find("update-install-btn").is_none());
            assert_eq!(rt.find("update-open-store").is_some(), managed);
            let copy = rt.find("update-copy-nix-cmd");
            assert_eq!(copy.is_some(), has_command);
            if let Some((x, y)) = copy {
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(1.0 / 60.0);
                assert!(rt.state.update_copied_command);
            }
        }
    }

    #[test]
    fn headless_nix_update_is_notify_only_with_release_link() {
        let tmp = tempfile::tempdir().unwrap();
        let store = crate::core::config::ConfigStore::with_path(tmp.path().join("config.json"));
        let mut state = AppState::with_config_store(store);
        state.apply_demo_update_scene(InstallChannel::Nix);
        state.active_modal = None;

        let env = Env {
            system_dark: false,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state, view, (960.0, 640.0), env);
        rt.frame(0.0);

        // Toolbar still surfaces the update notification on Nix.
        let (ux, uy) = rt
            .find("btn-update-available")
            .expect("toolbar update button on Nix");
        rt.pointer_down(ux, uy);
        rt.pointer_up(ux, uy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.active_modal, Some(ActiveModal::Update));

        // Nix shows declarative update instructions and NEVER shows in-app install.
        assert!(rt.find("update-nix-instructions").is_some());
        assert!(rt.find("update-install-btn").is_none());

        // Opening the release page dispatches the GitHub URL.
        let (ox, oy) = rt
            .find("update-open-release")
            .expect("open release page button");
        rt.pointer_down(ox, oy);
        rt.pointer_up(ox, oy);
        rt.frame(1.0 / 60.0);
        let urls = rt.take_url_requests();
        assert_eq!(urls.len(), 1);
        assert_eq!(
            urls[0],
            "https://github.com/osbyrne/macclean/releases/tag/v0.6.0"
        );

        // Skipping this version closes the modal and hides the toolbar button.
        let (sx, sy) = rt.find("update-skip-btn").expect("skip version button");
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.active_modal, None);
        assert_eq!(
            rt.state.config.updates.skipped_version.as_deref(),
            Some("0.6.0")
        );
        assert!(rt.find("btn-update-available").is_none());
    }

    #[test]
    fn headless_settings_updates_section_and_manual_check() {
        let tmp = tempfile::tempdir().unwrap();
        let store = crate::core::config::ConfigStore::with_path(tmp.path().join("config.json"));
        let mut state = AppState::with_config_store(store);
        state.apply_demo_scene();
        state.active_modal = Some(ActiveModal::Settings);

        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(state, view, (960.0, 640.0), env);
        rt.frame(0.0);

        assert!(rt.find("settings-heading-updates").is_some());
        assert!(rt.find("btn-check-updates").is_some());
        assert!(rt.state.config.updates.auto_check);

        rt.state.toggle_auto_check_updates();
        assert!(!rt.state.config.updates.auto_check);

        rt.state.check_for_updates(true);
        assert_eq!(
            rt.state.update_status,
            UpdateStatus::UpToDate {
                latest_version: current_version().into(),
            }
        );
    }
}
