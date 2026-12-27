use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use adw::ResponseAppearance;
use gtk4::glib;
use mirrorman_core::dev::mirrors::{
    add_custom_mirror, get_mirrors_for_ecosystem, remove_custom_mirror,
};
use mirrorman_core::dev::models::{DevEcosystemKind, DevMirror, EcosystemStatus};
use mirrorman_core::dev::{
    auto_select_fastest, get_detector, reset_ecosystem_mirror, scan_ecosystems,
    set_ecosystem_mirror, test_ecosystem_mirrors,
};
use mirrorman_core::tr;

use crate::state::{set_accessible_name, toast};

struct DevState {
    statuses: Vec<EcosystemStatus>,
    benchmarked: HashMap<DevEcosystemKind, Vec<DevMirror>>,
    busy: bool,
}

type SharedDevState = Rc<RefCell<DevState>>;

pub fn build_dev_view(window: &adw::ApplicationWindow) -> adw::NavigationView {
    let nav_view = adw::NavigationView::new();
    let state: SharedDevState = Rc::new(RefCell::new(DevState {
        statuses: scan_ecosystems(),
        benchmarked: HashMap::new(),
        busy: false,
    }));

    let toolbar_view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(tr!("Developer Mirrors"), "")));
    toolbar_view.add_top_bar(&header);

    let test_all_btn = gtk4::Button::with_label(tr!("Test All"));
    test_all_btn.set_tooltip_text(Some(tr!("Benchmark all installed package managers")));
    header.pack_start(&test_all_btn);

    let auto_btn = gtk4::Button::with_label(tr!("Auto-Select"));
    auto_btn.add_css_class("suggested-action");
    auto_btn.set_tooltip_text(Some(tr!(
        "Benchmark all installed tools and apply the fastest mirror for each"
    )));
    header.pack_end(&auto_btn);

    let menu = gtk4::gio::Menu::new();
    menu.append(Some(tr!("Rescan Tools")), Some("dev.rescan"));
    menu.append(Some(tr!("Reset All to Official")), Some("dev.reset-all"));
    let menu_btn = gtk4::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(tr!("More Actions"))
        .menu_model(&menu)
        .valign(gtk4::Align::Center)
        .build();
    set_accessible_name(&menu_btn, tr!("More Actions"));
    header.pack_end(&menu_btn);

    let body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    toolbar_view.set_content(Some(&body));

    let progress_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    progress_box.set_valign(gtk4::Align::Center);
    progress_box.set_margin_end(4);
    progress_box.set_visible(false);
    let progress_ring = crate::progress_ring::ProgressRing::new(20);
    let progress_label = gtk4::Label::new(Some(""));
    progress_label.add_css_class("caption");
    progress_label.add_css_class("numeric");
    progress_label.add_css_class("dim-label");
    progress_box.append(&progress_ring.widget);
    progress_box.append(&progress_label);
    header.pack_end(&progress_box);

    let content_holder = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content_holder.set_vexpand(true);
    body.append(&content_holder);

    refresh_overview(&content_holder, &nav_view, &state, window);

    // Test All button
    {
        let state = state.clone();
        let content_holder = content_holder.clone();
        let nav_view = nav_view.clone();
        let window = window.clone();
        let progress_box = progress_box.clone();
        let progress_ring = progress_ring.clone();
        let progress_label = progress_label.clone();
        let test_all_btn_c = test_all_btn.clone();
        let auto_btn_c = auto_btn.clone();
        test_all_btn.connect_clicked(move |_| {
            if state.borrow().busy {
                return;
            }
            let kinds: Vec<DevEcosystemKind> = state
                .borrow()
                .statuses
                .iter()
                .filter(|s| s.is_installed)
                .map(|s| s.kind)
                .collect();
            if kinds.is_empty() {
                return;
            }
            state.borrow_mut().busy = true;
            test_all_btn_c.set_sensitive(false);
            auto_btn_c.set_sensitive(false);
            progress_box.set_visible(true);
            progress_ring.set_fraction(0.0);
            progress_label.set_text(tr!("Testing..."));

            let (tx, rx) = async_channel::unbounded();
            let total = kinds.len();
            std::thread::spawn(move || {
                for (i, kind) in kinds.into_iter().enumerate() {
                    let tested = test_ecosystem_mirrors(kind, 16);
                    let _ = tx.send_blocking((i + 1, total, kind, tested));
                }
            });

            let state_d = state.clone();
            let holder_d = content_holder.clone();
            let nav_d = nav_view.clone();
            let win_d = window.clone();
            let pbox = progress_box.clone();
            let pring = progress_ring.clone();
            let plbl = progress_label.clone();
            let tb = test_all_btn_c.clone();
            let ab = auto_btn_c.clone();
            glib::spawn_future_local(async move {
                while let Ok((done, total, kind, tested)) = rx.recv().await {
                    state_d.borrow_mut().benchmarked.insert(kind, tested);
                    let pct = done as f64 / total as f64;
                    pring.set_fraction(pct);
                    plbl.set_text(&format!("Testing {done} / {total} ({:.0}%)", pct * 100.0));
                    refresh_overview(&holder_d, &nav_d, &state_d, &win_d);
                }
                state_d.borrow_mut().busy = false;
                tb.set_sensitive(true);
                ab.set_sensitive(true);
                pbox.set_visible(false);
                toast(&win_d, tr!("Developer mirror benchmark complete"));
            });
        });
    }

    // Auto-Select Fastest button
    {
        let state = state.clone();
        let content_holder = content_holder.clone();
        let nav_view = nav_view.clone();
        let window = window.clone();
        let progress_box = progress_box.clone();
        let progress_ring = progress_ring.clone();
        let progress_label = progress_label.clone();
        let test_all_btn_c = test_all_btn.clone();
        let auto_btn_c = auto_btn.clone();
        auto_btn.connect_clicked(move |_| {
            if state.borrow().busy {
                return;
            }
            state.borrow_mut().busy = true;
            test_all_btn_c.set_sensitive(false);
            auto_btn_c.set_sensitive(false);
            progress_box.set_visible(true);
            progress_ring.set_spinning(true);
            progress_label.set_text(tr!("Auto-selecting..."));

            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let results = auto_select_fastest(16);
                let updated = scan_ecosystems();
                let _ = tx.send_blocking((results, updated));
            });

            let state_d = state.clone();
            let holder_d = content_holder.clone();
            let nav_d = nav_view.clone();
            let win_d = window.clone();
            let pbox = progress_box.clone();
            let tb = test_all_btn_c.clone();
            let ab = auto_btn_c.clone();
            glib::spawn_future_local(async move {
                if let Ok((results, updated)) = rx.recv().await {
                    let ok_count = results.iter().filter(|(_, r)| r.is_ok()).count();
                    state_d.borrow_mut().statuses = updated;
                    state_d.borrow_mut().busy = false;
                    tb.set_sensitive(true);
                    ab.set_sensitive(true);
                    pbox.set_visible(false);
                    refresh_overview(&holder_d, &nav_d, &state_d, &win_d);
                    toast(
                        &win_d,
                        &format!("Updated {ok_count} developer tool(s) to fastest mirrors"),
                    );
                }
            });
        });
    }

    // Overflow actions scoped to `dev` group
    let action_group = gtk4::gio::SimpleActionGroup::new();
    {
        let act_rescan = gtk4::gio::SimpleAction::new("rescan", None);
        let state_r = state.clone();
        let holder_r = content_holder.clone();
        let nav_r = nav_view.clone();
        let win_r = window.clone();
        act_rescan.connect_activate(move |_, _| {
            state_r.borrow_mut().statuses = scan_ecosystems();
            refresh_overview(&holder_r, &nav_r, &state_r, &win_r);
            toast(&win_r, tr!("Rescanned installed developer tools"));
        });
        action_group.add_action(&act_rescan);

        let act_reset_all = gtk4::gio::SimpleAction::new("reset-all", None);
        let state_x = state.clone();
        let holder_x = content_holder.clone();
        let nav_x = nav_view.clone();
        let win_x = window.clone();
        act_reset_all.connect_activate(move |_, _| {
            let dialog = adw::AlertDialog::new(
                Some(tr!("Reset All Developer Mirrors?")),
                Some(tr!(
                    "This restores all installed package managers to their official upstream registries."
                )),
            );
            dialog.add_response("cancel", tr!("Cancel"));
            dialog.add_response("reset", tr!("Reset All"));
            dialog.set_response_appearance("reset", ResponseAppearance::Destructive);

            let state_c = state_x.clone();
            let holder_c = holder_x.clone();
            let nav_c = nav_x.clone();
            let win_c = win_x.clone();
            dialog.connect_response(None, move |_, resp| {
                if resp != "reset" {
                    return;
                }
                let kinds: Vec<DevEcosystemKind> = state_c
                    .borrow()
                    .statuses
                    .iter()
                    .filter(|s| s.is_installed)
                    .map(|s| s.kind)
                    .collect();
                for kind in kinds {
                    let _ = reset_ecosystem_mirror(kind);
                }
                state_c.borrow_mut().statuses = scan_ecosystems();
                refresh_overview(&holder_c, &nav_c, &state_c, &win_c);
                toast(&win_c, tr!("Restored official upstream mirrors"));
            });
            dialog.present(Some(&win_x));
        });
        action_group.add_action(&act_reset_all);
    }
    toolbar_view.insert_action_group("dev", Some(&action_group));

    let overview_page = adw::NavigationPage::new(&toolbar_view, tr!("Developer Mirrors"));
    nav_view.push(&overview_page);
    nav_view
}

