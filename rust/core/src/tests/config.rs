//! Los archivos de configuración de ejemplo: uno por sistema e idioma.
use crate::config::{with_value, Config};

/// En cada sistema, el inglés y el español.
fn examples() -> Vec<[(String, String); 2]> {
    let Ok(root) = std::env::var("ANT_ROOT") else { return Vec::new() };
    let read = |p: String| (std::fs::read_to_string(format!("{root}/{p}")).unwrap_or_else(|e| panic!("{p}: {e}")), p);
    ["Resources", "rust/linux/data"]
        .map(|d| ["config.example", "config.es.example"].map(|f| read(format!("{d}/{f}"))).map(|(text, path)| (path, text)))
        .into()
}
/// `# clave = valor` sin la almohadilla.
fn option(line: &str) -> Option<&str> {
    let l = line.strip_prefix("# ")?;
    l.split_once(" = ").filter(|(k, _)| k.chars().all(|c| c.is_ascii_lowercase() || c == '-')).map(|_| l)
}
#[test]
fn config_examples_match() {
    for [(path, en), (_, es)] in examples() {
        assert_eq!(en.lines().count(), es.lines().count(), "{path}");
        for (n, (a, b)) in en.lines().zip(es.lines()).enumerate() {
            assert!(option(a) == option(b) && a.is_empty() == b.is_empty(), "{path}:{}: «{a}» y «{b}»", n + 1)
        }
    }
    // Los dos sistemas tienen las mismas opciones, salvo la tecla ⌥ de Mac.
    let keys = |t: &str| -> Vec<String> { t.lines().filter_map(option).map(|l| l.split(" = ").next().unwrap().into()).collect() };
    if let [mac, linux] = &examples()[..] {
        let mut mac = keys(&mac[0].1);
        mac.retain(|k| k != "macos-option-as-alt");
        assert_eq!(mac, keys(&linux[0].1))
    }
}
#[test]
fn config_examples_are_valid() {
    for (path, text) in examples().into_iter().flatten() {
        let all: Vec<_> = text.lines().filter_map(option).collect();
        assert!(all.len() > 35, "{path}: solo {}", all.len());
        assert_eq!(Config::parse(&all.join("\n")).errors, Vec::<String>::new(), "{path}");
        assert!(Config::parse(&text).errors.is_empty(), "{path}")
    }
}
/// Al guardar una opción, queda debajo de su ejemplo y no de una frase que se le parezca.
#[test]
fn config_examples_take_values() {
    for (path, text) in examples().into_iter().flatten() {
        for key in text.lines().filter_map(option).map(|l| l.split(" = ").next().unwrap()).filter(|k| *k != "keybind") {
            let new = with_value(&text, key, "prueba");
            let at = new.lines().position(|l| l == format!("{key} = prueba")).unwrap();
            assert!(option(new.lines().nth(at - 1).unwrap()).is_some_and(|l| l.starts_with(&format!("{key} = "))), "{path}: {key}")
        }
    }
}
#[test]
fn config_example_is_english() {
    for [(path, en), (_, es)] in examples() {
        assert!(!en.contains(|c| "áéíóúñ¿¡«»".contains(c)), "{path}");
        // Una frase igual en los dos idiomas está sin traducir; las que solo enumeran valores empiezan por la clave.
        for (a, b) in en.lines().zip(es.lines()).filter(|(a, _)| a.starts_with('#') && option(a).is_none()) {
            let list = a.split_once(':').is_some_and(|(_, v)| v.split(", ").all(|w| !w.trim().contains(' ')));
            assert!(a != b || list, "{path}: {a}")
        }
    }
}
#[test]
fn config_examples_are_complete() {
    let source = include_str!("../config.rs");
    let set = &source[source.find("fn set(").unwrap()..];
    let keys: Vec<_> = set.lines().filter_map(|l| l.strip_prefix("            \"")?.split_once("\" => ")).map(|(k, _)| k).collect();
    assert!(keys.len() > 35, "{keys:?}");
    for (path, text) in examples().into_iter().flatten() {
        let missing: Vec<_> = keys.iter().filter(|k| !text.lines().filter_map(option).any(|l| l.starts_with(&format!("{k} = ")))).collect();
        let expected: &[&&str] = if path.starts_with("Resources") { &[] } else { &[&"macos-option-as-alt"] };
        assert_eq!(missing, expected, "{path}")
    }
}
