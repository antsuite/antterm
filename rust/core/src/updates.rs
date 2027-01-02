//! Consulta manual. Solo acepta un número de versión, nunca código ni URL remotos.
use std::process::Command;

fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if n.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(numbers)
}

fn compare(current: &str, body: &[u8]) -> Option<String> {
    let latest = std::str::from_utf8(body).ok()?.trim();
    Some(if version(latest)? > version(current)? {
        latest.to_owned()
    } else {
        String::new()
    })
}

/// Bloqueante. None indica un error, una cadena vacía indica que está al día.
pub fn check() -> Option<String> {
    let output = Command::new(option_env!("ANTTERM_CURL").unwrap_or("/usr/bin/curl"))
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--max-time",
            "10",
            "--max-filesize",
            "64",
            "https://antsuite.github.io/antterm/updates/preview.txt",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    compare(crate::VERSION, &output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_order_and_invalid_responses() {
        assert_eq!(compare("0.9.0", b"0.10.0\n").as_deref(), Some("0.10.0"));
        for v in ["0.10.0", "1.0.0"] {
            assert_eq!(compare(v, b"0.10.0").as_deref(), Some(""));
        }
        for body in [
            "",
            "0.4",
            "0.4.0.1",
            "1.2.03",
            "1.2.+3",
            "<html>",
            "1.0.0\nurl",
        ] {
            assert_eq!(compare("0.3.0", body.as_bytes()), None);
        }
    }
}
