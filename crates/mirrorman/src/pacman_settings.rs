use adw::prelude::*;
use mirrorman_core::tr;
use std::sync::{Arc, Mutex};

const PACMAN_CONF: &str = "/etc/pacman.conf";

struct PacmanConfig {
    ignore_pkg: Vec<String>,
    hold_pkg: Vec<String>,
    no_upgrade: Vec<String>,
    no_extract: Vec<String>,
    sync_first: Vec<String>,
    check_space: bool,
    ilovecandy: bool,
    parallel_downloads: i32,
    clean_method: String,
    architecture: String,
}

impl PacmanConfig {
    fn load() -> Self {
        match std::fs::read_to_string(PACMAN_CONF) {
            Ok(c) => Self::from_str(&c),
            Err(_) => Self::default(),
        }
    }

    fn from_str(content: &str) -> Self {
        let mut cfg = Self::default();
        let mut in_options = false;

        for line in content.lines() {
            let stripped = line.trim();
            if stripped.eq_ignore_ascii_case("[options]") {
                in_options = true;
                continue;
            }
            if in_options
                && stripped.starts_with('[')
                && !stripped.eq_ignore_ascii_case("[options]")
            {
                in_options = false;
                continue;
            }
            if !in_options || stripped.starts_with('#') || stripped.is_empty() {
                continue;
            }

            if let Some((key, val)) = stripped.split_once('=') {
                let key = key.trim();
                let val = val.trim();
                match key {
                    "IgnorePkg" => {
                        cfg.ignore_pkg = val.split_whitespace().map(|s| s.to_string()).collect()
                    }
                    "HoldPkg" => {
                        cfg.hold_pkg = val.split_whitespace().map(|s| s.to_string()).collect()
                    }
                    "NoUpgrade" => {
                        cfg.no_upgrade = val.split_whitespace().map(|s| s.to_string()).collect()
                    }
                    "NoExtract" => {
                        cfg.no_extract = val.split_whitespace().map(|s| s.to_string()).collect()
                    }
                    "SyncFirst" => {
                        cfg.sync_first = val.split_whitespace().map(|s| s.to_string()).collect()
                    }
                    "ParallelDownloads" => {
                        if let Ok(n) = val.parse() {
                            cfg.parallel_downloads = n;
                        }
                    }
                    "CleanMethod" => cfg.clean_method = val.to_string(),
                    "Architecture" => cfg.architecture = val.to_string(),
                    _ => {}
                }
            } else {
                match stripped {
                    "CheckSpace" => cfg.check_space = true,
                    "ILoveCandy" => cfg.ilovecandy = true,
                    _ => {}
                }
            }
        }

        cfg
    }

    fn default() -> Self {
        Self {
            ignore_pkg: Vec::new(),
            hold_pkg: Vec::new(),
            no_upgrade: Vec::new(),
            no_extract: Vec::new(),
            sync_first: Vec::new(),
            check_space: false,
            ilovecandy: false,
            parallel_downloads: 5,
            clean_method: "KeepInstalled".to_string(),
            architecture: "auto".to_string(),
        }
    }
}

