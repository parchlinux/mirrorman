use adw::prelude::*;
use mirrorman_core::tr;

pub struct FilterControls {
    pub list: gtk4::ListBox,
    pub country_row: adw::ActionRow,
    pub country_flow: gtk4::FlowBox,
    pub http_check: gtk4::CheckButton,
    pub https_check: gtk4::CheckButton,
    pub ipv4_check: gtk4::CheckButton,
    pub ipv6_check: gtk4::CheckButton,
    pub status_check: gtk4::Switch,
}

pub fn build_filter_controls(parent: &adw::ApplicationWindow) -> FilterControls {
    let country_win = adw::Window::new();
    country_win.set_transient_for(Some(parent));
    country_win.set_modal(true);
    country_win.set_hide_on_close(true);
    country_win.set_title(Some(tr!("Select Countries")));
    country_win.set_default_size(420, 480);

    let country_tv = adw::ToolbarView::new();
    let country_hdr = adw::HeaderBar::new();
    let done_btn = gtk4::Button::with_label(tr!("Done"));
    done_btn.add_css_class("suggested-action");
    country_hdr.pack_end(&done_btn);
    country_tv.add_top_bar(&country_hdr);

    let country_scroll = gtk4::ScrolledWindow::new();
    country_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    country_scroll.set_vexpand(true);

    let country_flow = gtk4::FlowBox::new();
    country_flow.set_selection_mode(gtk4::SelectionMode::None);
    country_flow.set_max_children_per_line(2);
    country_flow.set_min_children_per_line(1);
    country_flow.set_margin_top(12);
    country_flow.set_margin_bottom(12);
    country_flow.set_margin_start(16);
    country_flow.set_margin_end(16);
    country_scroll.set_child(Some(&country_flow));
    country_tv.set_content(Some(&country_scroll));
    country_win.set_content(Some(&country_tv));

    {
        let cw = country_win.clone();
        done_btn.connect_clicked(move |_| cw.set_visible(false));
    }

    let filter_expander = adw::ExpanderRow::new();
    filter_expander.set_title(tr!("Mirror Filters"));
    filter_expander.set_subtitle(tr!("Worldwide · HTTP/HTTPS · IPv4 · Synced"));
    filter_expander.set_subtitle_lines(1);
    filter_expander.set_expanded(false);

    let country_row = adw::ActionRow::new();
    country_row.set_title(tr!("Country"));
    country_row.set_subtitle(tr!("Worldwide"));
    country_row.set_activatable(true);
    country_row.add_suffix(&gtk4::Image::from_icon_name("go-next-symbolic"));
    filter_expander.add_row(&country_row);
    add_worldwide_toggle(&country_flow, &country_row);

    {
        let cw = country_win.clone();
        country_row.connect_activated(move |_| cw.present());
    }

    let protocol_row = adw::ActionRow::new();
    protocol_row.set_title(tr!("Protocol"));
    let protocol_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    let http_check = gtk4::CheckButton::with_label("HTTP");
    http_check.set_active(true);
    let https_check = gtk4::CheckButton::with_label("HTTPS");
    https_check.set_active(true);
    protocol_box.append(&http_check);
    protocol_box.append(&https_check);
    protocol_row.add_suffix(&protocol_box);
    filter_expander.add_row(&protocol_row);

    let ip_row = adw::ActionRow::new();
    ip_row.set_title(tr!("IP Version"));
    let ip_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    let ipv4_check = gtk4::CheckButton::with_label("IPv4");
    ipv4_check.set_active(true);
    let ipv6_check = gtk4::CheckButton::with_label("IPv6");
    ip_box.append(&ipv4_check);
    ip_box.append(&ipv6_check);
    ip_row.add_suffix(&ip_box);
    filter_expander.add_row(&ip_row);

    let status_row = adw::ActionRow::new();
    status_row.set_title(tr!("Up-to-date only"));
    status_row.set_subtitle(tr!("Show only mirrors synced within the last 24 hours"));
    let status_check = gtk4::Switch::new();
    status_check.set_valign(gtk4::Align::Center);
    status_check.set_active(true);
    status_row.add_suffix(&status_check);
    status_row.set_activatable_widget(Some(&status_check));
    filter_expander.add_row(&status_row);

    let list = gtk4::ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_margin_start(16);
    list.set_margin_end(16);
    list.set_margin_top(4);
    list.set_margin_bottom(8);
    list.append(&filter_expander);

    FilterControls {
        list,
        country_row,
        country_flow,
        http_check,
        https_check,
        ipv4_check,
        ipv6_check,
        status_check,
    }
}

pub fn populate_countries(flow: &gtk4::FlowBox, row: &adw::ActionRow, countries: &[String]) {
    while let Some(c) = flow.first_child() {
        flow.remove(&c);
    }
    let world = add_worldwide_toggle(flow, row);
    for c in countries {
        if !c.is_empty() {
            add_country_toggle(flow, &world, row, c);
        }
    }
}

pub fn selected_countries(flow: &gtk4::FlowBox) -> Vec<String> {
    country_children(flow)
        .iter()
        .filter(|btn| btn.is_active() && btn.label().as_deref() != Some(tr!("Worldwide")))
        .filter_map(|btn| btn.label().map(|l| l.to_string()))
        .collect()
}

fn country_children(flow: &gtk4::FlowBox) -> Vec<gtk4::CheckButton> {
    let mut out = Vec::new();
    let mut child = flow.first_child();
    while let Some(c) = child {
        if let Ok(fbc) = c.clone().downcast::<gtk4::FlowBoxChild>() {
            if let Some(btn) = fbc
                .child()
                .and_then(|w| w.downcast::<gtk4::CheckButton>().ok())
            {
                out.push(btn);
            }
        }
        child = c.next_sibling();
    }
    out
}

fn update_country_subtitle(row: &adw::ActionRow, flow: &gtk4::FlowBox) {
    let sel = selected_countries(flow);
    let text = if sel.is_empty() {
        tr!("Worldwide").to_string()
    } else {
        sel.join(", ")
    };
    row.set_subtitle(&text);
}

fn add_worldwide_toggle(flow: &gtk4::FlowBox, row: &adw::ActionRow) -> gtk4::CheckButton {
    let world = gtk4::CheckButton::with_label(tr!("Worldwide"));
    world.set_active(true);
    let flow_clone = flow.clone();
    let row_clone = row.clone();
    world.connect_toggled(move |b| {
        if b.is_active() {
            for btn in country_children(&flow_clone) {
                if btn.label().as_deref() != Some(tr!("Worldwide")) && btn.is_active() {
                    btn.set_active(false);
                }
            }
            update_country_subtitle(&row_clone, &flow_clone);
        }
    });
    flow.append(&world);
    world
}

fn add_country_toggle(
    flow: &gtk4::FlowBox,
    worldwide: &gtk4::CheckButton,
    row: &adw::ActionRow,
    name: &str,
) {
    let btn = gtk4::CheckButton::with_label(name);
    let flow_clone = flow.clone();
    let worldwide_clone = worldwide.clone();
    let row_clone = row.clone();
    let name_owned = name.to_string();
    btn.connect_toggled(move |b| {
        if b.is_active() {
            if name_owned != tr!("Worldwide") {
                worldwide_clone.set_active(false);
            }
        } else if name_owned != tr!("Worldwide") {
            let any = country_children(&flow_clone)
                .iter()
                .any(|btn| btn.label().as_deref() != Some(tr!("Worldwide")) && btn.is_active());
            if !any {
                worldwide_clone.set_active(true);
            }
        }
        update_country_subtitle(&row_clone, &flow_clone);
    });
    flow.append(&btn);
}
