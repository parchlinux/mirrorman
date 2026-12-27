mod dev_view;
mod dialogs;
mod filters;
mod mirror_view;
mod mirrorlist_editor;
mod pacman_settings;
mod progress_ring;
mod repos_view;
mod state;

use mirrorman_core::i18n;
use mirrorman_core::mirror_manager::{Mirror, MirrorManager, SortMode};
use mirrorman_core::repo_config;
use mirrorman_core::sync_manager;
use mirrorman_core::tr;
use mirrorman_core::utils;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use adw::prelude::*;
use adw::ResponseAppearance;
use gtk4::glib;

use mirror_view::render_mirror_list;
use state::{
    alert, inform, set_accessible_name, set_loading, toast, AppEvent, AppUiState, LoadingWidgets,
    SwitchState,
};

static APP_ID: &str = "com.parchlinux.mirrorman";

fn make_nav_row(icon_name: &str, label: &str) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    let hbox = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    hbox.set_margin_top(6);
    hbox.set_margin_bottom(6);
    hbox.set_margin_start(8);
    hbox.set_margin_end(8);
    hbox.append(&gtk4::Image::from_icon_name(icon_name));
    let lbl = gtk4::Label::new(Some(label));
    lbl.set_halign(gtk4::Align::Start);
    hbox.append(&lbl);
    row.set_child(Some(&hbox));
    row
}

fn render_discovered_list(
    scroll: &gtk4::ScrolledWindow,
    list: &gtk4::ListBox,
    discovered: &[Mirror],
    filter: &str,
    has_fetched: bool,
    mm: &Arc<Mutex<MirrorManager>>,
    on_added: &Rc<dyn Fn()>,
) {
    while let Some(c) = list.first_child() {
        list.remove(&c);
    }

    if discovered.is_empty() {
        let status = if has_fetched {
            adw::StatusPage::builder()
                .icon_name("system-search-symbolic")
                .title(tr!("No Mirrors Found"))
                .description(tr!(
                    "Try allowing more protocols, countries, or turning off 'Up-to-date only'."
                ))
                .build()
        } else {
            adw::StatusPage::builder()
                .icon_name("network-server-symbolic")
                .title(tr!("Find Mirrors"))
                .description(tr!(
                    "Choose filters above and click 'Get Mirrors' to discover Arch Linux mirrors."
                ))
                .build()
        };
        scroll.set_child(Some(&status));
        return;
    }

    let q = filter.to_lowercase();
    let active_urls: std::collections::HashSet<String> = mm
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .mirrors
        .iter()
        .map(|m| m.url.trim_end_matches('/').to_string())
        .collect();

    let mut shown = 0usize;
    for m in discovered {
        if !q.is_empty()
            && !m.url.to_lowercase().contains(&q)
            && !m.country.to_lowercase().contains(&q)
            && !m.protocol.to_lowercase().contains(&q)
        {
            continue;
        }
        shown += 1;
        if shown > 40 {
            break;
        }

        let row = adw::ActionRow::new();
        row.set_title(&m.url);
        row.set_title_lines(1);
        row.set_subtitle_lines(1);

        let mut meta = Vec::new();
        if !m.country.is_empty() {
            meta.push(m.country.clone());
        }
        meta.push(m.protocol.to_uppercase());
        if m.ipv6 {
            meta.push("IPv6".to_string());
        }
        if let Some(score) = m.score {
            meta.push(format!("score {score:.1}"));
        }
        row.set_subtitle(&meta.join(" · "));

        let norm = m.url.trim_end_matches('/').to_string();
        if active_urls.contains(&norm) {
            let added_lbl = gtk4::Label::new(Some(tr!("Added")));
            added_lbl.add_css_class("dim-label");
            added_lbl.set_valign(gtk4::Align::Center);
            row.add_suffix(&added_lbl);
        } else {
            let add_btn = gtk4::Button::with_label(tr!("Add"));
            add_btn.set_valign(gtk4::Align::Center);
            let mm_c = mm.clone();
            let mirror_c = m.clone();
            let on_added_c = on_added.clone();
            add_btn.connect_clicked(move |btn| {
                {
                    let mut mgr = mm_c.lock().unwrap_or_else(|e| e.into_inner());
                    let key = mirror_c.url.trim_end_matches('/');
                    if !mgr
                        .mirrors
                        .iter()
                        .any(|x| x.url.trim_end_matches('/') == key)
                    {
                        mgr.mirrors.push(mirror_c.clone());
                    }
                }
                btn.set_label(tr!("Added"));
                btn.set_sensitive(false);
                on_added_c();
            });
            row.add_suffix(&add_btn);
        }

        list.append(&row);
    }

    if shown == 0 {
        let empty = adw::StatusPage::builder()
            .icon_name("system-search-symbolic")
            .title(tr!("No Matches"))
            .description(tr!("Try a different search query."))
            .build();
        scroll.set_child(Some(&empty));
    } else {
        scroll.set_child(Some(list));
    }
}

