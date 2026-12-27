use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use adw::prelude::*;
use adw::ResponseAppearance;
use mirrorman_core::repo_config;
use mirrorman_core::tr;

use crate::state::{set_accessible_name, AppEvent, SwitchState};

pub struct ReposView {
    pub widget: adw::ToolbarView,
    pub header: adw::HeaderBar,
    pub custom_group: adw::PreferencesGroup,
    pub custom_list: gtk4::ListBox,
}

pub fn build_repos_view(
    parent: &adw::ApplicationWindow,
    rc: Arc<Mutex<repo_config::RepoConfig>>,
    tx: async_channel::Sender<AppEvent>,
    activity: crate::state::ActivityHub,
    repo_switches: &Rc<RefCell<HashMap<String, SwitchState>>>,
    custom_repo_rows: &Rc<RefCell<HashMap<String, adw::ActionRow>>>,
) -> ReposView {
    let toolbar_view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        tr!("Repositories"),
        tr!("Manage standard, third-party, and custom pacman repositories"),
    )));
    let add_repo_btn = gtk4::Button::with_label(tr!("Add Repository"));
    add_repo_btn.add_css_class("suggested-action");
    header.pack_end(&add_repo_btn);
    toolbar_view.add_top_bar(&header);

    let page = adw::PreferencesPage::new();
    toolbar_view.set_content(Some(&page));

    let repo_group = adw::PreferencesGroup::new();
    repo_group.set_title(tr!("Standard Repositories"));
    repo_group.set_description(Some(tr!("Core Arch/Parch package repositories")));
    page.add(&repo_group);

    let third_group = adw::PreferencesGroup::new();
    third_group.set_title(tr!("Third-Party Repositories"));
    third_group.set_description(Some(tr!(
        "Enabling these imports their keyring and configures pacman.conf"
    )));
    page.add(&third_group);

    let custom_group = adw::PreferencesGroup::new();
    custom_group.set_title(tr!("Custom Repositories"));
    custom_group.set_description(Some(tr!(
        "User-defined repositories loaded from /etc/pacman.conf"
    )));
    page.add(&custom_group);

    let custom_list = gtk4::ListBox::new();
    custom_list.set_selection_mode(gtk4::SelectionMode::None);
    custom_list.add_css_class("boxed-list");
    custom_group.add(&custom_list);

    {
        let config = rc.lock().unwrap_or_else(|e| e.into_inner());
        for name in &config.standard_repos {
            let row = adw::ActionRow::new();
            row.set_title(name);
            let sw = gtk4::Switch::new();
            sw.set_active(*config.repositories.get(name).unwrap_or(&false));
            sw.set_valign(gtk4::Align::Center);
            set_accessible_name(&sw, &format!("{} {name}", tr!("Enable")));
            row.add_suffix(&sw);
            row.set_activatable_widget(Some(&sw));
            repo_group.add(&row);
            connect_repo_switch(
                &sw,
                name,
                rc.clone(),
                tx.clone(),
                activity.clone(),
                false,
                repo_switches,
            );
        }
        let labels = [tr!("Chaotic-AUR"), tr!("BlackArch"), tr!("ArchLinuxCN")];
        for (i, name) in config.third_party_repos.iter().enumerate() {
            let row = adw::ActionRow::new();
            row.set_title(labels.get(i).copied().unwrap_or(name));
            let sw = gtk4::Switch::new();
            sw.set_active(*config.repositories.get(name).unwrap_or(&false));
            sw.set_valign(gtk4::Align::Center);
            set_accessible_name(&sw, &format!("{} {name}", tr!("Enable")));
            row.add_suffix(&sw);
            row.set_activatable_widget(Some(&sw));
            third_group.add(&row);
            connect_repo_switch(
                &sw,
                name,
                rc.clone(),
                tx.clone(),
                activity.clone(),
                true,
                repo_switches,
            );
        }
        for name in &config.custom_repos {
            let enabled = *config.repositories.get(name).unwrap_or(&false);
            let row = build_custom_repo_row(
                name,
                enabled,
                rc.clone(),
                tx.clone(),
                activity.clone(),
                repo_switches,
            );
            custom_list.append(&row);
            custom_repo_rows.borrow_mut().insert(name.clone(), row);
        }
        custom_group.set_visible(!config.custom_repos.is_empty());
    }

    {
        let rc = rc.clone();
        let tx = tx.clone();
        let win = parent.clone();
        let act = activity.clone();
        add_repo_btn
            .connect_clicked(move |_| show_add_repo_dialog(&win, rc.clone(), tx.clone(), act.clone()));
    }

    ReposView {
        widget: toolbar_view,
        header,
        custom_group,
        custom_list,
    }
}

