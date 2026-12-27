use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use adw::prelude::*;
use adw::ResponseAppearance;
use mirrorman_core::log_viewer;
use mirrorman_core::mirror_manager::{Mirror, MirrorManager};
use mirrorman_core::templates;
use mirrorman_core::tr;

use crate::state::{alert, set_accessible_name, toast};

pub fn show_diff_dialog<F: Fn() + 'static>(
    parent: &adw::ApplicationWindow,
    current: &str,
    proposed: &str,
    on_confirm: F,
) {
    let win = adw::Window::new();
    win.set_transient_for(Some(parent));
    win.set_modal(true);
    win.set_title(Some(tr!("Mirrorlist Diff Preview")));
    win.set_default_size(860, 560);

    let toolbar_view = adw::ToolbarView::new();
    win.set_content(Some(&toolbar_view));

    let current_servers: HashSet<&str> = current
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("Server ="))
        .collect();
    let proposed_servers: HashSet<&str> = proposed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("Server ="))
        .collect();
    let added = proposed_servers.difference(&current_servers).count();
    let removed = current_servers.difference(&proposed_servers).count();

    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new(
        tr!("Mirrorlist Diff Preview"),
        &format!("+{added} added, -{removed} removed"),
    );
    header.set_title_widget(Some(&title));
    toolbar_view.add_top_bar(&header);

    let apply_btn = gtk4::Button::with_label(tr!("Apply & Save"));
    apply_btn.add_css_class("suggested-action");
    header.pack_end(&apply_btn);

    let cancel_btn = gtk4::Button::with_label(tr!("Cancel"));
    {
        let win = win.clone();
        cancel_btn.connect_clicked(move |_| win.destroy());
    }
    header.pack_start(&cancel_btn);

    let paned = gtk4::Paned::new(gtk4::Orientation::Horizontal);
    paned.set_position(430);
    paned.set_shrink_start_child(false);
    paned.set_shrink_end_child(false);
    toolbar_view.set_content(Some(&paned));

    let left_panel = build_highlighted_diff_pane(
        tr!("Current Mirrorlist (/etc/pacman.d/mirrorlist)"),
        current,
        &proposed_servers,
        false,
    );
    paned.set_start_child(Some(&left_panel));

    let right_panel = build_highlighted_diff_pane(
        tr!("Proposed Mirrorlist"),
        proposed,
        &current_servers,
        true,
    );
    paned.set_end_child(Some(&right_panel));

    let win_confirm = win.clone();
    apply_btn.connect_clicked(move |_| {
        win_confirm.destroy();
        on_confirm();
    });

    win.present();
}

fn build_highlighted_diff_pane(
    heading: &str,
    content: &str,
    other_servers: &HashSet<&str>,
    is_proposed: bool,
) -> gtk4::Box {
    let vbox = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    vbox.set_margin_top(10);
    vbox.set_margin_bottom(10);
    vbox.set_margin_start(10);
    vbox.set_margin_end(10);

    let label = gtk4::Label::new(Some(heading));
    label.add_css_class("heading");
    label.set_halign(gtk4::Align::Start);
    vbox.append(&label);

    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_vexpand(true);
    let view = gtk4::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_monospace(true);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view.set_top_margin(6);
    view.set_bottom_margin(6);

    let buf = view.buffer();
    let tag_table = buf.tag_table();
    let changed_tag = gtk4::TextTag::builder()
        .name(if is_proposed { "added" } else { "removed" })
        .paragraph_background(if is_proposed { "#26a26928" } else { "#c01c2828" })
        .build();
    tag_table.add(&changed_tag);

    let mut iter = buf.start_iter();
    for line in content.lines() {
        let trimmed = line.trim();
        let is_changed = trimmed.starts_with("Server =") && !other_servers.contains(trimmed);
        let text = if is_changed {
            if is_proposed {
                format!("+ {line}\n")
            } else {
                format!("- {line}\n")
            }
        } else {
            format!("  {line}\n")
        };
        if is_changed {
            buf.insert_with_tags(&mut iter, &text, &[&changed_tag]);
        } else {
            buf.insert(&mut iter, &text);
        }
    }

    scroll.set_child(Some(&view));
    vbox.append(&scroll);
    vbox
}

