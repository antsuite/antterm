//! El popover pertenece al panel que invocó la paleta, igual que su menú contextual.
use crate::{ui, App};
use antterm_core::{palette::commands, t};
use gtk::{gdk, glib, prelude::*};
use std::rc::Rc;

pub fn show(app: &Rc<App>) {
    let Some(window) = app.current() else { return };
    if let Some(entry) = window.palette.upgrade().filter(|e| e.is_mapped()) {
        entry.grab_focus();
        return;
    }
    let Some(tab) = window.current() else { return };
    let view = tab.active();
    let pop = gtk::Popover::builder().has_arrow(false).position(gtk::PositionType::Bottom).build();
    pop.set_parent(&view);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(view.width() / 2, 8, 1, 1)));
    let entry = gtk::SearchEntry::builder().placeholder_text(t!("palette.search")).build();
    entry.update_property(&[gtk::accessible::Property::Label(t!("palette.search"))]);
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Browse).activate_on_single_click(true).build();
    list.update_property(&[gtk::accessible::Property::Label(t!("palette.title"))]);
    let empty = gtk::Label::new(Some(t!("palette.empty")));
    empty.add_css_class("dim-label");
    list.set_placeholder(Some(&empty));
    let scroll = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never)
        .width_request(480).height_request(300).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.append(&entry);
    body.append(&scroll);
    let help = gtk::Label::new(Some(t!("palette.help")));
    help.add_css_class("dim-label");
    body.append(&help);
    pop.set_child(Some(&body));

    let config = app.config();
    let pinned = tab.pinned.get();
    let grouped = tab.group.borrow().is_some();
    let can_reopen = !app.remaining().is_empty();
    let refresh = glib::clone!(#[weak] list, move |entry: &gtk::SearchEntry| {
        list.remove_all();
        for (id, title) in commands(&entry.text(), pinned) {
            match id {
                "reopen_session" if !can_reopen => continue,
                "new_tab_group" if config.tab_groups != "manual" => continue,
                "ungroup_tab" if !grouped || config.tab_groups != "manual" => continue,
                _ => {}
            }
            let line = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(12)
                .margin_start(8).margin_end(8).margin_top(5).margin_bottom(5).build();
            line.append(&gtk::Label::builder().label(title).hexpand(true).xalign(0.0).build());
            if let Some(key) = ui::shortcut_label(&config, id) {
                line.append(&gtk::ShortcutLabel::new(&key))
            }
            let row = gtk::ListBoxRow::builder().child(&line).build();
            row.set_widget_name(id);
            list.append(&row);
        }
        list.select_row(list.row_at_index(0).as_ref());
        if let Some(a) = list.adjustment() { a.set_value(0.0) }
    });
    refresh(&entry);
    entry.connect_changed(refresh);
    list.connect_row_activated(glib::clone!(#[weak] pop, #[weak] app, move |_, row| {
        let action = row.widget_name();
        pop.popdown();
        app.perform(&action)
    }));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(#[weak] list, #[weak] pop, #[upgrade_or] glib::Propagation::Proceed,
        move |_, key, _, _| {
            match key {
                gdk::Key::Escape => pop.popdown(),
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    if let Some(row) = list.selected_row() { row.emit_activate() }
                }
                gdk::Key::Down | gdk::Key::Up => {
                    let delta = if key == gdk::Key::Down { 1 } else { -1 };
                    let index = list.selected_row().map_or(0, |r| r.index() + delta);
                    if let Some(row) = list.row_at_index(index.max(0)) {
                        list.select_row(Some(&row));
                        if let (Some(p), Some(a)) = (row.compute_bounds(&list), list.adjustment()) {
                            a.clamp_page(p.y() as f64, (p.y() + p.height()) as f64);
                        }
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    pop.add_controller(keys);
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    window.palette.set(Some(&entry));
    pop.popup();
    entry.grab_focus();
}