pub fn build_settings_page(
    parent: &adw::ApplicationWindow,
    activity: crate::state::ActivityHub,
) -> adw::PreferencesPage {
    let config = Arc::new(Mutex::new(PacmanConfig::load()));
    let page = adw::PreferencesPage::new();

    let group = adw::PreferencesGroup::new();
    group.set_title(tr!("Pacman Options"));
    group.set_description(Some(tr!(
        "Edit /etc/pacman.conf options. Changes are backed up automatically by mirrorman-helper."
    )));
    page.add(&group);

    let cfg = config.lock().unwrap_or_else(|e| e.into_inner());

    let ignore_row = adw::ActionRow::new();
    ignore_row.set_title(tr!("IgnorePkg"));
    ignore_row.set_subtitle(tr!("Space-separated packages to ignore during upgrades"));
    let ignore_entry = gtk4::Entry::new();
    ignore_entry.set_width_chars(14);
    ignore_entry.set_max_width_chars(24);
    ignore_entry.set_valign(gtk4::Align::Center);
    ignore_entry.set_text(&cfg.ignore_pkg.join(" "));
    ignore_row.add_suffix(&ignore_entry);
    group.add(&ignore_row);

    let hold_row = adw::ActionRow::new();
    hold_row.set_title(tr!("HoldPkg"));
    hold_row.set_subtitle(tr!("Space-separated packages to hold during upgrades"));
    let hold_entry = gtk4::Entry::new();
    hold_entry.set_width_chars(14);
    hold_entry.set_max_width_chars(24);
    hold_entry.set_valign(gtk4::Align::Center);
    hold_entry.set_text(&cfg.hold_pkg.join(" "));
    hold_row.add_suffix(&hold_entry);
    group.add(&hold_row);

    let noupgrade_row = adw::ActionRow::new();
    noupgrade_row.set_title(tr!("NoUpgrade"));
    noupgrade_row.set_subtitle(tr!("Space-separated files to protect from upgrade"));
    let noupgrade_entry = gtk4::Entry::new();
    noupgrade_entry.set_width_chars(14);
    noupgrade_entry.set_max_width_chars(24);
    noupgrade_entry.set_valign(gtk4::Align::Center);
    noupgrade_entry.set_text(&cfg.no_upgrade.join(" "));
    noupgrade_row.add_suffix(&noupgrade_entry);
    group.add(&noupgrade_row);

    let noextract_row = adw::ActionRow::new();
    noextract_row.set_title(tr!("NoExtract"));
    noextract_row.set_subtitle(tr!("Space-separated files to skip during extraction"));
    let noextract_entry = gtk4::Entry::new();
    noextract_entry.set_width_chars(14);
    noextract_entry.set_max_width_chars(24);
    noextract_entry.set_valign(gtk4::Align::Center);
    noextract_entry.set_text(&cfg.no_extract.join(" "));
    noextract_row.add_suffix(&noextract_entry);
    group.add(&noextract_row);

    let syncfirst_row = adw::ActionRow::new();
    syncfirst_row.set_title(tr!("SyncFirst"));
    syncfirst_row.set_subtitle(tr!("Space-separated packages to sync first"));
    let syncfirst_entry = gtk4::Entry::new();
    syncfirst_entry.set_width_chars(14);
    syncfirst_entry.set_max_width_chars(24);
    syncfirst_entry.set_valign(gtk4::Align::Center);
    syncfirst_entry.set_text(&cfg.sync_first.join(" "));
    syncfirst_row.add_suffix(&syncfirst_entry);
    group.add(&syncfirst_row);

    let checkspace_row = adw::ActionRow::new();
    checkspace_row.set_title(tr!("CheckSpace"));
    checkspace_row.set_subtitle(tr!("Check for sufficient disk space before installing"));
    let checkspace_switch = gtk4::Switch::new();
    checkspace_switch.set_valign(gtk4::Align::Center);
    checkspace_switch.set_active(cfg.check_space);
    checkspace_row.add_suffix(&checkspace_switch);
    checkspace_row.set_activatable_widget(Some(&checkspace_switch));
    group.add(&checkspace_row);

    let candy_row = adw::ActionRow::new();
    candy_row.set_title(tr!("ILoveCandy"));
    candy_row.set_subtitle(tr!("Display a candy cane progress bar"));
    let candy_switch = gtk4::Switch::new();
    candy_switch.set_valign(gtk4::Align::Center);
    candy_switch.set_active(cfg.ilovecandy);
    candy_row.add_suffix(&candy_switch);
    candy_row.set_activatable_widget(Some(&candy_switch));
    group.add(&candy_row);

    let parallel_row = adw::ActionRow::new();
    parallel_row.set_title(tr!("ParallelDownloads"));
    parallel_row.set_subtitle(tr!("Number of parallel downloads (1-100)"));
    let parallel_spin = gtk4::SpinButton::with_range(1.0, 100.0, 1.0);
    parallel_spin.set_valign(gtk4::Align::Center);
    parallel_spin.set_value(cfg.parallel_downloads as f64);
    parallel_row.add_suffix(&parallel_spin);
    group.add(&parallel_row);

    let cleanmethod_row = adw::ComboRow::new();
    cleanmethod_row.set_title(tr!("CleanMethod"));
    cleanmethod_row.set_subtitle(tr!("Cache cleaning method"));
    let cleanmethod_store = gtk4::StringList::new(&[tr!("KeepInstalled"), tr!("KeepCurrent")]);
    cleanmethod_row.set_model(Some(&cleanmethod_store));
    cleanmethod_row.set_selected(if cfg.clean_method == "KeepCurrent" {
        1
    } else {
        0
    });
    group.add(&cleanmethod_row);

    let arch_row = adw::ComboRow::new();
    arch_row.set_title(tr!("Architecture"));
    arch_row.set_subtitle(tr!("System architecture"));
    let arch_store = gtk4::StringList::new(&[tr!("auto"), tr!("x86_64"), tr!("x86_64_v3")]);
    arch_row.set_model(Some(&arch_store));
    arch_row.set_selected(match cfg.architecture.as_str() {
        "x86_64" => 1,
        "x86_64_v3" => 2,
        _ => 0,
    });
    group.add(&arch_row);

    let auto_group = adw::PreferencesGroup::new();
    auto_group.set_title(tr!("Scheduled Refresh"));
    auto_group.set_description(Some(tr!(
        "Run mirrorman-refresh.timer in the background via systemd"
    )));
    page.add(&auto_group);

    let auto_row = adw::ActionRow::new();
    auto_row.set_title(tr!("Enable Background Timer"));
    auto_row.set_subtitle(tr!("Checking timer status..."));
    let auto_switch = gtk4::Switch::new();
    auto_switch.set_valign(gtk4::Align::Center);
    auto_switch.set_sensitive(false);
    auto_row.add_suffix(&auto_switch);
    auto_row.set_activatable_widget(Some(&auto_switch));
    auto_group.add(&auto_row);

    let save_group = adw::PreferencesGroup::new();
    let save_btn = gtk4::Button::with_label(tr!("Save Pacman Settings"));
    save_btn.add_css_class("suggested-action");
    save_btn.add_css_class("pill");
    save_btn.set_halign(gtk4::Align::End);
    save_group.add(&save_btn);
    page.add(&save_group);

    // Query systemd timer off the GTK main thread.
    let auto_switch_q = auto_switch.clone();
    let auto_row_q = auto_row.clone();
    glib::spawn_future_local(async move {
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let active = std::process::Command::new("systemctl")
                .args(["--user", "is-active", "mirrorman-refresh.timer"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "active")
                .unwrap_or(false);
            let _ = tx.send_blocking(active);
        });
        if let Ok(active) = rx.recv().await {
            auto_switch_q.set_active(active);
            auto_switch_q.set_sensitive(true);
            auto_row_q.set_subtitle(if active {
                tr!("Timer is currently active (daily)")
            } else {
                tr!("Timer is currently inactive")
            });
        }
    });

    drop(cfg);

    let cfg_clone = config.clone();
    let parent_c = parent.clone();
    let save_btn_c = save_btn.clone();
    save_btn.connect_clicked(move |_| {
        save_btn_c.set_sensitive(false);
        activity.start_spinning(tr!("Saving..."));
        let enable_timer = auto_switch.is_active();

        let next_cfg = {
            let mut cfg = cfg_clone.lock().unwrap_or_else(|e| e.into_inner());
            cfg.ignore_pkg = ignore_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.hold_pkg = hold_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.no_upgrade = noupgrade_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.no_extract = noextract_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.sync_first = syncfirst_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.check_space = checkspace_switch.is_active();
            cfg.ilovecandy = candy_switch.is_active();
            cfg.parallel_downloads = parallel_spin.value() as i32;
            cfg.clean_method = if cleanmethod_row.selected() == 1 {
                "KeepCurrent".to_string()
            } else {
                "KeepInstalled".to_string()
            };
            cfg.architecture = match arch_row.selected() {
                1 => "x86_64".to_string(),
                2 => "x86_64_v3".to_string(),
                _ => "auto".to_string(),
            };
            PacmanConfig {
                ignore_pkg: cfg.ignore_pkg.clone(),
                hold_pkg: cfg.hold_pkg.clone(),
                no_upgrade: cfg.no_upgrade.clone(),
                no_extract: cfg.no_extract.clone(),
                sync_first: cfg.sync_first.clone(),
                check_space: cfg.check_space,
                ilovecandy: cfg.ilovecandy,
                parallel_downloads: cfg.parallel_downloads,
                clean_method: cfg.clean_method.clone(),
                architecture: cfg.architecture.clone(),
            }
        };

        let win = parent_c.clone();
        let btn = save_btn_c.clone();
        let act = activity.clone();
        glib::spawn_future_local(async move {
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let timer_action = if enable_timer { "enable" } else { "disable" };
                let timer_err = std::process::Command::new("systemctl")
                    .args(["--user", timer_action, "--now", "mirrorman-refresh.timer"])
                    .output()
                    .ok()
                    .and_then(|o| {
                        if o.status.success() {
                            None
                        } else {
                            let s = String::from_utf8_lossy(&o.stderr).trim().to_string();
                            Some(if s.is_empty() {
                                "Failed to update refresh timer".to_string()
                            } else {
                                s
                            })
                        }
                    });
                let save_res = save_pacman_config(&next_cfg);
                let _ = tx.send_blocking((save_res, timer_err));
            });

            if let Ok((save_res, timer_err)) = rx.recv().await {
                btn.set_sensitive(true);
                act.stop();
                match save_res {
                    Ok(()) => {
                        if let Some(err) = timer_err {
                            crate::state::toast(
                                &win,
                                &format!("{} ({err})", tr!("Settings saved; timer update failed")),
                            );
                        } else {
                            crate::state::toast(&win, tr!("Pacman settings saved"));
                        }
                    }
                    Err(e) => {
                        crate::state::alert(&win, tr!("Failed to Save Settings"), &e);
                    }
                }
            }
        });
    });

    page
}

