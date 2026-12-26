//! El contenido de un terminal como texto con sus códigos de color, y al revés. Es lo que guarda el histórico.
use crate::cell::{Cell, Line, SPACER, SPACER_HEAD, WIDE_HEAD};
use crate::cards::CardState;
use crate::parser::sgr;
use crate::terminal::{ColorScheme, Terminal};

/// Lo que se guarda de cada panel, como mucho.
pub const MAX_LINES: usize = 10_000;
pub const MAX_BYTES: usize = 4 << 20;

/// Un trozo con el mismo aspecto, para la vista previa. Los colores son RGB; el fondo, solo si no es el del tema.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    pub fg: u32,
    pub bg: Option<u32>,
    pub flags: u16,
}

/// Lo único que se acepta de un archivo guardado; el resto se descarta.
#[derive(Debug, PartialEq)]
enum Piece<'a> {
    Text(&'a str),
    Line,
    /// Secuencia SGR entera.
    Style(&'a str),
    /// OSC 8 sin su final; vacío lo que sigue al último `;` cierra el enlace.
    Link(&'a str),
}
struct Pieces<'a>(&'a str);
impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;
    fn next(&mut self) -> Option<Piece<'a>> {
        loop {
            let s = self.0;
            let c = s.chars().next()?;
            if !c.is_control() {
                let n = s.find(|c: char| c.is_control()).unwrap_or(s.len());
                self.0 = &s[n..];
                return Some(Piece::Text(&s[..n]));
            }
            if c != '\x1b' {
                self.0 = &s[c.len_utf8()..];
                if c == '\n' {
                    return Some(Piece::Line);
                }
                continue;
            }
            if let Some(body) = s.strip_prefix("\x1b[") {
                // Hasta el byte final; si falta, no queda nada que leer con seguridad en esta secuencia.
                let n = body.find(|c: char| !('\x20'..='\x3f').contains(&c)).unwrap_or(body.len());
                let is_final = body[n..].starts_with(|c: char| ('\x40'..='\x7e').contains(&c));
                self.0 = &body[n + is_final as usize..];
                if body[n..].starts_with('m') && body[..n].bytes().all(|b| b.is_ascii_digit() || b == b';' || b == b':') {
                    return Some(Piece::Style(&s[..n + 3]));
                }
                continue;
            }
            if s.len() > 1 && s[1..].starts_with([']', 'P', '_', '^', 'X']) {
                let n = s[2..].find(|c: char| c.is_control()).map_or(s.len(), |n| n + 2);
                self.0 = s[n..].strip_prefix("\x1b\\").or_else(|| s[n..].strip_prefix('\x07')).unwrap_or(&s[n..]);
                if s.starts_with("\x1b]8;") {
                    return Some(Piece::Link(&s[..n]));
                }
                continue;
            }
            // ESC, sus intermedios y el carácter final, si no es otro control.
            let mut rest = s[1..].trim_start_matches(|c| ('\x20'..='\x2f').contains(&c)).chars();
            self.0 = if rest.next().is_some_and(|c| !c.is_control()) { rest.as_str() } else { &s[1..] }
        }
    }
}

/// Sin códigos: para buscar.
pub fn plain(saved: &str) -> String {
    let mut out = String::with_capacity(saved.len());
    for p in Pieces(saved) {
        match p {
            Piece::Text(t) => out.push_str(t),
            Piece::Line => out.push('\n'),
            _ => {}
        }
    }
    out
}

/// Las últimas líneas, con sus colores. Cada línea guardada lleva los suyos completos.
pub fn runs(saved: &str, colors: &ColorScheme, last_lines: usize) -> Vec<Run> {
    let end = saved.strip_suffix("\r\n").unwrap_or(saved);
    let from = end.rmatch_indices('\n').nth(last_lines.max(1) - 1).map_or(0, |(i, _)| i + 1);
    // Solo se usa su pincel: así los códigos se leen como en el terminal.
    let mut pen = Terminal::new(1, 1, 0);
    let mut out: Vec<Run> = Vec::new();
    for p in Pieces(&end[from..]) {
        let text = match p {
            Piece::Text(t) => t,
            Piece::Line => "\n",
            Piece::Style(s) => {
                pen.feed(s.as_bytes());
                continue;
            }
            Piece::Link(_) => continue,
        };
        let c = &pen.pen;
        let color = |c: u32| match c >> 24 {
            0 => None,
            1 => Some(colors.palette[(c & 0xFF) as usize]),
            _ => Some(c & 0xFF_FFFF),
        };
        let (mut fg, mut bg) = (color(c.fg).unwrap_or(colors.foreground), color(c.bg));
        if c.has(crate::cell::INVERSE) {
            (fg, bg) = (bg.unwrap_or(colors.background), Some(fg))
        }
        match out.last_mut().filter(|r| (r.fg, r.bg, r.flags) == (fg, bg, c.flags)) {
            Some(r) => r.text.push_str(text),
            None => out.push(Run { text: text.into(), fg, bg, flags: c.flags }),
        }
    }
    out
}

