//! Cards made to be joined wrongly.
use crmb::plan::{SourceBook, plan};
use serde_json::{Value, json};

fn c(name: &str, mail: &str, extra: Value) -> Value {
    let mut v = json!({"@type": "Card", "version": "1.0", "emails": {"e": {"address": mail}}});
    if !name.is_empty() {
        v["name"] = json!({"full": name});
    }
    for (k, x) in extra.as_object().into_iter().flatten() {
        v[k.as_str()] = x.clone();
    }
    v
}

fn people(a: Value, b: Value) -> usize {
    let books = vec![
        SourceBook::new("a", "vcard:a", [a]),
        SourceBook::new("b", "vcard:b", [b]),
    ];
    plan(books, Some("41")).len()
}

fn pair(a: &str, b: &str, mail: &str) -> usize {
    people(c(a, mail, json!({})), c(b, mail, json!({})))
}

fn parts(full: &str, given: &str, surname: &str) -> Value {
    let name = json!({"full": full, "components": [
        {"kind": "given", "value": given}, {"kind": "surname", "value": surname}]});
    c("", "p@example.org", json!({"name": name}))
}

#[test]
fn the_same_words_in_another_order() {
    for mail in [
        "info@firm.example",
        "familie.x@example.org",
        "xfamily@example.org",
        "p@example.org",
    ] {
        assert_eq!(pair("Ahmed Mohamed", "Mohamed Ahmed", mail), 2, "{mail}");
        assert_eq!(pair("James Thomas", "Thomas James", mail), 2, "{mail}");
    }
    assert_eq!(pair("محمد علي", "علي محمد", "p@example.org"), 2);
    let one = parts("Vogel Lena", "Lena", "Vogel");
    assert_eq!(people(one, parts("Lena Vogel", "Lena", "Vogel")), 1);
    let son = parts("Mohamed Ahmed", "Mohamed", "Ahmed");
    assert_eq!(people(parts("Ahmed Mohamed", "Ahmed", "Mohamed"), son), 2);
    let uid = json!({"uid": "11111111-1111-4111-8111-111111111111"});
    let card = |name: &str| c(name, "p@example.org", uid.clone());
    assert_eq!(people(card("Jo Lang"), card("Lang Jo")), 1);
}

#[test]
fn one_letter_may_be_a_title() {
    let mail = "dupont@fr.example";
    assert_eq!(pair("M. Dupont", "Marie Dupont", mail), 2);
    assert_eq!(pair("Dupont, M.", "Marie Dupont", mail), 2);
    for mail in [
        "marie.dupont@fr.example",
        "mdupont@fr.example",
        "p7@fr.example",
    ] {
        assert_eq!(pair("M. Dupont", "Marie Dupont", mail), 1, "{mail}");
    }
}

#[test]
fn marks_that_make_another_name() {
    let p = "p@example.org";
    assert_eq!(pair("Nguyễn Văn An", "Nguyễn Văn Ân", p), 2);
    assert_eq!(pair("Văn An", "Văn Ân", p), 2);
    assert_eq!(pair("Van An", "Văn Ân", p), 1);
    assert_eq!(pair("Văn Ân", "Va\u{306}n A\u{302}n", p), 1);
    assert_eq!(pair("Jürg Müller", "Juerg Müller", p), 1);
    assert_eq!(pair("José Müller", "Jose Müller", p), 1);
    assert_eq!(pair("Jérôme Côté", "Jérôme Cote", p), 1);
    assert_eq!(pair("M. Dupont", "Mme Dupont", p), 2);
    assert_eq!(pair("Monsieur Dupont", "Madame Dupont", p), 2);
    assert_eq!(pair("Signor Rossi", "Signora Rossi", p), 2);
    assert_eq!(pair("Jérôme Côté", "Jerome Côté", p), 1);
    assert_eq!(pair("Benoît Lemaître", "Benoit Lemaître", p), 1);
    assert_eq!(pair("Zoé Weiß", "Zoe\u{301} Weiss", p), 1);
    assert_eq!(pair("Rene\u{301} Roux", "Renè Roux", p), 2);
}

#[test]
fn an_organisation_is_no_person() {
    let boss = || c("Peter Keller", "peter@x.example", json!({}));
    let firm = json!({"organizations": {"o": {"name": "Keller AG"}}});
    assert_eq!(people(boss(), c("", "peter@x.example", firm.clone())), 2);
    assert_eq!(people(boss(), c("Keller AG", "peter@x.example", firm)), 2);
    let own = json!({"organizations": {"o": {"name": "Peter Keller"}},
        "name": {"full": "Peter Keller", "components": [
            {"kind": "given", "value": "Peter"}, {"kind": "surname", "value": "Keller"}]}});
    assert_eq!(people(boss(), c("", "peter@x.example", own)), 1);
}
