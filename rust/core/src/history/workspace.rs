//! Plantillas independientes del histórico. En disco solo se escriben los datos de disposición.
use super::{Entry, Panes, SavedPane, TabColor};
use crate::{
    t,
    tabs::{escape, field, replace},
};
use std::{fmt::Write, fs::File, io::Read, path::Path};

pub struct Window {
    pub selected: usize,
    pub tabs: Vec<Tab>,
}
pub struct Tab {
    pub active: usize,
    pub entry: Entry,
}

const HEADER: &str = "antTerm-workspace 1\n";
const LIMIT: usize = 2 * 1024 * 1024;

fn encode(windows: &[Window]) -> String {
    let mut s = HEADER.to_owned();
    let opt = |v: &Option<String>| v.as_deref().map(escape).unwrap_or_default();
    for w in windows {
        writeln!(s, "window\t{}", w.selected).unwrap();
        for Tab { active, entry: e } in &w.tabs {
            write!(
                s,
                "tab\t{active}\t{}\t{}\t{}\t{}\t",
                opt(&e.name),
                e.color.map_or("", |c| c.id()),
                e.pinned,
                opt(&e.tab_group)
            )
            .unwrap();
            e.layout.write(&mut s);
            for p in &e.panes {
                write!(s, "\t{}", opt(&p.directory)).unwrap();
            }
            s.push('\n');
        }
    }
    s + "end\n"
}

fn decode(s: &str) -> Option<Vec<Window>> {
    if s.len() > LIMIT || s.contains('\0') {
        return None;
    }
    let mut windows = Vec::new();
    let mut count = 0;
    for line in s.strip_prefix(HEADER)?.strip_suffix("end\n")?.lines() {
        let mut f = line.split('\t');
        match f.next()? {
            "window" if windows.len() < 32 => {
                windows.push(Window {
                    selected: f.next()?.parse().ok()?,
                    tabs: vec![],
                });
                if f.next().is_some() {
                    return None;
                }
            }
            "tab" => {
                let w = windows.last_mut()?;
                let active = f.next()?.parse().ok()?;
                let name = field(f.next()?);
                let color = match f.next()? {
                    "" => None,
                    c => Some(TabColor::parse(c)?),
                };
                let pinned = f.next()?.parse().ok()?;
                let tab_group = field(f.next()?);
                let mut words = f.next()?.split_whitespace();
                let layout = Panes::read(&mut words, 0)?;
                let panes: Vec<_> = f
                    .map(|d| SavedPane {
                        directory: field(d),
                        command: None,
                    })
                    .collect();
                count += panes.len();
                if count > 256
                    || active >= panes.len()
                    || words.next().is_some()
                    || !layout.covers(panes.len())
                {
                    return None;
                }
                let entry = Entry {
                    name,
                    color,
                    pinned,
                    tab_group,
                    layout,
                    panes,
                    id: String::new(),
                    title: String::new(),
                    updated: 0,
                    closed: None,
                    group: String::new(),
                    order: 0,
                    by_app: false,
                };
                w.tabs.push(Tab { active, entry });
            }
            _ => return None,
        }
    }
    (!windows.is_empty() && windows.iter().all(|w| w.selected < w.tabs.len())).then_some(windows)
}

pub fn save(path: &Path, windows: &[Window]) -> Result<(), String> {
    let s = encode(windows);
    decode(&s).ok_or_else(|| t!("workspace.invalid").to_string())?;
    replace(path, s.as_bytes(), 0o600)
}

pub fn load(path: &Path) -> Result<Vec<Window>, String> {
    let mut s = String::new();
    File::open(path)
        .and_then(|f| f.take(LIMIT as u64 + 1).read_to_string(&mut s))
        .map_err(|e| e.to_string())?;
    decode(&s).ok_or_else(|| t!("workspace.invalid").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "antTerm-workspace 1\nwindow\t1\ntab\t0\ta\\tb\t\tfalse\t\t0 \t\ntab\t1\t🚀\tblue\ttrue\tg\th0.3 1 v0.6 0 2 \t/tmp\t/a b\t/c\nwindow\t0\ntab\t0\tx\t\tfalse\t\t0 \t/tmp\nend\n";
    #[test]
    fn round_trip() {
        let mut ws = decode(SAMPLE).unwrap();
        let e = &mut ws[0].tabs[1].entry;
        e.title = "secret".into();
        e.panes[0].command = Some("secret".into());
        assert_eq!(encode(&ws), SAMPLE);
    }
    #[test]
    fn rejects_invalid_workspaces() {
        for (from, to) in [
            ("end\n", ""),
            ("workspace 1", "workspace 2"),
            ("window\t1", "window\t2"),
            ("tab\t1", "tab\t3"),
            ("h0.3", "hNaN"),
            ("0 2 ", "0 1 "),
        ] {
            assert!(decode(&SAMPLE.replace(from, to)).is_none());
        }
    }
}