fn refresh_overview(
    holder: &gtk4::Box,
    nav_view: &adw::NavigationView,
    state: &SharedDevState,
    window: &adw::ApplicationWindow,
) {
    while let Some(c) = holder.first_child() {
        holder.remove(&c);
    }

    let page = adw::PreferencesPage::new();
    let statuses = state.borrow().statuses.clone();
    let installed: Vec<EcosystemStatus> = statuses.iter().filter(|s| s.is_installed).cloned().collect();
    let uninstalled: Vec<EcosystemStatus> = statuses.iter().filter(|s| !s.is_installed).cloned().collect();

    if installed.is_empty() {
        let empty = adw::StatusPage::builder()
            .icon_name("application-x-executable-symbolic")
            .title(tr!("No Developer Tools Detected"))
            .description(tr!(
                "Install pip, npm, cargo, go, gem, or composer to manage their mirrors here."
            ))
            .build();
        holder.append(&empty);
        return;
    }

    let group = adw::PreferencesGroup::builder()
        .title(tr!("Installed"))
        .build();

    for status in installed {
        let subtitle = status
            .active_mirror_name
            .as_deref()
            .or(status.current_mirror.as_deref())
            .unwrap_or(tr!("Official default"));

        let row = adw::ActionRow::builder()
            .title(&status.name)
            .subtitle(subtitle)
            .activatable(true)
            .build();

        if let Some(tested) = state.borrow().benchmarked.get(&status.kind) {
            if let Some(curr) = &status.current_mirror {
                if let Some(m) = tested
                    .iter()
                    .find(|m| m.url.trim_end_matches('/') == curr.trim_end_matches('/'))
                {
                    if let Some(ms) = m.speed {
                        row.add_suffix(&latency_label(ms));
                    }
                }
            }
        }

        row.add_suffix(&gtk4::Image::from_icon_name("go-next-symbolic"));

        let kind = status.kind;
        let nav_c = nav_view.clone();
        let state_c = state.clone();
        let holder_c = holder.clone();
        let win_c = window.clone();
        row.connect_activated(move |_| {
            open_detail_page(kind, &nav_c, &state_c, &holder_c, &win_c);
        });
        group.add(&row);
    }
    page.add(&group);

    if !uninstalled.is_empty() {
        let other = adw::PreferencesGroup::builder()
            .title(tr!("Not Installed"))
            .build();
        for status in uninstalled {
            let row = adw::ActionRow::builder()
                .title(&status.name)
                .subtitle(format!("'{}' not found in PATH", status.command))
                .sensitive(false)
                .build();
            other.add(&row);
        }
        page.add(&other);
    }

    holder.append(&page);
}

