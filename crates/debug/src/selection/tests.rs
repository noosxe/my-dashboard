use super::*;

fn expected(arg: &str) -> Result<Option<String>, String> {
    parse_expected(&[arg.to_string()])
}

#[test]
fn escapes_write_a_multi_line_selection_on_one_line() {
    assert_eq!(
        expected(r"a\tb\n    c\\n"),
        Ok(Some("a\tb\n    c\\n".into()))
    );
    assert_eq!(expected("--none"), Ok(None));
    assert!(expected(r"a\q").is_err());
    assert!(parse_expected(&[]).is_err());
}

#[test]
fn the_check_is_exact() {
    assert!(check("alpha", Some("alpha")).is_ok());
    assert!(check("alpha\n", Some("alpha")).is_err());
    assert!(check("", None).is_ok());
    assert!(check("a", None).is_err());
}
