use std::rc::Rc;

use adw::prelude::*;
use adw::ResponseAppearance;
use gtk4::glib;
use mirrorman_core::helper_client::HelperClient;
use mirrorman_core::mirror_manager::{MirrorManager, MIRRORLIST_BACKUP};
use mirrorman_core::tr;

use crate::state::{alert, set_accessible_name, toast};

pub fn show_raw_editor_dialog(parent: &adw::ApplicationWindow, on_saved: Rc<dyn Fn()>) {
    let win = adw::Window::new();
    win.set_transient_for(Some(parent));
    win.set_modal(true);
    win.set_title(Some(tr!("Edit Raw Mirrorlist")));
    win.set_default_size(760, 560);

    let toolbar_view = adw::ToolbarView::new();
    win.set_content(Some(&toolbar_view));

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        tr!("Edit Raw Mirrorlist"),
        "/etc/pacman.d/mirrorlist",
    )));
    toolbar_view.add_top_bar(&header);

    let reload_btn = gtk4::Button::from_icon_name("view-refresh-symbolic");
    reload_btn.set_tooltip_text(Some(tr!("Reload from disk")));
    set_accessible_name(&reload_btn, tr!("Reload mirrorlist"));
    header.pack_start(&reload_btn);

    let restore_btn = gtk4::Button::with_label(tr!("Restore Backup"));
    restore_btn.set_tooltip_text(Some(tr!("Load /etc/pacman.d/mirrorlist.backup")));
    header.pack_start(&restore_btn);

    let copy_btn = gtk4::Button::from_icon_name("edit-copy-symbolic");
    copy_btn.set_tooltip_text(Some(tr!("Copy Mirrorlist")));
    set_accessible_name(&copy_btn, tr!("Copy Mirrorlist"));
    header.pack_end(&copy_btn);

    let save_btn = gtk4::Button::with_label(tr!("Save"));
    save_btn.add_css_class("suggested-action");
    header.pack_end(&save_btn);

    let body = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.set_margin_top(10);
    body.set_margin_bottom(16);
    toolbar_view.set_content(Some(&body));

    let status_lbl = gtk4::Label::new(Some(""));
    status_lbl.add_css_class("caption");
    status_lbl.add_css_class("dim-label");
    status_lbl.add_css_class("numeric");
    status_lbl.set_halign(gtk4::Align::Start);
    body.append(&status_lbl);

    let frame = gtk4::Frame::new(None);
    frame.set_vexpand(true);

    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_propagate_natural_width(false);
    scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);

    let text_view = gtk4::TextView::new();
    text_view.set_monospace(true);
    text_view.set_left_margin(12);
    text_view.set_right_margin(12);
    text_view.set_top_margin(10);
    text_view.set_bottom_margin(10);
    text_view.set_wrap_mode(gtk4::WrapMode::None);
    scroll.set_child(Some(&text_view));
    frame.set_child(Some(&scroll));
    body.append(&frame);

    let update_status = {
        let status_lbl = status_lbl.clone();
        move |text: &str| {
            let servers = text
                .lines()
                .filter(|l| l.trim_start().starts_with("Server ="))
                .count();
            let lines = text.lines().count();
            status_lbl.set_text(&format!("{servers} server(s) · {lines} line(s)"));
        }
    };

    let initial = MirrorManager::read_current_mirrorlist();
    let buffer = text_view.buffer();
    buffer.set_text(&initial);
    update_status(&initial);

    {
        let update_status = update_status.clone();
        buffer.connect_changed(move |buf| {
            let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
            update_status(&text);
        });
    }

    {
        let buffer = buffer.clone();
        let parent_c = parent.clone();
        reload_btn.connect_clicked(move |_| {
            buffer.set_text(&MirrorManager::read_current_mirrorlist());
            toast(&parent_c, tr!("Reloaded /etc/pacman.d/mirrorlist"));
        });
    }

    {
        let buffer = buffer.clone();
        let parent_c = parent.clone();
        restore_btn.connect_clicked(move |_| match std::fs::read_to_string(MIRRORLIST_BACKUP) {
            Ok(content) => {
                buffer.set_text(&content);
                toast(&parent_c, tr!("Backup loaded; click Save to apply"));
            }
            Err(_) => {
                alert(
                    &parent_c,
                    tr!("No Backup Found"),
                    tr!("No backup file found at /etc/pacman.d/mirrorlist.backup."),
                );
            }
        });
    }

    {
        let buffer = buffer.clone();
        let parent_c = parent.clone();
        copy_btn.connect_clicked(move |_| {
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            if let Some(d) = gtk4::gdk::Display::default() {
                d.clipboard().set_text(&text);
            }
            toast(&parent_c, tr!("Mirrorlist copied to clipboard"));
        });
    }

    {
        let buffer = buffer.clone();
        let parent_c = parent.clone();
        let win_c = win.clone();
        let save_btn_c = save_btn.clone();
        let on_saved_c = on_saved.clone();
        save_btn.connect_clicked(move |_| {
            let text = buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), false)
                .to_string();
            let server_count = text
                .lines()
                .filter(|l| l.trim_start().starts_with("Server ="))
                .count();
            if server_count == 0 {
                let d = adw::AlertDialog::new(
                    Some(tr!("Save Empty Mirrorlist?")),
                    Some(tr!(
                        "No active 'Server =' lines were found. Saving this could break pacman downloads."
                    )),
                );
                d.add_response("cancel", tr!("Cancel"));
                d.add_response("save", tr!("Save Anyway"));
                d.set_response_appearance("save", ResponseAppearance::Destructive);
                let p = parent_c.clone();
                let w = win_c.clone();
                let b = save_btn_c.clone();
                let t = text.clone();
                let cb = on_saved_c.clone();
                d.connect_response(None, move |_, resp| {
                    if resp == "save" {
                        save_async(&p, &w, &b, t.clone(), cb.clone());
                    }
                });
                d.present(Some(&win_c));
                return;
            }
            save_async(&parent_c, &win_c, &save_btn_c, text, on_saved_c.clone());
        });
    }

    win.present();
}

fn save_async(
    parent: &adw::ApplicationWindow,
    win: &adw::Window,
    btn: &gtk4::Button,
    content: String,
    on_saved: Rc<dyn Fn()>,
) {
    btn.set_sensitive(false);
    let (tx, rx) = async_channel::bounded::<Result<(), String>>(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(HelperClient::save_mirrorlist(&content));
    });
    let parent_d = parent.clone();
    let win_d = win.clone();
    let btn_d = btn.clone();
    glib::spawn_future_local(async move {
        if let Ok(res) = rx.recv().await {
            btn_d.set_sensitive(true);
            match res {
                Ok(()) => {
                    on_saved();
                    toast(&parent_d, tr!("Mirrorlist saved"));
                    win_d.destroy();
                }
                Err(e) => alert(&parent_d, tr!("Save Failed"), &e),
            }
        }
    });
}