#[allow(dead_code)]
pub fn show_settings_sheet(bottom_sheet: &adw::BottomSheet, parent: &adw::ApplicationWindow) {
    let config = Arc::new(Mutex::new(PacmanConfig::load()));

    let toolbar_view = adw::ToolbarView::new();

    let header = adw::HeaderBar::new();
    let title_label = gtk4::Label::new(Some(tr!("Pacman Options")));
    title_label.add_css_class("title");
    header.set_title_widget(Some(&title_label));
    toolbar_view.add_top_bar(&header);

    let save_btn = gtk4::Button::with_label(tr!("Save"));
    save_btn.add_css_class("suggested-action");
    header.pack_end(&save_btn);

    let cancel_btn = gtk4::Button::with_label(tr!("Cancel"));
    {
        let bottom_sheet = bottom_sheet.clone();
        cancel_btn.connect_clicked(move |_| {
            bottom_sheet.set_open(false);
        });
    }
    header.pack_start(&cancel_btn);

    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_propagate_natural_height(true);
    toolbar_view.set_content(Some(&scroll));

    let box_ = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    box_.set_margin_top(12);
    box_.set_margin_bottom(12);
    box_.set_margin_start(12);
    box_.set_margin_end(12);
    scroll.set_child(Some(&box_));

    let group = adw::PreferencesGroup::new();
    group.set_title(tr!("Package Management"));
    box_.append(&group);

    let cfg = config.lock().unwrap_or_else(|e| e.into_inner());

    let ignore_row = adw::ActionRow::new();
    ignore_row.set_title(tr!("IgnorePkg"));
    ignore_row.set_subtitle(tr!("Space-separated packages to ignore during upgrades"));
    let ignore_entry = gtk4::Entry::new();
    ignore_entry.set_text(&cfg.ignore_pkg.join(" "));
    ignore_row.add_suffix(&ignore_entry);
    group.add(&ignore_row);

    let hold_row = adw::ActionRow::new();
    hold_row.set_title(tr!("HoldPkg"));
    hold_row.set_subtitle(tr!("Space-separated packages to hold during upgrades"));
    let hold_entry = gtk4::Entry::new();
    hold_entry.set_text(&cfg.hold_pkg.join(" "));
    hold_row.add_suffix(&hold_entry);
    group.add(&hold_row);

    let noupgrade_row = adw::ActionRow::new();
    noupgrade_row.set_title(tr!("NoUpgrade"));
    noupgrade_row.set_subtitle(tr!("Space-separated files to protect from upgrade"));
    let noupgrade_entry = gtk4::Entry::new();
    noupgrade_entry.set_text(&cfg.no_upgrade.join(" "));
    noupgrade_row.add_suffix(&noupgrade_entry);
    group.add(&noupgrade_row);

    let noextract_row = adw::ActionRow::new();
    noextract_row.set_title(tr!("NoExtract"));
    noextract_row.set_subtitle(tr!("Space-separated files to skip during extraction"));
    let noextract_entry = gtk4::Entry::new();
    noextract_entry.set_text(&cfg.no_extract.join(" "));
    noextract_row.add_suffix(&noextract_entry);
    group.add(&noextract_row);

    let syncfirst_row = adw::ActionRow::new();
    syncfirst_row.set_title(tr!("SyncFirst"));
    syncfirst_row.set_subtitle(tr!("Space-separated packages to sync first"));
    let syncfirst_entry = gtk4::Entry::new();
    syncfirst_entry.set_text(&cfg.sync_first.join(" "));
    syncfirst_row.add_suffix(&syncfirst_entry);
    group.add(&syncfirst_row);

    let checkspace_row = adw::ActionRow::new();
    checkspace_row.set_title(tr!("CheckSpace"));
    checkspace_row.set_subtitle(tr!("Check for sufficient disk space before installing"));
    let checkspace_switch = gtk4::Switch::new();
    checkspace_switch.set_valign(gtk4::Align::Center);
    checkspace_switch.set_active(cfg.check_space);
    checkspace_row.add_suffix(&checkspace_switch);
    checkspace_row.set_activatable_widget(Some(&checkspace_switch));
    group.add(&checkspace_row);

    let candy_row = adw::ActionRow::new();
    candy_row.set_title(tr!("ILoveCandy"));
    candy_row.set_subtitle(tr!("Display a candy cane progress bar"));
    let candy_switch = gtk4::Switch::new();
    candy_switch.set_valign(gtk4::Align::Center);
    candy_switch.set_active(cfg.ilovecandy);
    candy_row.add_suffix(&candy_switch);
    candy_row.set_activatable_widget(Some(&candy_switch));
    group.add(&candy_row);

    let parallel_row = adw::ActionRow::new();
    parallel_row.set_title(tr!("ParallelDownloads"));
    parallel_row.set_subtitle(tr!("Number of parallel downloads (1-100)"));
    let parallel_spin = gtk4::SpinButton::with_range(1.0, 100.0, 1.0);
    parallel_spin.set_value(cfg.parallel_downloads as f64);
    parallel_row.add_suffix(&parallel_spin);
    group.add(&parallel_row);

    let cleanmethod_row = adw::ComboRow::new();
    cleanmethod_row.set_title(tr!("CleanMethod"));
    cleanmethod_row.set_subtitle(tr!("Cache cleaning method"));
    let cleanmethod_store = gtk4::StringList::new(&[tr!("KeepInstalled"), tr!("KeepCurrent")]);
    cleanmethod_row.set_model(Some(&cleanmethod_store));
    cleanmethod_row.set_selected(if cfg.clean_method == "KeepCurrent" {
        1
    } else {
        0
    });
    group.add(&cleanmethod_row);

    let arch_row = adw::ComboRow::new();
    arch_row.set_title(tr!("Architecture"));
    arch_row.set_subtitle(tr!("System architecture"));
    let arch_store = gtk4::StringList::new(&[tr!("auto"), tr!("x86_64"), tr!("x86_64_v3")]);
    arch_row.set_model(Some(&arch_store));
    arch_row.set_selected(match cfg.architecture.as_str() {
        "x86_64" => 1,
        "x86_64_v3" => 2,
        _ => 0,
    });
    group.add(&arch_row);

    let auto_group = adw::PreferencesGroup::new();
    auto_group.set_title(tr!("Scheduled Refresh"));
    auto_group.set_description(Some(tr!(
        "Run mirrorman-refresh.timer in the background via systemd"
    )));
    box_.append(&auto_group);

    let auto_row = adw::ActionRow::new();
    auto_row.set_title(tr!("Enable Background Timer"));
    auto_row.set_subtitle(tr!("Checking timer status..."));
    let auto_switch = gtk4::Switch::new();
    auto_switch.set_valign(gtk4::Align::Center);
    auto_switch.set_sensitive(false);
    auto_row.add_suffix(&auto_switch);
    auto_row.set_activatable_widget(Some(&auto_switch));
    auto_group.add(&auto_row);

    // Query systemd timer off the GTK main thread.
    let auto_switch_q = auto_switch.clone();
    let auto_row_q = auto_row.clone();
    glib::spawn_future_local(async move {
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let active = std::process::Command::new("systemctl")
                .args(["--user", "is-active", "mirrorman-refresh.timer"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "active")
                .unwrap_or(false);
            let _ = tx.send_blocking(active);
        });
        if let Ok(active) = rx.recv().await {
            auto_switch_q.set_active(active);
            auto_switch_q.set_sensitive(true);
            auto_row_q.set_subtitle(if active {
                tr!("Timer is currently active (daily)")
            } else {
                tr!("Timer is currently inactive")
            });
        }
    });

    drop(cfg);

    let cfg_clone = config.clone();
    let bottom_sheet_save = bottom_sheet.clone();
    let parent_c = parent.clone();
    let save_btn_c = save_btn.clone();
    save_btn.connect_clicked(move |_| {
        save_btn_c.set_sensitive(false);
        let enable_timer = auto_switch.is_active();

        let next_cfg = {
            let mut cfg = cfg_clone.lock().unwrap_or_else(|e| e.into_inner());
            cfg.ignore_pkg = ignore_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.hold_pkg = hold_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.no_upgrade = noupgrade_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.no_extract = noextract_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.sync_first = syncfirst_entry
                .text()
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            cfg.check_space = checkspace_switch.is_active();
            cfg.ilovecandy = candy_switch.is_active();
            cfg.parallel_downloads = parallel_spin.value() as i32;
            cfg.clean_method = if cleanmethod_row.selected() == 1 {
                "KeepCurrent".to_string()
            } else {
                "KeepInstalled".to_string()
            };
            cfg.architecture = match arch_row.selected() {
                1 => "x86_64".to_string(),
                2 => "x86_64_v3".to_string(),
                _ => "auto".to_string(),
            };
            PacmanConfig {
                ignore_pkg: cfg.ignore_pkg.clone(),
                hold_pkg: cfg.hold_pkg.clone(),
                no_upgrade: cfg.no_upgrade.clone(),
                no_extract: cfg.no_extract.clone(),
                sync_first: cfg.sync_first.clone(),
                check_space: cfg.check_space,
                ilovecandy: cfg.ilovecandy,
                parallel_downloads: cfg.parallel_downloads,
                clean_method: cfg.clean_method.clone(),
                architecture: cfg.architecture.clone(),
            }
        };

        let sheet = bottom_sheet_save.clone();
        let win = parent_c.clone();
        let btn = save_btn_c.clone();
        glib::spawn_future_local(async move {
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let timer_action = if enable_timer { "enable" } else { "disable" };
                let timer_err = std::process::Command::new("systemctl")
                    .args(["--user", timer_action, "--now", "mirrorman-refresh.timer"])
                    .output()
                    .ok()
                    .and_then(|o| {
                        if o.status.success() {
                            None
                        } else {
                            let s = String::from_utf8_lossy(&o.stderr).trim().to_string();
                            Some(if s.is_empty() {
                                "Failed to update refresh timer".to_string()
                            } else {
                                s
                            })
                        }
                    });
                let save_res = save_pacman_config(&next_cfg);
                let _ = tx.send_blocking((save_res, timer_err));
            });

            if let Ok((save_res, timer_err)) = rx.recv().await {
                btn.set_sensitive(true);
                match save_res {
                    Ok(()) => {
                        sheet.set_open(false);
                        if let Some(err) = timer_err {
                            crate::state::toast(
                                &win,
                                &format!("{} ({err})", tr!("Settings saved; timer update failed")),
                            );
                        } else {
                            crate::state::toast(&win, tr!("Pacman settings saved"));
                        }
                    }
                    Err(e) => {
                        crate::state::alert(&win, tr!("Failed to Save Settings"), &e);
                    }
                }
            }
        });
    });

    bottom_sheet.set_sheet(Some(&toolbar_view));
    bottom_sheet.set_open(true);
}

