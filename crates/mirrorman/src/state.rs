use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use adw::prelude::*;
use mirrorman_core::mirror_manager::{Mirror, SortMode};
use mirrorman_core::tr;

use crate::progress_ring::ProgressRing;

pub enum AppEvent {
    FetchOk {
        mirrors: Vec<Mirror>,
        countries: Vec<String>,
    },
    FetchErr(String),
    TestProgress {
        done: usize,
        total: usize,
    },
    TestOk {
        mirrors: Vec<Mirror>,
        cancelled: bool,
    },
    AvailabilityOk {
        mirrors: Vec<Mirror>,
    },
    CountriesLoaded(Vec<String>),
    ToggleDone(String),
    ToggleFail {
        name: String,
        revert_to: bool,
        error: String,
    },
    RepoAdded(String),
    RepoRemoved(String),
    Error(String),
}

#[derive(Clone)]
pub struct SwitchState {
    pub sw: gtk4::Switch,
    pub busy: Arc<AtomicBool>,
}

pub struct AppUiState {
    pub sort_mode: SortMode,
    pub has_fetched: bool,
    pub is_loading: bool,
    pub show_all_rows: bool,
    pub cancel_test: Arc<AtomicBool>,
}

impl Default for AppUiState {
    fn default() -> Self {
        Self {
            sort_mode: SortMode::Speed,
            has_fetched: false,
            is_loading: false,
            show_all_rows: false,
            cancel_test: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Clone)]
struct ActivitySlot {
    box_: gtk4::Box,
    ring: ProgressRing,
    label: gtk4::Label,
    stop_btn: Option<gtk4::Button>,
}

/// Broadcasts activity state (spinning or determinate progress) to every
/// view's header bar ring so whichever page the user is on always shows it.
#[derive(Clone, Default)]
pub struct ActivityHub {
    slots: Rc<RefCell<Vec<ActivitySlot>>>,
}

impl ActivityHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn attach_to_header(&self, header: &adw::HeaderBar, with_stop: bool) -> Option<gtk4::Button> {
        let box_ = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        box_.set_valign(gtk4::Align::Center);
        box_.set_margin_end(4);
        box_.set_visible(false);

        let ring = ProgressRing::new(20);
        box_.append(&ring.widget);

        let label = gtk4::Label::new(Some(""));
        label.add_css_class("caption");
        label.add_css_class("numeric");
        label.add_css_class("dim-label");
        box_.append(&label);

        let stop_btn = if with_stop {
            let btn = gtk4::Button::from_icon_name("process-stop-symbolic");
            btn.add_css_class("flat");
            btn.add_css_class("circular");
            btn.set_tooltip_text(Some(tr!("Stop Test")));
            set_accessible_name(&btn, tr!("Stop Test"));
            btn.set_visible(false);
            box_.append(&btn);
            Some(btn)
        } else {
            None
        };

        header.pack_end(&box_);
        self.slots.borrow_mut().push(ActivitySlot {
            box_,
            ring,
            label,
            stop_btn: stop_btn.clone(),
        });
        stop_btn
    }

    pub fn start_spinning(&self, msg: &str) {
        for s in self.slots.borrow().iter() {
            s.box_.set_visible(true);
            s.box_.set_tooltip_text(if msg.is_empty() { None } else { Some(msg) });
            s.label.set_text(msg);
            s.ring.set_spinning(true);
            if let Some(ref b) = s.stop_btn {
                b.set_visible(false);
            }
        }
    }

    pub fn set_progress(&self, fraction: f64, msg: &str, show_stop: bool) {
        for s in self.slots.borrow().iter() {
            s.box_.set_visible(true);
            s.box_.set_tooltip_text(if msg.is_empty() { None } else { Some(msg) });
            s.label.set_text(msg);
            s.ring.set_fraction(fraction);
            if let Some(ref b) = s.stop_btn {
                b.set_visible(show_stop);
            }
        }
    }

    pub fn set_stop_sensitive(&self, sensitive: bool) {
        for s in self.slots.borrow().iter() {
            if let Some(ref b) = s.stop_btn {
                b.set_sensitive(sensitive);
            }
        }
    }

    pub fn stop(&self) {
        for s in self.slots.borrow().iter() {
            s.box_.set_visible(false);
            s.box_.set_tooltip_text(None);
            s.label.set_text("");
            s.ring.set_spinning(false);
            s.ring.set_fraction(0.0);
            if let Some(ref b) = s.stop_btn {
                b.set_visible(false);
            }
        }
    }
}

pub struct LoadingWidgets {
    pub activity: ActivityHub,
    pub refresh: gtk4::Button,
    pub rank: gtk4::Button,
    pub sync: gtk4::Button,
    pub clean: gtk4::Button,
    pub backup: gtk4::Button,
    pub actions_menu: gtk4::MenuButton,
    pub http: gtk4::CheckButton,
    pub https: gtk4::CheckButton,
    pub ipv4: gtk4::CheckButton,
    pub ipv6: gtk4::CheckButton,
    pub status: gtk4::Switch,
    pub country_row: adw::ActionRow,
}

pub fn set_loading(
    w: &LoadingWidgets,
    msg: &str,
    loading: bool,
    has_mirrors: bool,
    cancellable: bool,
) {
    if loading {
        if cancellable {
            w.activity.set_progress(0.0, msg, true);
        } else {
            w.activity.start_spinning(msg);
        }
    } else {
        w.activity.stop();
    }
    w.refresh.set_sensitive(!loading);
    w.rank.set_sensitive(!loading && has_mirrors);
    w.sync.set_sensitive(!loading && has_mirrors);
    w.clean.set_sensitive(!loading);
    w.backup.set_sensitive(!loading);
    w.actions_menu.set_sensitive(!loading);
    w.http.set_sensitive(!loading);
    w.https.set_sensitive(!loading);
    w.ipv4.set_sensitive(!loading);
    w.ipv6.set_sensitive(!loading);
    w.status.set_sensitive(!loading);
    w.country_row.set_sensitive(!loading);
}

pub fn inform(win: &adw::ApplicationWindow, title: &str, body: &str) {
    let d = adw::AlertDialog::new(Some(title), Some(body));
    d.add_response("ok", tr!("OK"));
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.present(Some(win));
}

pub fn alert(win: &adw::ApplicationWindow, title: &str, body: &str) {
    let d = adw::AlertDialog::new(Some(title), Some(body));
    d.add_response("ok", tr!("OK"));
    d.present(Some(win));
}

pub fn toast(win: &adw::ApplicationWindow, msg: &str) {
    if let Some(overlay) = win.content().and_downcast::<adw::ToastOverlay>() {
        overlay.add_toast(adw::Toast::new(msg));
    }
}

pub fn set_accessible_name(widget: &impl IsA<gtk4::Accessible>, name: &str) {
    widget.update_property(&[gtk4::accessible::Property::Label(name)]);
}