fn open_detail_page(
    kind: DevEcosystemKind,
    nav_view: &adw::NavigationView,
    state: &SharedDevState,
    overview_holder: &gtk4::Box,
    window: &adw::ApplicationWindow,
) {
    let toolbar_view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(kind.display_name(), "")));
    toolbar_view.add_top_bar(&header);

    let add_btn = gtk4::Button::with_label(tr!("Add Custom"));
    header.pack_end(&add_btn);

    let test_btn = gtk4::Button::with_label(tr!("Test"));
    test_btn.add_css_class("suggested-action");
    header.pack_end(&test_btn);

    let search_filter = Rc::new(RefCell::new(String::new()));
    rebuild_detail(
        kind,
        &toolbar_view,
        nav_view,
        state,
        overview_holder,
        window,
        &search_filter,
    );

    // Test mirrors for this ecosystem
    {
        let tb = toolbar_view.clone();
        let nav = nav_view.clone();
        let st = state.clone();
        let ov = overview_holder.clone();
        let win = window.clone();
        let btn = test_btn.clone();
        let sf = search_filter.clone();
        test_btn.connect_clicked(move |_| {
            btn.set_sensitive(false);
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let tested = test_ecosystem_mirrors(kind, 16);
                let _ = tx.send_blocking(tested);
            });
            let tb_d = tb.clone();
            let nav_d = nav.clone();
            let st_d = st.clone();
            let ov_d = ov.clone();
            let win_d = win.clone();
            let btn_d = btn.clone();
            let sf_d = sf.clone();
            glib::spawn_future_local(async move {
                if let Ok(tested) = rx.recv().await {
                    st_d.borrow_mut().benchmarked.insert(kind, tested);
                    rebuild_detail(kind, &tb_d, &nav_d, &st_d, &ov_d, &win_d, &sf_d);
                    refresh_overview(&ov_d, &nav_d, &st_d, &win_d);
                    btn_d.set_sensitive(true);
                    toast(&win_d, tr!("Mirror test complete"));
                }
            });
        });
    }

    // Add Custom mirror dialog
    {
        let tb = toolbar_view.clone();
        let nav = nav_view.clone();
        let st = state.clone();
        let ov = overview_holder.clone();
        let win = window.clone();
        let sf = search_filter.clone();
        add_btn.connect_clicked(move |_| {
            let dialog = adw::AlertDialog::new(
                Some(tr!("Add Custom Mirror")),
                Some(&format!("Add a custom mirror URL for {}", kind.display_name())),
            );
            let content = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
            let name_entry = gtk4::Entry::new();
            name_entry.set_placeholder_text(Some(tr!("Mirror name (e.g. Company Proxy)")));
            let url_entry = gtk4::Entry::new();
            url_entry.set_placeholder_text(Some(tr!("https://mirror.example.com/")));
            content.append(&name_entry);
            content.append(&url_entry);
            dialog.set_extra_child(Some(&content));
            dialog.add_response("cancel", tr!("Cancel"));
            dialog.add_response("add", tr!("Add"));
            dialog.set_response_appearance("add", ResponseAppearance::Suggested);

            let tb_c = tb.clone();
            let nav_c = nav.clone();
            let st_c = st.clone();
            let ov_c = ov.clone();
            let win_c = win.clone();
            let sf_c = sf.clone();
            dialog.connect_response(None, move |_, resp| {
                if resp != "add" {
                    return;
                }
                match add_custom_mirror(kind, name_entry.text().as_str(), url_entry.text().as_str()) {
                    Ok(_) => {
                        st_c.borrow_mut().benchmarked.remove(&kind);
                        rebuild_detail(kind, &tb_c, &nav_c, &st_c, &ov_c, &win_c, &sf_c);
                        toast(&win_c, tr!("Custom mirror added"));
                    }
                    Err(e) => {
                        crate::state::alert(&win_c, tr!("Invalid Mirror"), &e);
                    }
                }
            });
            dialog.present(Some(&win));
        });
    }

    nav_view.push(&adw::NavigationPage::new(&toolbar_view, kind.display_name()));
}