fn save_pacman_config(cfg: &PacmanConfig) -> Result<(), String> {
    let content = std::fs::read_to_string(PACMAN_CONF)
        .map_err(|e| format!("Failed to read pacman.conf: {e}"))?;

    let mut new_lines: Vec<String> = Vec::new();
    let mut in_options = false;
    let mut added = std::collections::HashSet::new();

    let updates: Vec<(&str, Option<String>)> = vec![
        (
            "IgnorePkg",
            if cfg.ignore_pkg.is_empty() {
                None
            } else {
                Some(format!("IgnorePkg = {}\n", cfg.ignore_pkg.join(" ")))
            },
        ),
        (
            "HoldPkg",
            if cfg.hold_pkg.is_empty() {
                None
            } else {
                Some(format!("HoldPkg = {}\n", cfg.hold_pkg.join(" ")))
            },
        ),
        (
            "NoUpgrade",
            if cfg.no_upgrade.is_empty() {
                None
            } else {
                Some(format!("NoUpgrade = {}\n", cfg.no_upgrade.join(" ")))
            },
        ),
        (
            "NoExtract",
            if cfg.no_extract.is_empty() {
                None
            } else {
                Some(format!("NoExtract = {}\n", cfg.no_extract.join(" ")))
            },
        ),
        (
            "SyncFirst",
            if cfg.sync_first.is_empty() {
                None
            } else {
                Some(format!("SyncFirst = {}\n", cfg.sync_first.join(" ")))
            },
        ),
        (
            "CheckSpace",
            if cfg.check_space {
                Some("CheckSpace\n".to_string())
            } else {
                None
            },
        ),
        (
            "ILoveCandy",
            if cfg.ilovecandy {
                Some("ILoveCandy\n".to_string())
            } else {
                None
            },
        ),
        (
            "ParallelDownloads",
            Some(format!("ParallelDownloads = {}\n", cfg.parallel_downloads)),
        ),
        (
            "CleanMethod",
            Some(format!("CleanMethod = {}\n", cfg.clean_method)),
        ),
        (
            "Architecture",
            Some(format!("Architecture = {}\n", cfg.architecture)),
        ),
    ];

    for line in content.lines() {
        let stripped = line.trim().to_string();
        let lowered = stripped.to_lowercase();

        if lowered == "[options]" {
            in_options = true;
            new_lines.push(line.to_string());
            continue;
        }

        if in_options && stripped.starts_with('[') && lowered != "[options]" {
            for (key, val) in &updates {
                if let Some(v) = val {
                    if !added.contains(key) {
                        new_lines.push(v.trim_end().to_string());
                        added.insert(key);
                    }
                }
            }
            in_options = false;
            new_lines.push(line.to_string());
            continue;
        }

        if in_options {
            let key = line_key(line);
            if let Some((key, _)) = updates.iter().find(|(k, _)| *k == key.as_str()) {
                if !added.contains(key) {
                    added.insert(key);
                }
                continue;
            }
            new_lines.push(line.to_string());
        } else {
            new_lines.push(line.to_string());
        }
    }

    if in_options {
        for (key, val) in &updates {
            if let Some(v) = val {
                if !added.contains(key) {
                    new_lines.push(v.trim_end().to_string());
                    added.insert(key);
                }
            }
        }
    }

    // Backups of /etc/pacman.conf are handled inside mirrorman-helper.
    let result = new_lines.join("\n") + "\n";
    mirrorman_core::helper_client::HelperClient::save_pacman_conf(&result)
}

