use std::rc::Rc;
use std::sync::{Arc, Mutex};

use adw::prelude::*;
use mirrorman_core::mirror_manager::{Mirror, MirrorManager};
use mirrorman_core::tr;

use crate::state::set_accessible_name;

const INITIAL_ROW_LIMIT: usize = 40;

pub fn format_status_line(mirrors: &[Mirror]) -> String {
    if mirrors.is_empty() {
        return String::new();
    }
    let total = mirrors.len();
    let enabled = mirrors.iter().filter(|m| m.enabled).count();
    let tested = mirrors.iter().filter(|m| m.speed.is_some()).count();
    let best = mirrors
        .iter()
        .filter_map(|m| m.speed)
        .fold(f64::INFINITY, f64::min);

    if tested > 0 && best.is_finite() {
        format!("{total} mirrors · {enabled} enabled · {tested} tested · fastest {best:.0} ms")
    } else {
        format!("{total} mirrors · {enabled} enabled")
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_mirror_list(
    scroll: &gtk4::ScrolledWindow,
    list: &gtk4::ListBox,
    mirrors: &[Mirror],
    filter: &str,
    has_fetched: bool,
    show_all: bool,
    mm: &Arc<Mutex<MirrorManager>>,
    search_entry: &gtk4::SearchEntry,
    status_label: &gtk4::Label,
    on_show_all: &Rc<dyn Fn()>,
) {
    status_label.set_text(&format_status_line(mirrors));

    while let Some(c) = list.first_child() {
        list.remove(&c);
    }

    if mirrors.is_empty() {
        let status = if has_fetched {
            adw::StatusPage::builder()
                .icon_name("system-search-symbolic")
                .title(tr!("No Mirrors Found"))
                .description(tr!(
                    "No mirrors matched your filters. Try allowing more protocols, countries, or turning off 'Up-to-date only'."
                ))
                .build()
        } else {
            adw::StatusPage::builder()
                .icon_name("network-server-symbolic")
                .title(tr!("No Mirrors Loaded"))
                .description(tr!("Refresh to download the latest Arch Linux mirror list."))
                .build()
        };
        scroll.set_child(Some(&status));
        return;
    }

    let filter_lower = filter.to_lowercase();
    let mut matched = 0usize;
    let mut rendered = 0usize;
    let limit = if show_all {
        usize::MAX
    } else {
        INITIAL_ROW_LIMIT
    };

    for m in mirrors {
        if !filter_lower.is_empty() {
            let url_match = m.url.to_lowercase().contains(&filter_lower);
            let country_match = m.country.to_lowercase().contains(&filter_lower);
            let protocol_match = m.protocol.to_lowercase().contains(&filter_lower);
            if !url_match && !country_match && !protocol_match {
                continue;
            }
        }
        matched += 1;
        if rendered >= limit {
            continue;
        }
        rendered += 1;

        let row = adw::ActionRow::new();
        row.set_title(&m.url);
        row.set_title_lines(1);
        row.set_subtitle_lines(1);

        // Concise, scannable subtitle (HIG: deference to content).
        let mut meta = Vec::new();
        if !m.country.is_empty() {
            meta.push(m.country.clone());
        }
        meta.push(m.protocol.to_uppercase());
        if m.ipv6 {
            meta.push("IPv6".to_string());
        }
        if let Some(date) = m.last_sync.as_ref().and_then(|s| s.split('T').next()) {
            meta.push(date.to_string());
        }
        row.set_subtitle(&meta.join(" · "));

        // Right-aligned native Libadwaita numeric latency + health text.
        let latency_label = gtk4::Label::new(None);
        latency_label.set_valign(gtk4::Align::Center);
        latency_label.add_css_class("numeric");
        match m.speed {
            Some(ms) => {
                latency_label.set_text(&format!("{ms:.0} ms"));
                if ms < 100.0 {
                    latency_label.add_css_class("success");
                } else if ms < 300.0 {
                    latency_label.add_css_class("warning");
                } else {
                    latency_label.add_css_class("error");
                }
            }
            None => {
                latency_label.add_css_class("dim-label");
                if let Some(ms) = m.availability_latency {
                    latency_label.set_text(&format!("{ms:.0} ms"));
                } else {
                    latency_label.set_text("-");
                }
            }
        }
        row.add_suffix(&latency_label);

        let sw = gtk4::Switch::new();
        sw.set_active(m.enabled);
        sw.set_valign(gtk4::Align::Center);
        set_accessible_name(&sw, &format!("{} {}", tr!("Enable"), m.url));
        let mm_c = mm.clone();
        let status_c = status_label.clone();
        let url_key = m.url.clone();
        sw.connect_state_set(move |_, active| {
            let mut mgr = mm_c.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(target) = mgr.mirrors.iter_mut().find(|x| x.url == url_key) {
                target.enabled = active;
            }
            status_c.set_text(&format_status_line(&mgr.mirrors));
            glib::Propagation::Proceed
        });
        row.add_suffix(&sw);
        row.set_activatable_widget(Some(&sw));

        list.append(&row);
    }

    if matched == 0 {
        let status = adw::StatusPage::builder()
            .icon_name("system-search-symbolic")
            .title(tr!("No Matches"))
            .description(tr!("Try a different search term."))
            .build();
        let clear_btn = gtk4::Button::with_label(tr!("Clear Search"));
        clear_btn.add_css_class("pill");
        clear_btn.set_halign(gtk4::Align::Center);
        let search_c = search_entry.clone();
        clear_btn.connect_clicked(move |_| search_c.set_text(""));
        status.set_child(Some(&clear_btn));
        scroll.set_child(Some(&status));
        return;
    }

    if matched > rendered {
        let remaining = matched - rendered;
        let more_row = adw::ActionRow::new();
        more_row.set_title(&format!("Show {remaining} more mirrors"));
        more_row.set_activatable(true);
        let btn = gtk4::Button::with_label(tr!("Show All"));
        btn.set_valign(gtk4::Align::Center);
        btn.add_css_class("flat");
        let cb1 = on_show_all.clone();
        btn.connect_clicked(move |_| cb1());
        let cb2 = on_show_all.clone();
        more_row.connect_activated(move |_| cb2());
        more_row.add_suffix(&btn);
        list.append(&more_row);
    }

    scroll.set_child(Some(list));
}