#[allow(clippy::too_many_arguments)]
fn rebuild_detail(
    kind: DevEcosystemKind,
    toolbar_view: &adw::ToolbarView,
    nav_view: &adw::NavigationView,
    state: &SharedDevState,
    overview_holder: &gtk4::Box,
    window: &adw::ApplicationWindow,
    search_filter: &Rc<RefCell<String>>,
) {
    let status = get_detector(kind).get_status(get_mirrors_for_ecosystem(kind));
    if let Some(s) = state.borrow_mut().statuses.iter_mut().find(|s| s.kind == kind) {
        *s = status.clone();
    }

    let page = adw::PreferencesPage::new();

    // Configuration group
    let cfg_group = adw::PreferencesGroup::builder()
        .title(tr!("Configuration"))
        .build();

    let curr_url = status.current_mirror.clone();
    let curr_row = adw::ActionRow::builder()
        .title(tr!("Current Mirror"))
        .subtitle(curr_url.as_deref().unwrap_or(tr!("Official default")))
        .build();
    if let Some(url) = curr_url {
        let copy_btn = gtk4::Button::from_icon_name("edit-copy-symbolic");
        copy_btn.add_css_class("flat");
        copy_btn.set_valign(gtk4::Align::Center);
        copy_btn.set_tooltip_text(Some(tr!("Copy Mirror URL")));
        set_accessible_name(&copy_btn, tr!("Copy Mirror URL"));
        let win_c = window.clone();
        copy_btn.connect_clicked(move |_| {
            if let Some(d) = gtk4::gdk::Display::default() {
                d.clipboard().set_text(&url);
            }
            toast(&win_c, tr!("Mirror URL copied"));
        });
        curr_row.add_suffix(&copy_btn);
    }
    cfg_group.add(&curr_row);

    if let Some(path) = status.config_path.clone() {
        let path_row = adw::ActionRow::builder()
            .title(tr!("Config File"))
            .subtitle(&path)
            .build();
        let copy_btn = gtk4::Button::from_icon_name("edit-copy-symbolic");
        copy_btn.add_css_class("flat");
        copy_btn.set_valign(gtk4::Align::Center);
        copy_btn.set_tooltip_text(Some(tr!("Copy File Path")));
        set_accessible_name(&copy_btn, tr!("Copy File Path"));
        let win_c = window.clone();
        copy_btn.connect_clicked(move |_| {
            if let Some(d) = gtk4::gdk::Display::default() {
                d.clipboard().set_text(&path);
            }
            toast(&win_c, tr!("Config path copied"));
        });
        path_row.add_suffix(&copy_btn);
        cfg_group.add(&path_row);
    }

    let reset_row = adw::ActionRow::builder()
        .title(tr!("Restore Official Upstream"))
        .subtitle(tr!("Revert to the default registry"))
        .build();
    let reset_btn = gtk4::Button::with_label(tr!("Restore"));
    reset_btn.set_valign(gtk4::Align::Center);
    {
        let tb = toolbar_view.clone();
        let nav = nav_view.clone();
        let st = state.clone();
        let ov = overview_holder.clone();
        let win = window.clone();
        let sf = search_filter.clone();
        reset_btn.connect_clicked(move |_| match reset_ecosystem_mirror(kind) {
            Ok(()) => {
                rebuild_detail(kind, &tb, &nav, &st, &ov, &win, &sf);
                refresh_overview(&ov, &nav, &st, &win);
                toast(&win, tr!("Restored official mirror"));
            }
            Err(e) => crate::state::alert(&win, tr!("Reset Failed"), &e),
        });
    }
    reset_row.add_suffix(&reset_btn);
    cfg_group.add(&reset_row);
    page.add(&cfg_group);

    // Candidate mirrors group
    let mirrors_group = adw::PreferencesGroup::builder()
        .title(tr!("Mirrors"))
        .build();

    let search = gtk4::SearchEntry::new();
    search.set_placeholder_text(Some(tr!("Filter mirrors...")));
    search.set_text(&search_filter.borrow());
    search.set_margin_bottom(8);
    mirrors_group.add(&search);

    let mirror_list = gtk4::ListBox::new();
    mirror_list.set_selection_mode(gtk4::SelectionMode::None);
    mirror_list.add_css_class("boxed-list");
    mirrors_group.add(&mirror_list);

    let candidates = state
        .borrow()
        .benchmarked
        .get(&kind)
        .cloned()
        .unwrap_or_else(|| status.mirrors.clone());

    let fill_candidates = {
        let mirror_list = mirror_list.clone();
        let current_mirror = status.current_mirror.clone();
        let tb = toolbar_view.clone();
        let nav = nav_view.clone();
        let st = state.clone();
        let ov = overview_holder.clone();
        let win = window.clone();
        let sf = search_filter.clone();
        move |query_raw: &str| {
            while let Some(c) = mirror_list.first_child() {
                mirror_list.remove(&c);
            }
            let query = query_raw.to_lowercase();
            let mut count = 0usize;
            for mirror in &candidates {
                if !query.is_empty()
                    && !mirror.name.to_lowercase().contains(&query)
                    && !mirror.url.to_lowercase().contains(&query)
                    && !mirror.country.to_lowercase().contains(&query)
                {
                    continue;
                }
                count += 1;
                let is_active = current_mirror
                    .as_deref()
                    .map(|c| c.trim_end_matches('/') == mirror.url.trim_end_matches('/'))
                    .unwrap_or(false);

                let row = adw::ActionRow::builder()
                    .title(&mirror.name)
                    .subtitle(&mirror.url)
                    .title_lines(1)
                    .subtitle_lines(1)
                    .build();

                if let Some(ms) = mirror.speed {
                    row.add_suffix(&latency_label(ms));
                }

                if mirror.country == "Custom" {
                    let del_btn = gtk4::Button::from_icon_name("user-trash-symbolic");
                    del_btn.add_css_class("flat");
                    del_btn.set_valign(gtk4::Align::Center);
                    del_btn.set_tooltip_text(Some(tr!("Remove Custom Mirror")));
                    set_accessible_name(&del_btn, tr!("Remove Custom Mirror"));
                    let url = mirror.url.clone();
                    let tb_c = tb.clone();
                    let nav_c = nav.clone();
                    let st_c = st.clone();
                    let ov_c = ov.clone();
                    let win_c = win.clone();
                    let sf_c = sf.clone();
                    del_btn.connect_clicked(move |_| {
                        if let Err(e) = remove_custom_mirror(kind, &url) {
                            crate::state::alert(&win_c, tr!("Remove Failed"), &e);
                            return;
                        }
                        st_c.borrow_mut().benchmarked.remove(&kind);
                        rebuild_detail(kind, &tb_c, &nav_c, &st_c, &ov_c, &win_c, &sf_c);
                        toast(&win_c, tr!("Custom mirror removed"));
                    });
                    row.add_suffix(&del_btn);
                }

                if is_active {
                    let active = gtk4::Label::new(Some(tr!("Active")));
                    active.add_css_class("success");
                    active.set_valign(gtk4::Align::Center);
                    row.add_suffix(&active);
                } else {
                    let use_btn = gtk4::Button::with_label(tr!("Use"));
                    use_btn.set_valign(gtk4::Align::Center);
                    let m_name = mirror.name.clone();
                    let tb_c = tb.clone();
                    let nav_c = nav.clone();
                    let st_c = st.clone();
                    let ov_c = ov.clone();
                    let win_c = win.clone();
                    let sf_c = sf.clone();
                    use_btn.connect_clicked(move |_| match set_ecosystem_mirror(kind, &m_name) {
                        Ok(_) => {
                            rebuild_detail(kind, &tb_c, &nav_c, &st_c, &ov_c, &win_c, &sf_c);
                            refresh_overview(&ov_c, &nav_c, &st_c, &win_c);
                            toast(&win_c, &format!("Switched to {m_name}"));
                        }
                        Err(e) => crate::state::alert(&win_c, tr!("Switch Failed"), &e),
                    });
                    row.add_suffix(&use_btn);
                }

                mirror_list.append(&row);
            }
            if count == 0 {
                let empty = adw::ActionRow::builder()
                    .title(tr!("No matching mirrors"))
                    .subtitle(tr!("Try a different search query"))
                    .sensitive(false)
                    .build();
                mirror_list.append(&empty);
            }
        }
    };

    fill_candidates(&search_filter.borrow());
    {
        let sf = search_filter.clone();
        search.connect_search_changed(move |entry| {
            let text = entry.text().to_string();
            *sf.borrow_mut() = text.clone();
            fill_candidates(&text);
        });
    }

    page.add(&mirrors_group);
    toolbar_view.set_content(Some(&page));
}

fn latency_label(ms: f64) -> gtk4::Label {
    let lbl = gtk4::Label::new(Some(&format!("{ms:.0} ms")));
    lbl.add_css_class("numeric");
    lbl.set_valign(gtk4::Align::Center);
    if ms < 120.0 {
        lbl.add_css_class("success");
    } else if ms < 300.0 {
        lbl.add_css_class("warning");
    } else {
        lbl.add_css_class("error");
    }
    lbl
}