fn build_ui(app: &adw::Application) {
    let window = adw::ApplicationWindow::new(app);
    window.set_title(Some(tr!("MirrorMan")));
    window.set_icon_name(Some("com.parchlinux.mirrorman"));
    window.set_default_size(980, 660);
    window.set_size_request(360, 480);

    // Restore saved window size
    {
        let state_path = glib::user_config_dir()
            .join("mirrorman")
            .join("window-state");
        if let Ok(content) = std::fs::read_to_string(&state_path) {
            let parts: Vec<&str> = content.trim().split(',').collect();
            if parts.len() == 2 {
                if let (Ok(w), Ok(h)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
                    window.set_default_size(w.max(360), h.max(480));
                }
            }
        }
    }

    // Shared state:
    // - `mm.mirrors` = Active Mirrorlist (mirrors user is testing, ranking, toggling, syncing)
    // - `discovered` = Fetched candidates from the Arch Linux API on the Discover (Mirrors) page
    let mm = Arc::new(Mutex::new(MirrorManager::new()));
    let discovered: Rc<RefCell<Vec<Mirror>>> = Rc::new(RefCell::new(Vec::new()));
    let rc = Arc::new(Mutex::new(repo_config::RepoConfig::new()));
    let ui_state = Rc::new(RefCell::new(AppUiState::default()));
    let repo_switches: Rc<RefCell<HashMap<String, SwitchState>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let custom_repo_rows: Rc<RefCell<HashMap<String, adw::ActionRow>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let active_search_filter = Rc::new(RefCell::new(String::new()));
    let discover_search_filter = Rc::new(RefCell::new(String::new()));
    let (tx, rx) = async_channel::unbounded::<AppEvent>();

    // Native adaptive NavigationSplitView
    let split_view = adw::NavigationSplitView::new();
    split_view.set_min_sidebar_width(180.0);
    split_view.set_max_sidebar_width(240.0);
    split_view.set_sidebar_width_fraction(0.22);

    let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        860.0,
        adw::LengthUnit::Sp,
    ));
    breakpoint.add_setter(&split_view, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(breakpoint);

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&split_view));
    window.set_content(Some(&toast_overlay));

    // Sidebar navigation
    let sidebar_toolbar = adw::ToolbarView::new();
    let sidebar_header = adw::HeaderBar::new();
    sidebar_header.set_title_widget(Some(&adw::WindowTitle::new(tr!("MirrorMan"), "")));
    sidebar_toolbar.add_top_bar(&sidebar_header);

    let sidebar_scroll = gtk4::ScrolledWindow::new();
    sidebar_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    sidebar_scroll.set_vexpand(true);
    let sidebar_box = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    sidebar_box.set_margin_top(6);
    sidebar_scroll.set_child(Some(&sidebar_box));
    sidebar_toolbar.set_content(Some(&sidebar_scroll));

    let nav_list = gtk4::ListBox::new();
    nav_list.set_selection_mode(gtk4::SelectionMode::Single);
    nav_list.add_css_class("navigation-sidebar");
    let nav_active = make_nav_row("document-edit-symbolic", tr!("Active Mirrorlist"));
    let nav_discover = make_nav_row("network-server-symbolic", tr!("Find Mirrors"));
    let nav_dev = make_nav_row("applications-development-symbolic", tr!("Developer"));
    let nav_repos = make_nav_row("folder-symbolic", tr!("Repositories"));
    let nav_maint = make_nav_row("preferences-system-symbolic", tr!("Maintenance"));
    nav_list.append(&nav_active);
    nav_list.append(&nav_discover);
    nav_list.append(&nav_dev);
    nav_list.append(&nav_repos);
    nav_list.append(&nav_maint);
    nav_list.select_row(Some(&nav_active));
    sidebar_box.append(&nav_list);

    let sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);
    sep.set_margin_start(12);
    sep.set_margin_end(12);
    sep.set_margin_top(4);
    sep.set_margin_bottom(4);
    sidebar_box.append(&sep);

    let tools_list = gtk4::ListBox::new();
    tools_list.set_selection_mode(gtk4::SelectionMode::None);
    tools_list.add_css_class("navigation-sidebar");
    tools_list.append(&make_nav_row("folder-saved-search-symbolic", tr!("Templates")));
    tools_list.append(&make_nav_row("document-open-recent-symbolic", tr!("History")));
    tools_list.append(&make_nav_row("help-about-symbolic", tr!("About")));
    sidebar_box.append(&tools_list);

    split_view.set_sidebar(Some(&adw::NavigationPage::new(
        &sidebar_toolbar,
        tr!("MirrorMan"),
    )));

    // Content stack
    let content_stack = gtk4::Stack::new();
    content_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    content_stack.set_transition_duration(120);
    let content_page = adw::NavigationPage::new(&content_stack, tr!("Active Mirrorlist"));
    split_view.set_content(Some(&content_page));

    // ══════════════════════════════════════════
    // View 1: Active Mirrorlist (test, rank, sort, toggle, sync)
    // ══════════════════════════════════════════
    let active_toolbar_view = adw::ToolbarView::new();
    let active_header = adw::HeaderBar::new();
    active_header.set_title_widget(Some(&adw::WindowTitle::new(tr!("Active Mirrorlist"), "")));
    active_toolbar_view.add_top_bar(&active_header);

    let rank_btn = gtk4::Button::with_label(tr!("Test"));
    rank_btn.set_tooltip_text(Some(tr!("Benchmark active mirrors and rank by latency")));
    rank_btn.set_sensitive(false);
    active_header.pack_start(&rank_btn);

    let sync_btn = gtk4::Button::with_label(tr!("Sync"));
    sync_btn.add_css_class("suggested-action");
    sync_btn.set_tooltip_text(Some(tr!("Preview diff, save mirrorlist, and sync pacman")));
    sync_btn.set_sensitive(false);
    active_header.pack_end(&sync_btn);

    let actions_menu = gtk4::gio::Menu::new();
    actions_menu.append(Some(tr!("Add Custom Mirror")), Some("win.add-custom"));
    actions_menu.append(Some(tr!("Best Setup")), Some("win.best-setup"));
    actions_menu.append(Some(tr!("Check Availability")), Some("win.check-avail"));
    actions_menu.append(Some(tr!("Edit Raw Text")), Some("win.edit-raw"));
    actions_menu.append(Some(tr!("Reload from Disk")), Some("win.reload-disk"));
    actions_menu.append(Some(tr!("Copy Mirrorlist")), Some("win.copy-config"));
    let bulk_section = gtk4::gio::Menu::new();
    bulk_section.append(Some(tr!("Enable All")), Some("win.enable-all"));
    bulk_section.append(Some(tr!("Disable All")), Some("win.disable-all"));
    actions_menu.append_section(None, &bulk_section);

    let actions_menu_btn = gtk4::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(tr!("More Actions"))
        .menu_model(&actions_menu)
        .valign(gtk4::Align::Center)
        .build();
    set_accessible_name(&actions_menu_btn, tr!("More Actions"));
    active_header.pack_end(&actions_menu_btn);

    // Shared ActivityHub broadcasts progress ring state to every view's header bar.
    let activity = state::ActivityHub::new();

    // Progress ring in Active Mirrorlist header bar (with Stop button for speed tests)
    let stop_btn = activity
        .attach_to_header(&active_header, true)
        .expect("stop button created");

    let active_body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    active_toolbar_view.set_content(Some(&active_body));

    let control_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    control_bar.set_margin_start(16);
    control_bar.set_margin_end(16);
    control_bar.set_margin_top(10);
    control_bar.set_margin_bottom(6);

    let search_entry = gtk4::SearchEntry::new();
    search_entry.set_placeholder_text(Some(tr!("Filter active mirrors...")));
    search_entry.set_hexpand(true);
    search_entry.set_sensitive(false);
    control_bar.append(&search_entry);

    let sort_dropdown = gtk4::DropDown::from_strings(&[
        tr!("Speed"),
        tr!("Health"),
        tr!("Country"),
        tr!("Age"),
        tr!("Reliability"),
    ]);
    sort_dropdown.set_valign(gtk4::Align::Center);
    sort_dropdown.set_sensitive(false);
    set_accessible_name(&sort_dropdown, tr!("Sort mirrors by"));
    control_bar.append(&sort_dropdown);
    active_body.append(&control_bar);

    let status_label = gtk4::Label::new(Some(""));
    status_label.add_css_class("caption");
    status_label.add_css_class("dim-label");
    status_label.add_css_class("numeric");
    status_label.set_halign(gtk4::Align::Start);
    status_label.set_margin_start(20);
    status_label.set_margin_top(2);
    status_label.set_margin_bottom(8);
    active_body.append(&status_label);

    let mirror_scroll = gtk4::ScrolledWindow::new();
    mirror_scroll.set_vexpand(true);
    mirror_scroll.set_propagate_natural_width(false);
    mirror_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    active_body.append(&mirror_scroll);

    let mirror_list = gtk4::ListBox::new();
    mirror_list.set_selection_mode(gtk4::SelectionMode::None);
    mirror_list.add_css_class("boxed-list");
    mirror_list.set_margin_top(4);
    mirror_list.set_margin_bottom(16);
    mirror_list.set_margin_start(16);
    mirror_list.set_margin_end(16);

    content_stack.add_named(&active_toolbar_view, Some("active"));

    // ══════════════════════════════════════════
    // View 2: Find Mirrors (fetch & add to active)
    // ══════════════════════════════════════════
    let discover_toolbar_view = adw::ToolbarView::new();
    let discover_header = adw::HeaderBar::new();
    discover_header.set_title_widget(Some(&adw::WindowTitle::new(tr!("Find Mirrors"), "")));
    discover_toolbar_view.add_top_bar(&discover_header);

    let fetch_btn = gtk4::Button::with_label(tr!("Get Mirrors"));
    fetch_btn.add_css_class("suggested-action");
    fetch_btn.set_tooltip_text(Some(tr!("Fetch fresh Arch Linux mirrors (Ctrl+R)")));
    discover_header.pack_start(&fetch_btn);

    let add_iran_btn = gtk4::Button::with_label(tr!("Add Iranian"));
    add_iran_btn.set_tooltip_text(Some(tr!("Add curated Iranian mirrors to your active list")));
    discover_header.pack_end(&add_iran_btn);
    activity.attach_to_header(&discover_header, false);

    let discover_body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    discover_toolbar_view.set_content(Some(&discover_body));

    let fc = filters::build_filter_controls(&window);
    fc.list.set_margin_top(10);
    discover_body.append(&fc.list);

    let discover_search = gtk4::SearchEntry::new();
    discover_search.set_placeholder_text(Some(tr!("Filter discovered mirrors...")));
    discover_search.set_margin_start(16);
    discover_search.set_margin_end(16);
    discover_search.set_margin_bottom(8);
    discover_body.append(&discover_search);

    let discover_scroll = gtk4::ScrolledWindow::new();
    discover_scroll.set_vexpand(true);
    discover_scroll.set_propagate_natural_width(false);
    discover_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    discover_body.append(&discover_scroll);

    let discover_list = gtk4::ListBox::new();
    discover_list.set_selection_mode(gtk4::SelectionMode::None);
    discover_list.add_css_class("boxed-list");
    discover_list.set_margin_top(4);
    discover_list.set_margin_bottom(16);
    discover_list.set_margin_start(16);
    discover_list.set_margin_end(16);

    content_stack.add_named(&discover_toolbar_view, Some("discover"));

    // View 3: Developer Mirrors
    let dev_nav_view = dev_view::build_dev_view(&window);
    content_stack.add_named(&dev_nav_view, Some("dev"));

    // View 4: Repositories
    let repos_view = repos_view::build_repos_view(
        &window,
        rc.clone(),
        tx.clone(),
        activity.clone(),
        &repo_switches,
        &custom_repo_rows,
    );
    activity.attach_to_header(&repos_view.header, false);
    content_stack.add_named(&repos_view.widget, Some("repos"));

    // View 5: Maintenance
    let maint_toolbar_view = adw::ToolbarView::new();
    let maint_header = adw::HeaderBar::new();
    maint_header.set_title_widget(Some(&adw::WindowTitle::new(tr!("Maintenance"), "")));
    activity.attach_to_header(&maint_header, false);
    maint_toolbar_view.add_top_bar(&maint_header);

    let maint_page = pacman_settings::build_settings_page(&window, activity.clone());

    let sys_group = adw::PreferencesGroup::new();
    sys_group.set_title(tr!("System Actions"));
    sys_group.set_description(Some(tr!("Common pacman maintenance tasks")));

    let backup_row = adw::ActionRow::new();
    backup_row.set_title(tr!("Backup Mirrorlist"));
    backup_row.set_subtitle(tr!("Save a timestamped copy under /etc/pacman.d/"));
    let backup_btn = gtk4::Button::with_label(tr!("Backup"));
    backup_btn.set_valign(gtk4::Align::Center);
    backup_row.add_suffix(&backup_btn);
    sys_group.add(&backup_row);

    let clean_row = adw::ActionRow::new();
    clean_row.set_title(tr!("Clean Package Cache"));
    clean_row.set_subtitle(tr!("Remove uninstalled package archives"));
    let clean_btn = gtk4::Button::with_label(tr!("Clean Cache"));
    clean_btn.set_valign(gtk4::Align::Center);
    clean_row.add_suffix(&clean_btn);
    sys_group.add(&clean_row);

    let update_row = adw::ActionRow::new();
    update_row.set_title(tr!("Update System"));
    update_row.set_subtitle(tr!("Run pacman -Syu in a terminal"));
    let update_btn = gtk4::Button::with_label(tr!("Open Terminal"));
    update_btn.set_valign(gtk4::Align::Center);
    update_row.add_suffix(&update_btn);
    sys_group.add(&update_row);

    maint_page.add(&sys_group);
    maint_toolbar_view.set_content(Some(&maint_page));
    content_stack.add_named(&maint_toolbar_view, Some("maintenance"));

    // Sidebar navigation
    {
        let content_stack = content_stack.clone();
        let content_page = content_page.clone();
        let split_view = split_view.clone();
        nav_list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            match row.index() {
                0 => {
                    content_stack.set_visible_child_name("active");
                    content_page.set_title(tr!("Active Mirrorlist"));
                }
                1 => {
                    content_stack.set_visible_child_name("discover");
                    content_page.set_title(tr!("Find Mirrors"));
                }
                2 => {
                    content_stack.set_visible_child_name("dev");
                    content_page.set_title(tr!("Developer Mirrors"));
                }
                3 => {
                    content_stack.set_visible_child_name("repos");
                    content_page.set_title(tr!("Repositories"));
                }
                4 => {
                    content_stack.set_visible_child_name("maintenance");
                    content_page.set_title(tr!("Maintenance"));
                }
                _ => {}
            }
            split_view.set_show_content(true);
        });
    }

    let loading_widgets = Rc::new(LoadingWidgets {
        activity: activity.clone(),
        refresh: fetch_btn.clone(),
        rank: rank_btn.clone(),
        sync: sync_btn.clone(),
        clean: clean_btn.clone(),
        backup: backup_btn.clone(),
        actions_menu: actions_menu_btn.clone(),
        http: fc.http_check.clone(),
        https: fc.https_check.clone(),
        ipv4: fc.ipv4_check.clone(),
        ipv6: fc.ipv6_check.clone(),
        status: fc.status_check.clone(),
        country_row: fc.country_row.clone(),
    });

    type RerenderSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let rerender_active_slot: RerenderSlot = Rc::new(RefCell::new(None));
    let on_show_all: Rc<dyn Fn()> = {
        let ui_state = ui_state.clone();
        let slot = rerender_active_slot.clone();
        Rc::new(move || {
            ui_state.borrow_mut().show_all_rows = true;
            if let Some(ref f) = *slot.borrow() {
                f();
            }
        })
    };

    let rerender_active: Rc<dyn Fn()> = {
        let mm = mm.clone();
        let mirror_scroll = mirror_scroll.clone();
        let mirror_list = mirror_list.clone();
        let active_search_filter = active_search_filter.clone();
        let ui_state = ui_state.clone();
        let search_entry = search_entry.clone();
        let sort_dropdown = sort_dropdown.clone();
        let rank_btn = rank_btn.clone();
        let sync_btn = sync_btn.clone();
        let status_label = status_label.clone();
        let on_show_all = on_show_all.clone();
        Rc::new(move || {
            let (mirrors, has_mirrors) = {
                let mgr = mm.lock().unwrap_or_else(|e| e.into_inner());
                (mgr.mirrors.clone(), !mgr.mirrors.is_empty())
            };
            let (show_all, loading) = {
                let st = ui_state.borrow();
                (st.show_all_rows, st.is_loading)
            };
            render_mirror_list(
                &mirror_scroll,
                &mirror_list,
                &mirrors,
                &active_search_filter.borrow(),
                true,
                show_all,
                &mm,
                &search_entry,
                &status_label,
                &on_show_all,
            );
            sort_dropdown.set_sensitive(has_mirrors);
            search_entry.set_sensitive(has_mirrors);
            rank_btn.set_sensitive(has_mirrors && !loading);
            sync_btn.set_sensitive(has_mirrors && !loading);
        })
    };
    *rerender_active_slot.borrow_mut() = Some(rerender_active.clone());

    let rerender_discover: Rc<dyn Fn()> = {
        let discover_scroll = discover_scroll.clone();
        let discover_list = discover_list.clone();
        let discovered = discovered.clone();
        let discover_search_filter = discover_search_filter.clone();
        let ui_state = ui_state.clone();
        let mm = mm.clone();
        let on_added = rerender_active.clone();
        Rc::new(move || {
            render_discovered_list(
                &discover_scroll,
                &discover_list,
                &discovered.borrow(),
                &discover_search_filter.borrow(),
                ui_state.borrow().has_fetched,
                &mm,
                &on_added,
            );
        })
    };

    // Initial startup: load real active /etc/pacman.d/mirrorlist (lightweight & instant!).
    {
        let active = MirrorManager::load_active_mirrorlist_entries();
        if !active.is_empty() {
            mm.lock().unwrap_or_else(|e| e.into_inner()).mirrors = active;
        }
        rerender_active();
        rerender_discover();
    }

    // Load country list in background
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mgr = MirrorManager::new();
            if let Ok(countries) = mgr.fetch_countries_only() {
                let _ = tx.send_blocking(AppEvent::CountriesLoaded(countries));
            }
        });
    }

    // Sidebar Tools list
    {
        let win = window.clone();
        let mm = mm.clone();
        let rr = rerender_active.clone();
        tools_list.connect_row_activated(move |_, row| match row.index() {
            0 => {
                let rr = rr.clone();
                dialogs::show_templates_dialog(&win, mm.clone(), move || rr());
            }
            1 => dialogs::show_history_window(&win),
            2 => dialogs::show_about_dialog(&win),
            _ => {}
        });
    }

    // Stop button cancels active speed test
    {
        let ui_state = ui_state.clone();
        let stop_btn_c = stop_btn.clone();
        stop_btn.connect_clicked(move |_| {
            ui_state.borrow().cancel_test.store(true, Ordering::Relaxed);
            stop_btn_c.set_sensitive(false);
        });
    }

    // Typed async event loop
    {
        let win = window.clone();
        let mm_ev = mm.clone();
        let disc_ev = discovered.clone();
        let ui_ev = ui_state.clone();
        let lw_ev = loading_widgets.clone();
        let rr_active = rerender_active.clone();
        let rr_disc = rerender_discover.clone();
        let country_flow_ev = fc.country_flow.clone();
        let country_row_ev = fc.country_row.clone();
        let repo_switches_ev = repo_switches.clone();
        let custom_list_ev = repos_view.custom_list.clone();
        let custom_group_ev = repos_view.custom_group.clone();
        let custom_rows_ev = custom_repo_rows.clone();
        let rc_ev = rc.clone();
        let tx_ev = tx.clone();

        glib::spawn_future_local(async move {
            while let Ok(event) = rx.recv().await {
                match event {
                    AppEvent::FetchOk { mirrors, countries } => {
                        *disc_ev.borrow_mut() = mirrors;
                        {
                            let mut st = ui_ev.borrow_mut();
                            st.has_fetched = true;
                            st.is_loading = false;
                        }
                        if !countries.is_empty() {
                            filters::populate_countries(&country_flow_ev, &country_row_ev, &countries);
                        }
                        let has_active = !mm_ev
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .mirrors
                            .is_empty();
                        set_loading(&lw_ev, "", false, has_active, false);
                        rr_disc();
                        toast(
                            &win,
                            &format!("Found {} mirrors", disc_ev.borrow().len()),
                        );
                    }
                    AppEvent::FetchErr(e) => {
                        ui_ev.borrow_mut().is_loading = false;
                        let has_active = !mm_ev
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .mirrors
                            .is_empty();
                        set_loading(&lw_ev, "", false, has_active, false);
                        alert(&win, tr!("Fetch Failed"), &e);
                    }
                    AppEvent::TestProgress { done, total } => {
                        if total > 0 {
                            let pct = done as f64 / total as f64;
                            lw_ev
                                .activity
                                .set_progress(pct, &format!("{:.0}%", pct * 100.0), true);
                        }
                    }
                    AppEvent::TestOk { mirrors, cancelled } => {
                        let mode = ui_ev.borrow().sort_mode;
                        let has_active = {
                            let mut mgr = mm_ev.lock().unwrap_or_else(|e| e.into_inner());
                            mgr.mirrors = mirrors;
                            mgr.sort_by(mode);
                            !mgr.mirrors.is_empty()
                        };
                        {
                            let mut st = ui_ev.borrow_mut();
                            st.is_loading = false;
                            st.show_all_rows = false;
                        }
                        lw_ev.activity.set_stop_sensitive(true);
                        set_loading(&lw_ev, "", false, has_active, false);
                        rr_active();
                        toast(
                            &win,
                            if cancelled {
                                tr!("Speed test stopped")
                            } else {
                                tr!("Speed test complete")
                            },
                        );
                    }
                    AppEvent::AvailabilityOk { mirrors } => {
                        let mode = ui_ev.borrow().sort_mode;
                        let has_active = {
                            let mut mgr = mm_ev.lock().unwrap_or_else(|e| e.into_inner());
                            mgr.mirrors = mirrors;
                            mgr.sort_by(mode);
                            !mgr.mirrors.is_empty()
                        };
                        ui_ev.borrow_mut().is_loading = false;
                        set_loading(&lw_ev, "", false, has_active, false);
                        rr_active();
                        toast(&win, tr!("Availability check complete"));
                    }
                    AppEvent::CountriesLoaded(list) => {
                        filters::populate_countries(&country_flow_ev, &country_row_ev, &list);
                    }
                    AppEvent::ToggleDone(name) => {
                        lw_ev.activity.stop();
                        if let Some(state) = repo_switches_ev.borrow().get(&name) {
                            state.sw.set_sensitive(true);
                            state.busy.store(false, Ordering::SeqCst);
                        }
                    }
                    AppEvent::ToggleFail {
                        name,
                        revert_to,
                        error,
                    } => {
                        lw_ev.activity.stop();
                        if let Some(state) = repo_switches_ev.borrow().get(&name) {
                            state.sw.set_active(revert_to);
                            state.sw.set_sensitive(true);
                            state.busy.store(false, Ordering::SeqCst);
                        }
                        alert(&win, tr!("Repository Update Failed"), &error);
                    }
                    AppEvent::RepoAdded(name) => {
                        lw_ev.activity.stop();
                        let row = repos_view::build_custom_repo_row(
                            &name,
                            true,
                            rc_ev.clone(),
                            tx_ev.clone(),
                            lw_ev.activity.clone(),
                            &repo_switches_ev,
                        );
                        custom_list_ev.append(&row);
                        custom_rows_ev.borrow_mut().insert(name.clone(), row);
                        custom_group_ev.set_visible(true);
                        toast(&win, &format!("{} {name}", tr!("Added repository:")));
                    }
                    AppEvent::RepoRemoved(name) => {
                        lw_ev.activity.stop();
                        if let Some(row) = custom_rows_ev.borrow_mut().remove(&name) {
                            custom_list_ev.remove(&row);
                        }
                        repo_switches_ev.borrow_mut().remove(&name);
                        custom_group_ev.set_visible(!custom_rows_ev.borrow().is_empty());
                        toast(&win, &format!("{} {name}", tr!("Removed repository:")));
                    }
                    AppEvent::Error(msg) => {
                        lw_ev.activity.stop();
                        alert(&win, tr!("Error"), &msg);
                    }
                }
            }
        });
    }

    // Get Mirrors (Find Mirrors page)
    {
        let tx = tx.clone();
        let win = window.clone();
        let lw = loading_widgets.clone();
        let ui_state = ui_state.clone();
        let mm = mm.clone();
        fetch_btn.connect_clicked(move |_| {
            let protocols: Vec<String> = [
                fc.http_check.is_active().then_some("http"),
                fc.https_check.is_active().then_some("https"),
            ]
            .into_iter()
            .flatten()
            .map(String::from)
            .collect();
            if protocols.is_empty() {
                alert(&win, tr!("No Protocols"), tr!("Select at least one protocol"));
                return;
            }
            let ip_versions: Vec<String> = [
                fc.ipv4_check.is_active().then_some("4"),
                fc.ipv6_check.is_active().then_some("6"),
            ]
            .into_iter()
            .flatten()
            .map(String::from)
            .collect();
            if ip_versions.is_empty() {
                alert(&win, tr!("No IP Versions"), tr!("Select at least one IP version"));
                return;
            }
            let countries = filters::selected_countries(&fc.country_flow);
            let use_status = fc.status_check.is_active();
            let has_active = !mm
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .mirrors
                .is_empty();

            ui_state.borrow_mut().is_loading = true;
            set_loading(&lw, tr!("Fetching..."), true, has_active, false);

            let tx = tx.clone();
            let is_worldwide = countries.is_empty();
            std::thread::spawn(move || {
                let mut tmp = MirrorManager::new();
                match tmp.fetch_mirrors(&countries, &protocols, &ip_versions, use_status) {
                    Ok(()) => {
                        if is_worldwide {
                            tmp.limit_top_by_score(30);
                        }
                        let _ = tx.send_blocking(AppEvent::FetchOk {
                            mirrors: tmp.mirrors,
                            countries: tmp.countries,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send_blocking(AppEvent::FetchErr(e));
                    }
                }
            });
        });
    }

    // Add Iranian Mirrors directly into Active Mirrorlist
    {
        let mm = mm.clone();
        let win = window.clone();
        let rr_active = rerender_active.clone();
        let rr_disc = rerender_discover.clone();
        add_iran_btn.connect_clicked(move |_| {
            let added = mm
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .add_iran_mirrors();
            rr_active();
            rr_disc();
            if added > 0 {
                toast(&win, &format!("{} ({added})", tr!("Added Iranian mirrors")));
            } else {
                toast(&win, tr!("Iranian mirrors are already active"));
            }
        });
    }

    // Test Active Mirrorlist speeds
    {
        let mm = mm.clone();
        let tx = tx.clone();
        let lw = loading_widgets.clone();
        let ui_state = ui_state.clone();
        rank_btn.connect_clicked(move |_| {
            let mut mirrors = mm
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .mirrors
                .clone();
            if mirrors.is_empty() {
                return;
            }
            let cancel = ui_state.borrow().cancel_test.clone();
            cancel.store(false, Ordering::Relaxed);
            ui_state.borrow_mut().is_loading = true;
            lw.activity.set_stop_sensitive(true);
            set_loading(&lw, "0%", true, true, true);

            let tx = tx.clone();
            std::thread::spawn(move || {
                let last_reported = std::sync::atomic::AtomicUsize::new(0);
                MirrorManager::test_speeds_with_progress(&mut mirrors, 64, &cancel, |done, total| {
                    let prev = last_reported.load(Ordering::Relaxed);
                    if done == total || done.saturating_sub(prev) >= 2 {
                        last_reported.store(done, Ordering::Relaxed);
                        let _ = tx.send_blocking(AppEvent::TestProgress { done, total });
                    }
                });
                let cancelled = cancel.load(Ordering::Relaxed);
                let _ = tx.send_blocking(AppEvent::TestOk { mirrors, cancelled });
            });
        });
    }

    // Sort & search handlers
    {
        let mm = mm.clone();
        let ui_state = ui_state.clone();
        let rr = rerender_active.clone();
        sort_dropdown.connect_selected_notify(move |dd| {
            let mode = SortMode::from_index(dd.selected());
            {
                let mut st = ui_state.borrow_mut();
                st.sort_mode = mode;
                st.show_all_rows = false;
            }
            mm.lock().unwrap_or_else(|e| e.into_inner()).sort_by(mode);
            rr();
        });
    }
    {
        let sf = active_search_filter.clone();
        let ui_state = ui_state.clone();
        let rr = rerender_active.clone();
        search_entry.connect_search_changed(move |entry| {
            *sf.borrow_mut() = entry.text().to_string();
            ui_state.borrow_mut().show_all_rows = false;
            rr();
        });
    }
    {
        let sf = discover_search_filter.clone();
        let rr = rerender_discover.clone();
        discover_search.connect_search_changed(move |entry| {
            *sf.borrow_mut() = entry.text().to_string();
            rr();
        });
    }

    // Active Mirrorlist overflow actions
    {
        let act_custom = gtk4::gio::SimpleAction::new("add-custom", None);
        let mm_cm = mm.clone();
        let win_cm = window.clone();
        let rr_cm = rerender_active.clone();
        let rd_cm = rerender_discover.clone();
        act_custom.connect_activate(move |_, _| {
            let dialog = adw::AlertDialog::new(
                Some(tr!("Add Custom Mirror")),
                Some(tr!("Enter a pacman mirror base URL (with or without /$repo/os/$arch).")),
            );
            let box_ = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
            let url_entry = gtk4::Entry::new();
            url_entry.set_placeholder_text(Some(tr!("https://mirror.example.com/archlinux/")));
            let country_entry = gtk4::Entry::new();
            country_entry.set_placeholder_text(Some(tr!("Country (optional, default: Custom)")));
            box_.append(&url_entry);
            box_.append(&country_entry);
            dialog.set_extra_child(Some(&box_));
            dialog.add_response("cancel", tr!("Cancel"));
            dialog.add_response("add", tr!("Add"));
            dialog.set_response_appearance("add", ResponseAppearance::Suggested);

            let mm_c = mm_cm.clone();
            let win_c = win_cm.clone();
            let rr_c = rr_cm.clone();
            let rd_c = rd_cm.clone();
            dialog.connect_response(None, move |_, resp| {
                if resp != "add" {
                    return;
                }
                let res = mm_c
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .add_custom_mirror(url_entry.text().as_str(), country_entry.text().as_str());
                match res {
                    Ok(_) => {
                        rr_c();
                        rd_c();
                        toast(&win_c, tr!("Custom mirror added"));
                    }
                    Err(e) => alert(&win_c, tr!("Invalid Mirror"), &e),
                }
            });
            dialog.present(Some(&win_cm));
        });
        window.add_action(&act_custom);

        let act_best = gtk4::gio::SimpleAction::new("best-setup", None);
        let mm_b = mm.clone();
        let win_b = window.clone();
        let rr_b = rerender_active.clone();
        act_best.connect_activate(move |_, _| {
            let selected = {
                let mut mgr = mm_b.lock().unwrap_or_else(|e| e.into_inner());
                if mgr.mirrors.is_empty() {
                    return;
                }
                mgr.auto_optimize()
            };
            rr_b();
            let list: Vec<String> = selected
                .iter()
                .map(|m| format!("- {} ({})", m.url, m.country))
                .collect();
            inform(
                &win_b,
                tr!("Best Setup Applied"),
                &format!(
                    "{}\n\n{}",
                    tr!("Selected top mirrors across countries:"),
                    list.join("\n")
                ),
            );
        });
        window.add_action(&act_best);

        let act_avail = gtk4::gio::SimpleAction::new("check-avail", None);
        let mm_a = mm.clone();
        let tx_a = tx.clone();
        let lw_a = loading_widgets.clone();
        let ui_a = ui_state.clone();
        act_avail.connect_activate(move |_, _| {
            let mut mirrors = mm_a
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .mirrors
                .clone();
            if mirrors.is_empty() {
                return;
            }
            ui_a.borrow_mut().is_loading = true;
            set_loading(&lw_a, tr!("Checking availability..."), true, true, false);
            let tx = tx_a.clone();
            std::thread::spawn(move || {
                MirrorManager::check_mirror_availability(&mut mirrors, 64);
                let _ = tx.send_blocking(AppEvent::AvailabilityOk { mirrors });
            });
        });
        window.add_action(&act_avail);

        let act_raw = gtk4::gio::SimpleAction::new("edit-raw", None);
        let win_r = window.clone();
        let mm_r = mm.clone();
        let rr_r = rerender_active.clone();
        let rd_r = rerender_discover.clone();
        act_raw.connect_activate(move |_, _| {
            let mm_c = mm_r.clone();
            let rr_c = rr_r.clone();
            let rd_c = rd_r.clone();
            mirrorlist_editor::show_raw_editor_dialog(
                &win_r,
                Rc::new(move || {
                    mm_c.lock().unwrap_or_else(|e| e.into_inner()).mirrors =
                        MirrorManager::load_active_mirrorlist_entries();
                    rr_c();
                    rd_c();
                }),
            );
        });
        window.add_action(&act_raw);

        let act_reload = gtk4::gio::SimpleAction::new("reload-disk", None);
        let mm_l = mm.clone();
        let win_l = window.clone();
        let rr_l = rerender_active.clone();
        let rd_l = rerender_discover.clone();
        act_reload.connect_activate(move |_, _| {
            mm_l.lock().unwrap_or_else(|e| e.into_inner()).mirrors =
                MirrorManager::load_active_mirrorlist_entries();
            rr_l();
            rd_l();
            toast(&win_l, tr!("Reloaded /etc/pacman.d/mirrorlist"));
        });
        window.add_action(&act_reload);

        let act_copy = gtk4::gio::SimpleAction::new("copy-config", None);
        let mm_c = mm.clone();
        let win_c = window.clone();
        act_copy.connect_activate(move |_, _| {
            let content = sync_manager::SyncManager::generate_share_content(
                &mm_c.lock().unwrap_or_else(|e| e.into_inner()).mirrors,
            );
            if content.is_empty() {
                toast(&win_c, tr!("No mirrors configured yet"));
                return;
            }
            if let Some(display) = gtk4::gdk::Display::default() {
                display.clipboard().set_text(&content);
            }
            toast(&win_c, tr!("Mirrorlist copied to clipboard"));
        });
        window.add_action(&act_copy);

        let act_en = gtk4::gio::SimpleAction::new("enable-all", None);
        let mm_e = mm.clone();
        let rr_e = rerender_active.clone();
        act_en.connect_activate(move |_, _| {
            for m in &mut mm_e.lock().unwrap_or_else(|e| e.into_inner()).mirrors {
                m.enabled = true;
            }
            rr_e();
        });
        window.add_action(&act_en);

        let act_dis = gtk4::gio::SimpleAction::new("disable-all", None);
        let mm_d = mm.clone();
        let rr_d = rerender_active.clone();
        act_dis.connect_activate(move |_, _| {
            for m in &mut mm_d.lock().unwrap_or_else(|e| e.into_inner()).mirrors {
                m.enabled = false;
            }
            rr_d();
        });
        window.add_action(&act_dis);
    }

    // Sync Active Mirrorlist
    {
        let mm = mm.clone();
        let win = window.clone();
        let lw = loading_widgets.clone();
        let ui_state = ui_state.clone();
        sync_btn.connect_clicked(move |_| {
            let current = MirrorManager::read_current_mirrorlist();
            let proposed = mm
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .generate_mirrorlist_content();
            let win_c = win.clone();
            let mm_c = mm.clone();
            let lw_c = lw.clone();
            let ui_c = ui_state.clone();
            dialogs::show_diff_dialog(&win, &current, &proposed, move || {
                ui_c.borrow_mut().is_loading = true;
                set_loading(&lw_c, tr!("Saving and syncing..."), true, true, false);
                let dialog = adw::AlertDialog::new(
                    Some(tr!("Syncing Repositories")),
                    Some(tr!("Saving mirrorlist and refreshing package databases...")),
                );
                let spinner = gtk4::Spinner::new();
                spinner.set_spinning(true);
                spinner.set_halign(gtk4::Align::Center);
                dialog.set_extra_child(Some(&spinner));
                dialog.present(Some(&win_c));

                let (stx, srx) = async_channel::bounded::<Result<(), String>>(1);
                let mm_t = mm_c.clone();
                std::thread::spawn(move || {
                    let res = mm_t
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .save_mirrorlist()
                        .and_then(|()| sync_manager::SyncManager::sync_repositories().map(|_| ()));
                    let _ = stx.send_blocking(res);
                });

                let win_d = win_c.clone();
                let lw_d = lw_c.clone();
                let ui_d = ui_c.clone();
                glib::spawn_future_local(async move {
                    if let Ok(res) = srx.recv().await {
                        dialog.close();
                        ui_d.borrow_mut().is_loading = false;
                        set_loading(&lw_d, "", false, true, false);
                        match res {
                            Ok(()) => toast(&win_d, tr!("Mirrorlist saved and synced")),
                            Err(e) => alert(&win_d, tr!("Sync Failed"), &e),
                        }
                    }
                });
            });
        });
    }

    // Maintenance actions
    {
        let win = window.clone();
        update_btn.connect_clicked(move |_| {
            let d = adw::AlertDialog::new(
                Some(tr!("Update System?")),
                Some(tr!("This will open a terminal and run pacman -Syu.")),
            );
            d.add_response("cancel", tr!("Cancel"));
            d.add_response("update", tr!("Open Terminal"));
            d.set_response_appearance("update", ResponseAppearance::Suggested);
            d.connect_response(None, move |_, resp| {
                if resp == "update" {
                    utils::open_terminal_with_command("pkexec pacman -Syu");
                }
            });
            d.present(Some(&win));
        });
    }
    {
        let win = window.clone();
        let lw = loading_widgets.clone();
        let mm = mm.clone();
        clean_btn.connect_clicked(move |_| {
            let has_mirrors = !mm
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .mirrors
                .is_empty();
            set_loading(&lw, tr!("Cleaning cache..."), true, has_mirrors, false);
            let (stx, srx) = async_channel::bounded::<Result<(), String>>(1);
            std::thread::spawn(move || {
                let _ = stx.send_blocking(sync_manager::SyncManager::clean_cache().map(|_| ()));
            });
            let win_d = win.clone();
            let lw_d = lw.clone();
            glib::spawn_future_local(async move {
                if let Ok(res) = srx.recv().await {
                    set_loading(&lw_d, "", false, has_mirrors, false);
                    match res {
                        Ok(()) => toast(&win_d, tr!("Package cache cleaned")),
                        Err(e) => alert(&win_d, tr!("Cache Clean Failed"), &e),
                    }
                }
            });
        });
    }
    {
        let win = window.clone();
        let lw = loading_widgets.clone();
        let mm = mm.clone();
        backup_btn.connect_clicked(move |_| {
            let has_mirrors = !mm
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .mirrors
                .is_empty();
            set_loading(&lw, tr!("Creating backup..."), true, has_mirrors, false);
            let (stx, srx) = async_channel::bounded::<Result<String, String>>(1);
            std::thread::spawn(move || {
                let _ = stx.send_blocking(sync_manager::SyncManager::backup_mirrorlist());
            });
            let win_d = win.clone();
            let lw_d = lw.clone();
            glib::spawn_future_local(async move {
                if let Ok(res) = srx.recv().await {
                    set_loading(&lw_d, "", false, has_mirrors, false);
                    match res {
                        Ok(path) => toast(&win_d, &format!("{} {path}", tr!("Backup created:"))),
                        Err(e) => alert(&win_d, tr!("Backup Failed"), &e),
                    }
                }
            });
        });
    }

    // Keyboard shortcuts
    {
        let key_controller = gtk4::EventControllerKey::new();
        let fetch_btn_c = fetch_btn.clone();
        let sync_btn_c = sync_btn.clone();
        let search_entry_c = search_entry.clone();
        key_controller.connect_key_pressed(move |_, key, _, modifiers| {
            if modifiers.contains(gtk4::gdk::ModifierType::CONTROL_MASK) {
                match key {
                    gtk4::gdk::Key::r => {
                        fetch_btn_c.emit_clicked();
                        return glib::Propagation::Stop;
                    }
                    gtk4::gdk::Key::s => {
                        sync_btn_c.emit_clicked();
                        return glib::Propagation::Stop;
                    }
                    gtk4::gdk::Key::f => {
                        search_entry_c.grab_focus();
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key_controller);
    }

    // Save window size on close
    window.connect_close_request(move |w| {
        let (w, h) = w.default_size();
        let state_dir = glib::user_config_dir().join("mirrorman");
        let _ = std::fs::create_dir_all(&state_dir);
        let _ = std::fs::write(state_dir.join("window-state"), format!("{w},{h}"));
        glib::Propagation::Proceed
    });

    window.present();
}

fn main() {
    gtk4::init().expect("Failed to initialize GTK.");
    i18n::init();

    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run();
}
