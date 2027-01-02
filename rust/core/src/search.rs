//! Búsqueda por celdas visibles, sin copiar el historial ni materializar líneas lógicas.
use crate::cell::{widths, SPACER, SPACER_HEAD};
use crate::{GridPoint, SearchMatch, Terminal};
use std::collections::VecDeque;

fn lower(c: char) -> char {
    if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

fn pattern(query: &str) -> Vec<char> {
    let widths = widths();
    query
        .chars()
        .filter(|c| widths[*c as usize] > 0)
        .map(lower)
        .collect()
}

// Prefijos de Knuth-Morris-Pratt. Al fallar una comparación se conservan las
// posiciones del sufijo válido, incluso si atraviesa un salto automático.
fn prefixes(q: &[char]) -> Vec<usize> {
    let mut table = vec![0; q.len()];
    let mut n = 0;
    for i in 1..q.len() {
        while n > 0 && q[n] != q[i] {
            n = table[n - 1]
        }
        if q[n] == q[i] {
            n += 1
        }
        table[i] = n;
    }
    table
}

pub(crate) struct Cache {
    changes: u64,
    cards: bool,
    query: String,
    needle: Vec<char>,
    matches: Vec<SearchMatch>,
    index: usize,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchStatus {
    pub count: usize,
    /// Desde el final: la más reciente es 1, sin coincidencias es 0.
    pub number: usize,
    pub current: Option<SearchMatch>,
}

impl Terminal {
    pub fn search(&self, query: &str) -> Vec<SearchMatch> {
        self.scan(&pattern(query), None)
    }

    fn scan(&self, q: &[char], candidates: Option<&[SearchMatch]>) -> Vec<SearchMatch> {
        let mut out = Vec::new();
        let Some(&first) = q.first() else { return out };
        let table = prefixes(q);
        let mut pending = VecDeque::new();
        let cards = self.cards_active();
        let start = self.first_abs();
        let end = start + self.total_lines();
        let mut y = start;
        let mut candidate = 0;
        while y < end {
            // Una consulta más larga solo puede coincidir en líneas lógicas
            // donde apareció el prefijo. Hay que incluir los solapamientos.
            if let Some(old) = candidates {
                while candidate < old.len() && old[candidate].start.line < y {
                    candidate += 1
                }
                let Some(m) = old.get(candidate) else { break };
                y = m.start.line;
                while y > start && self.line(y - 1).is_some_and(|l| l.wrapped) {
                    y -= 1
                }
            }
            loop {
                let Some(line) = self.line(y) else { return out };
                let (a, b) = if cards {
                    self.visible_columns(y).unwrap_or_default()
                } else {
                    (0, line.cells.len())
                };
                // El historial recorta los blancos finales. Las tarjetas expresan
                // sus límites en columnas de pantalla, incluso en esas filas cortas.
                let cells = line
                    .cells
                    .get(a..b.min(line.cells.len()))
                    .unwrap_or_default();
                for (i, cell) in cells.iter().enumerate() {
                    if pending.is_empty() && cell.cp < 128 {
                        let c = if cell.cp == 0 { b' ' } else { cell.cp as u8 };
                        if c.to_ascii_lowercase() as char != first {
                            continue;
                        }
                    }
                    if cell.has(SPACER | SPACER_HEAD) {
                        continue;
                    }
                    let c = lower(cell.first_char());
                    while !pending.is_empty() && q[pending.len()] != c {
                        let drop = pending.len() - table[pending.len() - 1];
                        pending.drain(..drop);
                    }
                    if q[pending.len()] == c {
                        let point = GridPoint::new(y, a + i);
                        pending.push_back(point);
                        if pending.len() == q.len() {
                            out.push(SearchMatch {
                                start: pending[0],
                                end: point,
                            });
                            pending.clear();
                        }
                    }
                }
                y += 1;
                if !line.wrapped || y >= end {
                    break;
                }
            }
            pending.clear();
        }
        out
    }

    /// Una caché por panel. Se descarta al cerrar el buscador o al redistribuir filas.
    /// Dirección negativa: más antigua. Cero actualiza sin desplazar la selección.
    pub fn find_match(&mut self, query: &str, direction: i32) -> SearchStatus {
        if query.is_empty() {
            self.search_cache = None;
            return SearchStatus::default();
        }
        let valid = self
            .search_cache
            .as_ref()
            .filter(|c| c.changes == self.changes && c.cards == self.cards_active());
        let same_query = self.search_cache.as_ref().is_some_and(|c| c.query == query);
        let mut advance = same_query;
        if valid.is_none() || !same_query {
            let needle = pattern(query);
            let prefix = valid.filter(|c| {
                !c.needle.is_empty()
                    && needle.starts_with(&c.needle)
                    && c.matches.len() < self.total_lines() / 2
            });
            let matches = self.scan(&needle, prefix.map(|c| c.matches.as_slice()));
            let old = self
                .search_cache
                .as_ref()
                .filter(|_| same_query)
                .and_then(|c| c.matches.get(c.index));
            let found = old.and_then(|m| matches.binary_search_by_key(&m.start, |x| x.start).ok());
            advance = found.is_some();
            self.search_cache = Some(Cache {
                changes: self.changes,
                cards: self.cards_active(),
                query: query.into(),
                needle,
                index: found.unwrap_or_else(|| matches.len().saturating_sub(1)),
                matches,
            });
        }
        let cache = self.search_cache.as_mut().unwrap();
        let count = cache.matches.len();
        if advance && count > 0 && direction != 0 {
            cache.index = (cache.index as isize + direction.signum() as isize)
                .rem_euclid(count as isize) as usize;
        }
        SearchStatus {
            count,
            number: count - cache.index,
            current: cache.matches.get(cache.index).copied(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Comparación independiente sobre líneas ya materializadas, como en la selección.
    fn reference(t: &Terminal, query: &str) -> Vec<SearchMatch> {
        let mut out = Vec::new();
        let needle = pattern(query);
        if needle.is_empty() {
            return out;
        }
        let mut line = t.first_abs();
        while let Some((mut chars, _, last)) = t.logical_line(line) {
            chars.retain(|(_, p)| {
                t.visible_columns(p.line)
                    .is_some_and(|(a, b)| (a..b).contains(&p.col))
            });
            let mut i = 0;
            while i + needle.len() <= chars.len() {
                if chars[i..i + needle.len()]
                    .iter()
                    .map(|x| lower(x.0))
                    .eq(needle.iter().copied())
                {
                    out.push(SearchMatch {
                        start: chars[i].1,
                        end: chars[i + needle.len() - 1].1,
                    });
                    i += needle.len();
                } else {
                    i += 1
                }
            }
            line = last + 1;
        }
        out
    }

    #[test]
    fn cells_and_wraps() {
        for cols in 2..16 {
            let mut t = Terminal::new(cols, 5, 100);
            t.feed("aaababaabab\r\nAÑO año A\u{301}b 日本語👩‍💻x\r\nKİ abaaa\r\n  abc".as_bytes());
            for q in [
                "a",
                "aa",
                "aab",
                "ab",
                "aba",
                "abab",
                "año",
                "a\u{301}b",
                "b ",
                " 日本",
                "語👩",
                "👩x",
                "ki",
                "  ",
                "\u{301}",
                "abc",
            ] {
                let expected = reference(&t, q);
                assert_eq!(t.search(q), expected, "{cols} {q}");
                assert_eq!(t.find_match(q, 0).current, expected.last().copied());
                assert_eq!(t.search_cache.as_ref().unwrap().matches, expected);
            }
        }
    }

    #[test]
    fn navigation_and_invalidation() {
        let mut t = Terminal::new(10, 5, 10);
        t.feed(b"aaab\r\naab");
        t.find_match("aa", 0);
        // El prefijo de la primera coincidencia se solapa con la anterior.
        assert_eq!(t.find_match("aab", 0).count, 2);
        let ptr = t.search_cache.as_ref().unwrap().matches.as_ptr();
        assert_eq!(t.find_match("aab", -1).number, 2);
        assert_eq!(t.find_match("aab", -1).number, 1);
        assert_eq!(t.find_match("aab", 1).number, 2);
        assert_eq!(t.search_cache.as_ref().unwrap().matches.as_ptr(), ptr);
        t.feed(b"\r\naab");
        assert_eq!(t.find_match("aab", 0).number, 3);
        t.resize(3, 5);
        assert_eq!(
            t.find_match("aab", 0).current,
            t.search("aab").last().copied()
        );
        t.feed(b"\x1b[?1049h");
        assert_eq!(t.find_match("aab", 0).count, 0);
        t.feed(b"\x1b[?1049l");
        assert_eq!(t.find_match("aab", 0).count, 3);
        t.full_reset();
        assert_eq!(t.find_match("aab", 0).count, 0);
        t.find_match("", 0);
        assert!(t.search_cache.is_none());
    }

    #[test]
    fn long_logical_line_once() {
        let mut t = Terminal::new(2, 5, 3000);
        t.feed(&vec![b'a'; 4500]);
        assert_eq!(t.search("aaa").len(), 1500);
    }
}