pub fn connect_repo_switch(
    sw: &gtk4::Switch,
    name: &str,
    rc: Arc<Mutex<repo_config::RepoConfig>>,
    tx: async_channel::Sender<AppEvent>,
    activity: crate::state::ActivityHub,
    is_third: bool,
    registry: &Rc<RefCell<HashMap<String, SwitchState>>>,
) {
    let busy = Arc::new(AtomicBool::new(false));
    registry.borrow_mut().insert(
        name.to_string(),
        SwitchState {
            sw: sw.clone(),
            busy,
        },
    );

    let registry_c = registry.clone();
    let name_c = name.to_string();
    let activity_c = activity.clone();
    sw.connect_state_set(move |_, active| {
        let Some(state) = registry_c.borrow().get(&name_c).cloned() else {
            return glib::Propagation::Proceed;
        };
        if state.busy.swap(true, Ordering::SeqCst) {
            return glib::Propagation::Proceed;
        }
        state.sw.set_sensitive(false);
        activity_c.start_spinning(tr!("Updating repository..."));

        let rc = rc.clone();
        let tx = tx.clone();
        let name = name_c.clone();
        let active_c = active;
        std::thread::spawn(move || {
            let outcome: Result<(), String> = (|| {
                if is_third && active_c {
                    let cfg = rc.lock().unwrap_or_else(|e| e.into_inner());
                    cfg.enable_third_party(&name)?;
                }
                let mut cfg = rc.lock().unwrap_or_else(|e| e.into_inner());
                cfg.toggle_repo_in_config(&name, active_c, is_third)
            })();

            let event = match outcome {
                Ok(()) => AppEvent::ToggleDone(name),
                Err(error) => AppEvent::ToggleFail {
                    name,
                    revert_to: !active_c,
                    error,
                },
            };
            let _ = tx.send_blocking(event);
        });

        glib::Propagation::Proceed
    });
}

pub fn build_custom_repo_row(
    name: &str,
    enabled: bool,
    rc: Arc<Mutex<repo_config::RepoConfig>>,
    tx: async_channel::Sender<AppEvent>,
    activity: crate::state::ActivityHub,
    repo_switches: &Rc<RefCell<HashMap<String, SwitchState>>>,
) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_title(name);
    row.set_subtitle(tr!("Custom repository"));

    let del_btn = gtk4::Button::from_icon_name("user-trash-symbolic");
    del_btn.add_css_class("flat");
    del_btn.add_css_class("error");
    del_btn.set_valign(gtk4::Align::Center);
    del_btn.set_tooltip_text(Some(tr!("Remove Repository")));
    set_accessible_name(&del_btn, &format!("{} {name}", tr!("Remove")));
    {
        let rc_c = rc.clone();
        let tx_c = tx.clone();
        let name_c = name.to_string();
        let act_c = activity.clone();
        del_btn.connect_clicked(move |_| {
            act_c.start_spinning(tr!("Removing repository..."));
            let rc_t = rc_c.clone();
            let tx_t = tx_c.clone();
            let name_t = name_c.clone();
            std::thread::spawn(move || {
                let res = rc_t
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove_repository(&name_t);
                match res {
                    Ok(()) => {
                        let _ = tx_t.send_blocking(AppEvent::RepoRemoved(name_t));
                    }
                    Err(e) => {
                        let _ = tx_t.send_blocking(AppEvent::Error(e));
                    }
                }
            });
        });
    }
    row.add_suffix(&del_btn);

    let sw = gtk4::Switch::new();
    sw.set_active(enabled);
    sw.set_valign(gtk4::Align::Center);
    set_accessible_name(&sw, &format!("{} {name}", tr!("Enable")));
    row.add_suffix(&sw);
    row.set_activatable_widget(Some(&sw));
    connect_repo_switch(&sw, name, rc, tx, activity, false, repo_switches);
    row
}

fn show_add_repo_dialog(
    win: &adw::ApplicationWindow,
    rc: Arc<Mutex<repo_config::RepoConfig>>,
    tx: async_channel::Sender<AppEvent>,
    activity: crate::state::ActivityHub,
) {
    let dialog = adw::AlertDialog::new(
        Some(tr!("Add Repository")),
        Some(tr!("Enter a repository name and server URL")),
    );

    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    let name_entry = gtk4::Entry::new();
    name_entry.set_placeholder_text(Some(tr!("Repository name (e.g. myrepo)")));
    let url_entry = gtk4::Entry::new();
    url_entry.set_placeholder_text(Some(tr!(
        "Server URL (e.g. https://mirror.example.com/$repo/os/$arch)"
    )));

    let siglevel_label = gtk4::Label::new(Some(tr!("SigLevel")));
    siglevel_label.set_halign(gtk4::Align::Start);
    let siglevel_model = gtk4::StringList::new(&[
        "",
        "Never",
        "Optional",
        "Required",
        "Optional TrustAll",
        "Required TrustAll",
        "Optional TrustedOnly",
        "Required TrustedOnly",
    ]);
    let siglevel_dropdown =
        gtk4::DropDown::new(Some(siglevel_model.clone()), None::<&gtk4::Expression>);
    siglevel_dropdown.set_selected(4);
    content.append(&name_entry);
    content.append(&url_entry);
    content.append(&siglevel_label);
    content.append(&siglevel_dropdown);
    dialog.set_extra_child(Some(&content));

    dialog.add_response("cancel", tr!("Cancel"));
    dialog.add_response("add", tr!("Add"));
    dialog.set_response_appearance("add", ResponseAppearance::Suggested);

    let act_c = activity.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp != "add" {
            return;
        }
        act_c.start_spinning(tr!("Adding repository..."));
        let name = name_entry.text().to_string();
        let url = url_entry.text().to_string();
        let siglevel = siglevel_model
            .string(siglevel_dropdown.selected())
            .map(|s| s.to_string())
            .unwrap_or_default();

        let rc = rc.clone();
        let tx = tx.clone();
        std::thread::spawn(move || {
            let result = rc
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .add_repository(&name, &url, &siglevel);
            match result {
                Ok(()) => {
                    let _ = tx.send_blocking(AppEvent::RepoAdded(name.trim().to_string()));
                }
                Err(e) => {
                    let _ = tx.send_blocking(AppEvent::Error(e));
                }
            }
        });
    });

    dialog.present(Some(win));
}