pub fn show_templates_dialog(
    parent: &adw::ApplicationWindow,
    mm: Arc<Mutex<MirrorManager>>,
    on_load: impl Fn() + 'static,
) {
    let win = adw::Window::new();
    win.set_transient_for(Some(parent));
    win.set_modal(true);
    win.set_title(Some(tr!("Mirrorlist Templates")));
    win.set_default_size(600, 480);

    let toolbar_view = adw::ToolbarView::new();
    win.set_content(Some(&toolbar_view));

    let header = adw::HeaderBar::new();
    toolbar_view.add_top_bar(&header);

    let save_tpl_btn = gtk4::Button::with_label(tr!("Save Profile"));
    save_tpl_btn.add_css_class("suggested-action");
    header.pack_start(&save_tpl_btn);

    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_vexpand(true);
    toolbar_view.set_content(Some(&scroll));

    let main_box = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    main_box.set_margin_top(16);
    main_box.set_margin_bottom(16);
    main_box.set_margin_start(16);
    main_box.set_margin_end(16);
    scroll.set_child(Some(&main_box));

    let group = adw::PreferencesGroup::new();
    group.set_title(tr!("Saved Profiles"));
    main_box.append(&group);

    let tpl_list = gtk4::ListBox::new();
    tpl_list.set_selection_mode(gtk4::SelectionMode::None);
    tpl_list.add_css_class("boxed-list");
    group.add(&tpl_list);

    type PopulateFn = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let on_load_rc = Rc::new(on_load);
    let populate_fn: PopulateFn = Rc::new(RefCell::new(None));

    let populate: Rc<dyn Fn()> = {
        let tpl_list = tpl_list.clone();
        let mm = mm.clone();
        let win = win.clone();
        let parent = parent.clone();
        let on_load_rc = on_load_rc.clone();
        let populate_fn_weak = Rc::downgrade(&populate_fn);
        Rc::new(move || {
            while let Some(c) = tpl_list.first_child() {
                tpl_list.remove(&c);
            }
            let list = templates::MirrorTemplate::list_all();
            if list.is_empty() {
                let row = adw::ActionRow::new();
                row.set_title(tr!("No Saved Profiles"));
                row.set_subtitle(tr!(
                    "Save your active mirrorlist configuration to reuse it later."
                ));
                tpl_list.append(&row);
                return;
            }
            for tpl in list {
                let row = adw::ActionRow::new();
                row.set_title(&tpl.name);
                let enabled_count = tpl.mirrors.iter().filter(|m| m.enabled).count();
                row.set_subtitle(&format!(
                    "{} | {} {}",
                    tpl.created_at,
                    enabled_count,
                    tr!("mirrors")
                ));

                let load_btn = gtk4::Button::with_label(tr!("Load"));
                load_btn.add_css_class("flat");
                load_btn.set_valign(gtk4::Align::Center);
                {
                    let mm = mm.clone();
                    let tpl_mirrors = tpl.mirrors.clone();
                    let win = win.clone();
                    let on_load_rc = on_load_rc.clone();
                    let name = tpl.name.clone();
                    let parent = parent.clone();
                    load_btn.connect_clicked(move |_| {
                        let new_mirrors: Vec<Mirror> = tpl_mirrors
                            .iter()
                            .map(|tm| Mirror {
                                url: tm.url.clone(),
                                country: tm.country.clone(),
                                country_code: String::new(),
                                protocol: tm.protocol.clone(),
                                speed: None,
                                availability_latency: None,
                                last_sync: None,
                                enabled: tm.enabled,
                                ipv4: true,
                                ipv6: false,
                                completion_pct: None,
                                score: None,
                                duration_avg: None,
                                duration_stddev: None,
                            })
                            .collect();
                        {
                            let mut mgr = mm.lock().unwrap_or_else(|e| e.into_inner());
                            mgr.mirrors = new_mirrors;
                        }
                        on_load_rc();
                        toast(&parent, &format!("{} {name}", tr!("Loaded profile:")));
                        win.destroy();
                    });
                }
                row.add_suffix(&load_btn);

                let del_btn = gtk4::Button::from_icon_name("user-trash-symbolic");
                del_btn.add_css_class("flat");
                del_btn.add_css_class("error");
                del_btn.set_valign(gtk4::Align::Center);
                del_btn.set_tooltip_text(Some(tr!("Delete Profile")));
                set_accessible_name(&del_btn, &format!("{} {}", tr!("Delete"), tpl.name));
                {
                    let tpl_name = tpl.name.clone();
                    let parent = parent.clone();
                    let populate_fn_weak = populate_fn_weak.clone();
                    del_btn.connect_clicked(move |_| match templates::MirrorTemplate::delete(&tpl_name) {
                        Ok(()) => {
                            if let Some(cell) = populate_fn_weak.upgrade() {
                                if let Some(ref f) = *cell.borrow() {
                                    f();
                                }
                            }
                            toast(&parent, &format!("{} {tpl_name}", tr!("Deleted profile:")));
                        }
                        Err(e) => {
                            alert(&parent, tr!("Delete Failed"), &e);
                        }
                    });
                }
                row.add_suffix(&del_btn);
                tpl_list.append(&row);
            }
        })
    };

    *populate_fn.borrow_mut() = Some(populate.clone());
    populate();

    {
        let win_parent = win.clone();
        let parent_app = parent.clone();
        let mm = mm.clone();
        let populate = populate.clone();
        save_tpl_btn.connect_clicked(move |_| {
            let entry = gtk4::Entry::new();
            entry.set_placeholder_text(Some(tr!("Profile Name (e.g. Fast European Mirrors)")));
            let dialog = adw::AlertDialog::new(
                Some(tr!("Save Profile")),
                Some(tr!("Enter a name for this profile:")),
            );
            dialog.set_extra_child(Some(&entry));
            dialog.add_response("cancel", tr!("Cancel"));
            dialog.add_response("save", tr!("Save"));
            dialog.set_response_appearance("save", ResponseAppearance::Suggested);

            let mm = mm.clone();
            let parent_app = parent_app.clone();
            let populate = populate.clone();
            dialog.connect_response(None, move |_, response| {
                if response != "save" {
                    return;
                }
                let name = entry.text();
                let res = {
                    let mgr = mm.lock().unwrap_or_else(|e| e.into_inner());
                    templates::MirrorTemplate::save(name.as_str(), &mgr.mirrors)
                };
                match res {
                    Ok(()) => {
                        populate();
                        toast(&parent_app, tr!("Profile saved"));
                    }
                    Err(e) => {
                        alert(&parent_app, tr!("Save Failed"), &e);
                    }
                }
            });
            dialog.present(Some(&win_parent));
        });
    }

    win.present();
}

