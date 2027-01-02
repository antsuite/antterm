//! Consulta manual o automática. Solo acepta un número de versión, nunca código ni URL remotos.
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
pub fn check(automatic: bool) -> Option<String> {
    if automatic {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs();
        let path = crate::tabs::state_path().with_file_name("update-check");
        if !reserve(&path, now) {
            return None;
        }
    }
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

// Serializa las consultas de procesos que arrancan a la vez. El bloqueo
// se libera al cerrar el descriptor, incluso si el proceso se interrumpe.
fn reserve(path: &std::path::Path, now: u64) -> bool {
    use std::io::{Read, Seek, Write};
    use std::os::unix::fs::OpenOptionsExt;
    let Some(parent) = path.parent() else {
        return false;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    let Ok(mut f) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    else {
        return false;
    };
    if f.try_lock().is_err() {
        return false;
    }
    let mut s = String::new();
    if (&mut f).take(32).read_to_string(&mut s).is_err() {
        return false;
    }
    if let Ok(last) = s.trim().parse::<u64>() {
        if last <= now && now - last < 86400 {
            return false;
        }
    }
    f.rewind()
        .and_then(|_| f.set_len(0))
        .and_then(|_| write!(f, "{now}"))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_check_is_optional_and_persistent() {
        assert!(!crate::Config::default().update_check);
        assert!(crate::Config::parse("update-check = true").update_check);
        let path = std::env::temp_dir().join(format!("antterm-check-{}", std::process::id()));
        assert!(reserve(&path, 100));
        assert!(!reserve(&path, 86499));
        assert!(reserve(&path, 86500));
        assert!(reserve(&path, 50));
        std::fs::remove_file(path).unwrap();
    }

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
