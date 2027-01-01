//! Datos deterministas. La salida TSV se procesa en Tools/bench.py.
use antterm_core::{Metrics, Terminal};
use std::{hint::black_box, time::Instant};

fn measure(name: &str, batch: usize, mut sample: impl FnMut() -> u128) {
    sample(); // calentamiento
    print!("{name}\t{batch}");
    for _ in 0..9 {
        print!("\t{}", sample());
    }
    println!();
}

fn feed(name: &str, input: String) {
    measure(name, 1, || {
        let mut t = Terminal::new(100, 30, 10_000);
        let start = Instant::now();
        for chunk in input.as_bytes().chunks(65536) {
            t.feed(chunk);
        }
        black_box(&t);
        let ns = start.elapsed().as_nanos();
        assert!(t.total_lines() >= 10_000);
        ns
    });
}

fn history(lines: usize) -> Terminal {
    let mut t = Terminal::new(100, 30, lines);
    for i in 0..lines {
        let level = if i % 100 == 0 { "ERROR" } else { "INFO" };
        t.feed(format!("{level} {i:06} {}\r\n", "abcdefgh".repeat(9)).as_bytes());
    }
    assert_eq!(t.total_lines(), lines + 1);
    t
}

fn main() {
    feed(
        "ascii_400k",
        (0..400_000)
            .map(|i| format!("linea {i} con texto normal de relleno para la prueba\r\n"))
            .collect(),
    );
    feed(
        "ansi_unicode_200k",
        (0..200_000)
            .map(|i| {
                format!(
                    "\x1b[3{}m{i}\x1b[0m \x1b[1;38;2;9;8;7mcolor\x1b[m ñandú 日本\r\n",
                    i % 8
                )
            })
            .collect(),
    );

    for lines in [10_000, 100_000] {
        let t = history(lines);
        measure(&format!("search_{lines}"), 1, || {
            let start = Instant::now();
            let matches = black_box(t.search("ERROR"));
            let ns = start.elapsed().as_nanos();
            assert_eq!(matches.len(), lines / 100);
            ns
        });
    }
    measure("reflow_100_to_60_10k", 1, || {
        let mut t = history(10_000);
        let start = Instant::now();
        t.resize(60, 30);
        black_box(&t);
        let ns = start.elapsed().as_nanos();
        assert!(t.total_lines() > 10_001);
        ns
    });

    let mut t = Terminal::new(100, 60, 10_000);
    t.enable_cards("bench".into());
    t.set_cards_visible(true);
    t.set_metrics(Metrics {
        cell: 10,
        header: 14,
        gap: 6,
    });
    for _ in 0..10 {
        t.feed(b"\x1b]133;A;k=bench\x1b\\$ \x1b]133;B;k=bench\x1b\\cmd\r\n\x1b]133;C;k=bench;cmd=cmd\x1b\\output\r\n\x1b]133;D;k=bench;e=0\x1b\\");
    }
    assert_eq!(t.cards().count(), 10);
    const BATCH: usize = 1000;
    measure("layout_10_cards", BATCH, || {
        let start = Instant::now();
        for _ in 0..BATCH {
            black_box(t.layout());
        }
        start.elapsed().as_nanos()
    });
}