pub fn show_history_window(parent: &adw::ApplicationWindow) {
    let win = adw::Window::new();
    win.set_transient_for(Some(parent));
    win.set_modal(true);
    win.set_title(Some(tr!("Transaction History")));
    win.set_default_size(800, 600);

    let toolbar_view = adw::ToolbarView::new();
    win.set_content(Some(&toolbar_view));

    let header = adw::HeaderBar::new();
    toolbar_view.add_top_bar(&header);

    let search_entry = gtk4::SearchEntry::new();
    search_entry.set_placeholder_text(Some(tr!("Search packages...")));
    header.set_title_widget(Some(&search_entry));

    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_vexpand(true);
    toolbar_view.set_content(Some(&scroll));

    let list_box = gtk4::ListBox::new();
    list_box.set_selection_mode(gtk4::SelectionMode::None);
    list_box.add_css_class("boxed-list");
    list_box.set_margin_top(12);
    list_box.set_margin_bottom(12);
    list_box.set_margin_start(12);
    list_box.set_margin_end(12);

    match log_viewer::read_pacman_log() {
        Err(err) => {
            let status = adw::StatusPage::builder()
                .icon_name("dialog-error-symbolic")
                .title(tr!("Unable to Read Pacman Log"))
                .description(err)
                .build();
            search_entry.set_sensitive(false);
            scroll.set_child(Some(&status));
        }
        Ok(entries) if entries.is_empty() => {
            let status = adw::StatusPage::builder()
                .icon_name("document-open-recent-symbolic")
                .title(tr!("No Transactions Found"))
                .description(tr!("No package install, upgrade, or removal entries exist in /var/log/pacman.log yet."))
                .build();
            search_entry.set_sensitive(false);
            scroll.set_child(Some(&status));
        }
        Ok(entries) => {
            let no_match = adw::StatusPage::builder()
                .icon_name("system-search-symbolic")
                .title(tr!("No Matching Transactions"))
                .description(tr!("Try a different package name or action filter."))
                .build();
            let clear_btn = gtk4::Button::with_label(tr!("Clear Search"));
            clear_btn.add_css_class("suggested-action");
            clear_btn.set_halign(gtk4::Align::Center);
            {
                let search_entry = search_entry.clone();
                clear_btn.connect_clicked(move |_| search_entry.set_text(""));
            }
            no_match.set_child(Some(&clear_btn));

            let update_list = {
                let list_box = list_box.clone();
                let scroll = scroll.clone();
                let no_match = no_match.clone();
                move |query: &str| {
                    while let Some(c) = list_box.first_child() {
                        list_box.remove(&c);
                    }
                    let q = query.to_lowercase();
                    let mut count = 0;
                    for entry in &entries {
                        if !q.is_empty()
                            && !entry.package.to_lowercase().contains(&q)
                            && !entry.action.to_lowercase().contains(&q)
                        {
                            continue;
                        }
                        if count >= 200 {
                            break;
                        }
                        count += 1;

                        let row = adw::ActionRow::new();
                        row.set_title(&entry.package);
                        row.set_subtitle(&format!("{} | {}", entry.timestamp, entry.version_info));

                        let badge = gtk4::Label::new(Some(&entry.action));
                        match entry.action.as_str() {
                            "Installed" => badge.add_css_class("success"),
                            "Upgraded" => badge.add_css_class("accent"),
                            "Removed" => badge.add_css_class("error"),
                            _ => badge.add_css_class("dim-label"),
                        }
                        badge.set_valign(gtk4::Align::Center);
                        row.add_suffix(&badge);
                        list_box.append(&row);
                    }

                    if count == 0 {
                        scroll.set_child(Some(&no_match));
                    } else {
                        scroll.set_child(Some(&list_box));
                    }
                }
            };

            update_list("");
            search_entry.connect_search_changed(move |e| {
                update_list(e.text().as_str());
            });
        }
    }

    win.present();
}