fn line_key(line: &str) -> String {
    let s = line.trim();
    if s.starts_with('#') {
        return String::new();
    }
    s.split('=').next().unwrap_or("").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_default_config() {
        let content = "[options]\n#ParallelDownloads = 5\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.parallel_downloads, 5);
        assert!(!cfg.ilovecandy);
    }

    #[test]
    fn parse_ignore_pkg() {
        let content = "[options]\nIgnorePkg = linux linux-headers\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.ignore_pkg, vec!["linux", "linux-headers"]);
    }

    #[test]
    fn parse_hold_pkg() {
        let content = "[options]\nHoldPkg = glibc pacman\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.hold_pkg, vec!["glibc", "pacman"]);
    }

    #[test]
    fn parse_parallel_downloads() {
        let content = "[options]\nParallelDownloads = 10\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.parallel_downloads, 10);
    }

    #[test]
    fn parse_boolean_flags() {
        let content = "[options]\nCheckSpace\nILoveCandy\n";
        let cfg = PacmanConfig::from_str(content);
        assert!(cfg.check_space);
        assert!(cfg.ilovecandy);
    }

    #[test]
    fn parse_architecture() {
        let content = "[options]\nArchitecture = x86_64_v3\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.architecture, "x86_64_v3");
    }

    #[test]
    fn parse_clean_method() {
        let content = "[options]\nCleanMethod = KeepCurrent\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.clean_method, "KeepCurrent");
    }

    #[test]
    fn parse_commented_lines_ignored() {
        let content = "[options]\n#IgnorePkg = firefox\n#CheckSpace\n#ILoveCandy\n";
        let cfg = PacmanConfig::from_str(content);
        assert!(cfg.ignore_pkg.is_empty());
        assert!(!cfg.check_space);
        assert!(!cfg.ilovecandy);
    }

    #[test]
    fn parse_stops_at_next_section() {
        let content = "[options]\nIgnorePkg = firefox\nParallelDownloads = 10\n\n[core]\nInclude = /etc/pacman.d/mirrorlist\nIgnorePkg = should-not-parse\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.ignore_pkg, vec!["firefox"]);
        assert_eq!(cfg.parallel_downloads, 10);
    }

    #[test]
    fn parse_no_upgrade_no_extract() {
        let content =
            "[options]\nNoUpgrade = etc/pacman.d/mirrorlist\nNoExtract = usr/share/doc/*\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.no_upgrade, vec!["etc/pacman.d/mirrorlist"]);
        assert_eq!(cfg.no_extract, vec!["usr/share/doc/*"]);
    }

    #[test]
    fn parse_sync_first() {
        let content = "[options]\nSyncFirst = pacman\n";
        let cfg = PacmanConfig::from_str(content);
        assert_eq!(cfg.sync_first, vec!["pacman"]);
    }

    #[test]
    fn line_key_returns_empty_for_comments() {
        assert_eq!(line_key("#IgnorePkg = foo"), "");
    }

    #[test]
    fn line_key_extracts_key() {
        assert_eq!(line_key("IgnorePkg = foo"), "IgnorePkg");
        assert_eq!(line_key("CheckSpace"), "CheckSpace");
    }
}
