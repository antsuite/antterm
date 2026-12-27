use crate::config::{language_in, Config};
use crate::lang::{choose, from_environment, Lang};
use crate::session::child_environment;
use Lang::{En, Es};

fn list(s: &[&str]) -> Vec<String> {
    s.iter().map(|s| s.to_string()).collect()
}

#[test]
fn parses_language_tags() {
    for (tag, l) in [
        ("es", Some(Es)), ("es_CO.UTF-8", Some(Es)), ("es-419", Some(Es)), ("ES", Some(Es)), ("es@euro", Some(Es)), ("en-GB", Some(En)),
        ("fr", None), ("C", None), ("est", None), ("", None),
    ] {
        assert_eq!(Lang::parse(tag), l, "{tag}")
    }
}
#[test]
fn chooses_a_language() {
    assert_eq!(choose(Some("en"), Some(Es), &list(&["es"])), En);
    assert_eq!(choose(Some("xx"), Some(Es), &list(&["en"])), Es);
    assert_eq!(choose(Some(""), None, &list(&["es"])), Es);
    assert_eq!(choose(None, None, &list(&["fr", "es-CO", "en"])), Es);
    assert_eq!(choose(None, None, &list(&["fr"])), En);
    assert_eq!(choose(None, None, &[]), En);
}
#[test]
fn reads_the_language_of_the_environment() {
    let from = |vars: &[(&str, &str)]| from_environment(|k| vars.iter().find(|v| v.0 == k).map(|v| v.1.to_string()));
    assert_eq!(from(&[("LC_ALL", "es_ES.UTF-8"), ("LC_MESSAGES", "fr"), ("LANG", "en")]), ["es_ES.UTF-8"]);
    assert_eq!(from(&[("LC_ALL", ""), ("LC_MESSAGES", "fr"), ("LANG", "en")]), ["fr"]);
    assert_eq!(from(&[("LANG", "en")]), ["en"]);
    assert_eq!(from(&[("LANGUAGE", "fr:es"), ("LANG", "en_US.UTF-8")]), ["fr", "es", "en_US.UTF-8"]);
    for c in ["C", "POSIX", "C.UTF-8"] {
        assert!(from(&[("LANGUAGE", "fr:es"), ("LANG", c)]).is_empty(), "{c}")
    }
    assert!(from(&[]).is_empty() && from(&[("LANGUAGE", "es")]).is_empty());
}
#[test]
fn finds_the_language_setting() {
    for (text, l) in [
        ("language = en", Some(En)), ("font-size = 12\n  language=\"en\"  \n", Some(En)), ("# language = en", None), ("language = es\nlanguage = en", Some(En)),
        ("language = en\nlanguage = xx", None), ("language = en\nlanguage =", None), ("language = auto", None), ("language = es_CO", None), ("", None),
    ] {
        assert_eq!(language_in(text), l, "{text}")
    }
}
#[test]
fn config_reports_a_bad_language() {
    let c = Config::parse("language = xx\nfont-size = 15");
    assert!(c.errors.len() == 1 && c.errors[0].contains("language: xx") && c.font_size == 15.0, "{:?}", c.errors);
    for ok in ["auto", "es", "en", "", "\"en\""] {
        assert!(Config::parse(&format!("language = {ok}")).errors.is_empty(), "{ok}")
    }
}
#[test]
fn the_shell_does_not_see_the_language_override() {
    // Tools/env.sh y linux/test.sh la definen: cambiarla aquí molestaría a las pruebas que corren a la vez.
    assert!(std::env::var_os("ANT_ROOT").is_none() || std::env::var_os("ANTTERM_LANGUAGE").is_some());
    assert!(!child_environment().contains_key("ANTTERM_LANGUAGE"));
}