pub fn show_about_dialog(parent: &adw::ApplicationWindow) {
    let a = adw::AboutDialog::new();
    a.set_application_name(tr!("Parch Repository Manager"));
    a.set_application_icon("com.parchlinux.mirrorman");
    a.set_version(env!("CARGO_PKG_VERSION"));
    a.set_developer_name(tr!("Parch GNU/Linux Team"));
    a.set_website("https://parchlinux.com");
    a.set_issue_url("https://github.com/parchlinux/mirrorman/issues");
    a.set_copyright(tr!("Copyright 2026 Parch GNU/Linux Team"));
    a.set_license_type(gtk4::License::Gpl30);
    a.set_release_notes(tr!(
        "<p>Version 0.7.0</p>\
<ul>\
<li>Redesigned adaptive 3-view workspace (Mirrors, Repositories, Maintenance)</li>\
<li>Fixed mirror sort order resetting after Test &amp; Rank (#3)</li>\
<li>Replaced select-then-button mirror toggling with inline row switches</li>\
<li>Added live mirror summary strip and semantic light/dark-safe latency pills</li>\
<li>Added HTTP status validation for speed tests and separate availability latency</li>\
<li>Refactored UI to typed async-channel events and modular Rust architecture</li>\
<li>Hardened privileged helper backup, polkit actions, and auth-denial handling</li>\
<li>Improved accessibility, empty states, diff highlighting, and i18n coverage</li>\
</ul>"
    ));
    a.present(Some(parent));
}
