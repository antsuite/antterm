use super::*;

impl TerminalView {
    // --- Portapapeles

    pub(super) fn paste_from(&self, c: &gdk::Clipboard) {
        let files = c.formats().contains_type(gdk::FileList::static_type());
        let v = self.downgrade();
        if files {
            c.read_value_async(gdk::FileList::static_type(), glib::Priority::DEFAULT, gio::Cancellable::NONE, move |r| {
                if let (Some(v), Some(l)) = (v.upgrade(), r.ok().and_then(|x| x.get::<gdk::FileList>().ok())) {
                    v.paste(&quote_files(&l))
                }
            })
        } else {
            c.read_text_async(gio::Cancellable::NONE, move |r| {
                if let (Some(v), Ok(Some(s))) = (v.upgrade(), r) {
                    v.paste(&s)
                }
            })
        }
    }
    pub fn paste(&self, s: &str) {
        if s.is_empty() || self.imp().exited.get() {
            return;
        }
        let (v, text) = (self.clone(), s.to_string());
        let go = move || {
            v.deselect();
            v.session().with(|t| t.scroll_to_bottom());
            v.session().paste(&text);
            v.queue_draw()
        };
        let risky = self.config().paste_protection && s.contains(['\n', '\r']) && !self.session().with(|t| t.modes().bracketed_paste);
        if !risky {
            return go();
        }
        let detail = format!("{}\n\n", t!("terminal.paste_text"));
        ui::confirm(self, t!("terminal.paste_title"), &(detail + &s.chars().take(300).collect::<String>()), t!("menu.paste"), go)
    }
}

pub(super) fn quote_files(l: &gdk::FileList) -> String {
    l.files().iter().filter_map(|f| f.path()).map(|p| quote(&p.to_string_lossy())).collect::<Vec<_>>().join(" ")
}
pub fn quote(p: &str) -> String {
    if p.chars().all(|c| c.is_alphanumeric() || "/._-+@%".contains(c)) { p.into() } else { format!("'{}'", p.replace('\'', "'\\''")) }
}