impl Terminal {
    /// Sube con cada cambio del contenido.
    pub fn changes(&self) -> u64 {
        self.changes
    }
    /// El último comando ejecutado, si hay tarjetas.
    pub fn last_command(&self) -> Option<&str> {
        self.cards.list.iter().rev().filter(|c| matches!(c.state, CardState::Running | CardState::Done)).find_map(|c| c.command.as_deref())
    }

    /// Historial y pantalla principal: las líneas más recientes que quepan, enteras. Lo que se borró del terminal no está.
    pub fn snapshot(&self, max_lines: usize, max_bytes: usize) -> String {
        let screen = if self.is_alt { &self.other_lines } else { &self.lines };
        let hist = self.history.len();
        let row = |i: usize| if i < hist { self.history.get(i) } else { &screen[i - hist] };
        let mut end = hist + screen.len();
        // Un prompt en el que aún no se ha escrito nada no dice nada: al volver habrá otro.
        if let Some(c) = self.cards.list.back().filter(|c| c.state == CardState::Writing) {
            let at = |line: usize| line.saturating_sub(self.history.dropped).min(end);
            let empty = c.input.is_some_and(|p| {
                let typed = |i: usize| row(i).cells.iter().skip(if i == at(p.line) { p.col } else { 0 }).any(|c| c.cp != 0 && c.cp != 32);
                !(at(p.line)..end).any(typed)
            });
            if empty {
                end = at(c.prompt)
            }
        }
        while end > 0 && row(end - 1).content_count() == 0 {
            end -= 1
        }
        let (mut out, mut size): (Vec<String>, usize) = (Vec::new(), 0);
        while end > 0 && out.len() < max_lines {
            let mut first = end - 1;
            while first > 0 && row(first - 1).wrapped {
                first -= 1
            }
            let mut s = String::new();
            self.write_line(&mut s, (first..end).map(row));
            size += s.len();
            if size > max_bytes {
                break;
            }
            out.push(s);
            end = first
        }
        out.reverse();
        out.concat()
    }
    /// Una línea lógica. Empieza y acaba sin estilo.
    fn write_line<'a>(&self, out: &mut String, rows: impl Iterator<Item = &'a Line>) {
        let mut pen = Cell::default();
        for l in rows {
            let n = if l.wrapped { l.cells.len() } else { l.content_count() };
            for c in l.cells[..n].iter().filter(|c| !c.has(SPACER | SPACER_HEAD)) {
                let flags = c.flags & !(WIDE_HEAD | crate::cell::EOL_MARK);
                if (c.fg, c.bg, c.ul, flags) != (pen.fg, pen.bg, pen.ul, pen.flags) {
                    let next = Cell { cp: 0, flags, ..*c };
                    out.push_str("\x1b[");
                    out.push_str(&sgr(&next));
                    out.push('m');
                    pen = Cell { link: pen.link, ..next }
                }
                if c.link != pen.link {
                    out.push_str("\x1b]8;;");
                    out.push_str(self.link(c.link).unwrap_or(""));
                    out.push_str("\x1b\\");
                    pen.link = c.link
                }
                c.push_text(out)
            }
        }
        if pen.link != 0 {
            out.push_str("\x1b]8;;\x1b\\")
        }
        if pen != Cell::default() && (pen.fg, pen.bg, pen.ul, pen.flags) != (0, 0, 0, 0) {
            out.push_str("\x1b[0m")
        }
        out.push_str("\r\n")
    }

    /// Escribe lo guardado y, debajo, una nota tenue. Se llama antes de arrancar el shell. Solo pasan texto, colores y
    /// enlaces: un archivo manipulado no puede copiar, responder ni cambiar modos.
    pub fn restore(&mut self, saved: &str, note: &str) {
        for p in Pieces(saved) {
            match p {
                Piece::Text(t) | Piece::Style(t) => self.feed(t.as_bytes()),
                Piece::Line => self.feed(b"\r\n"),
                Piece::Link(t) => {
                    self.feed(t.as_bytes());
                    self.feed(b"\x1b\\")
                }
            }
        }
        self.feed(b"\x1b]8;;\x1b\\\x1b[0m");
        if self.cur.x > 0 {
            self.feed(b"\r\n")
        }
        let note: String = note.chars().filter(|c| !c.is_control()).collect();
        if !note.is_empty() {
            self.feed(format!("\x1b[2m── {note} ──\x1b[0m\r\n").as_bytes())
        }
    }
}
