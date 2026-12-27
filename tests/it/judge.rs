use crmb::plan::{SourceBook, plan};
use serde_json::{Value, json};
use std::collections::BTreeMap;

struct C {
    truth: &'static str,
    card: Value,
    book: usize,
}
fn c(
    truth: &'static str,
    book: usize,
    name: &str,
    mails: &[&str],
    tel: &[&str],
    extra: Value,
) -> C {
    let mut v = json!({"@type":"Card","version":"1.0"});
    if !name.is_empty() {
        v["name"] = json!({"full": name});
    }
    for (i, m) in mails.iter().enumerate() {
        v["emails"][format!("e{i}")] = json!({"address": m});
    }
    for (i, m) in tel.iter().enumerate() {
        v["phones"][format!("p{i}")] = json!({"number": m});
    }
    for (k, x) in extra.as_object().into_iter().flatten() {
        v[k.as_str()] = x.clone();
    }
    C {
        truth,
        card: v,
        book,
    }
}
fn n() -> Value {
    json!({})
}
fn u(s: &str) -> Value {
    json!({"uid": s})
}
fn bd(m: u8, d: u8) -> Value {
    json!({"anniversaries":{"a":{"kind":"birth","date":{"month":m,"day":d}}}})
}

fn scenarios() -> Vec<(&'static str, Vec<C>)> {
    vec![
        (
            "family on one landline",
            vec![
                c("a", 0, "Anna Keller", &[], &["+41440000001"], n()),
                c("b", 0, "Beat Keller", &[], &["+41440000001"], n()),
                c("a", 1, "Anna Keller", &[], &["+41440000001"], n()),
            ],
        ),
        (
            "family on one mailbox",
            vec![
                c("a", 0, "Anna Frei", &["frei@x.example"], &[], n()),
                c("b", 0, "Beat Frei", &["frei@x.example"], &[], n()),
                c("a", 1, "Anna Frei", &["frei@x.example"], &[], n()),
            ],
        ),
        (
            "namesakes, nothing shared",
            vec![
                c("a", 0, "Peter Meier", &["p1@x.example"], &[], n()),
                c("b", 1, "Peter Meier", &["p2@y.example"], &[], n()),
            ],
        ),
        (
            "father+son one name, landline only",
            vec![
                c("a", 0, "Hans Huber", &[], &["+41440000002"], n()),
                c("b", 1, "Hans Huber", &[], &["+41440000002"], n()),
            ],
        ),
        (
            "father+son, own mails, landline",
            vec![
                c(
                    "a",
                    0,
                    "Kurt Weber",
                    &["kurt.w@x.example"],
                    &["+41440000003"],
                    n(),
                ),
                c(
                    "b",
                    1,
                    "Kurt Weber",
                    &["kweber99@y.example"],
                    &["+41440000003"],
                    n(),
                ),
            ],
        ),
        (
            "father+son, different yearless bday, landline",
            vec![
                c("a", 0, "Urs Graf", &[], &["+41440000013"], bd(3, 1)),
                c("b", 1, "Urs Graf", &[], &["+41440000013"], bd(9, 9)),
            ],
        ),
        (
            "switchboard",
            vec![
                c(
                    "a",
                    0,
                    "Carla Roth",
                    &["carla@firm.example"],
                    &["+41440000004"],
                    n(),
                ),
                c(
                    "b",
                    0,
                    "Dario Wolf",
                    &["dario@firm.example"],
                    &["+41440000004"],
                    n(),
                ),
                c("a", 1, "Carla Roth", &[], &["+41440000004"], n()),
            ],
        ),
        (
            "changed surname, same mail",
            vec![
                c(
                    "a",
                    0,
                    "Eva Brunner",
                    &["eva@x.example"],
                    &["+41790000001"],
                    n(),
                ),
                c(
                    "a",
                    1,
                    "Eva Steiner",
                    &["eva@x.example"],
                    &["+41790000001"],
                    n(),
                ),
            ],
        ),
        (
            "umlaut vs ae",
            vec![
                c("a", 0, "Jürg Müller", &["jm@x.example"], &[], n()),
                c("a", 1, "Juerg Mueller", &["jm@x.example"], &[], n()),
            ],
        ),
        (
            "umlaut dropped",
            vec![
                c("a", 0, "Björn Hübner", &["bh@x.example"], &[], n()),
                c("a", 1, "Bjorn Hubner", &["bh@x.example"], &[], n()),
            ],
        ),
        (
            "polish l",
            vec![
                c("a", 0, "Paweł Łukasz", &["pl@x.example"], &[], n()),
                c("a", 1, "Pawel Lukasz", &["pl@x.example"], &[], n()),
            ],
        ),
        (
            "nickname",
            vec![
                c(
                    "a",
                    0,
                    "Robert Fischer",
                    &["rf@x.example"],
                    &["+41790000002"],
                    n(),
                ),
                c(
                    "a",
                    1,
                    "Bob Fischer",
                    &["rf@x.example"],
                    &["+41790000002"],
                    n(),
                ),
            ],
        ),
        (
            "swapped names",
            vec![
                c("a", 0, "Lena Vogel", &["lv@x.example"], &[], n()),
                c("a", 1, "Vogel, Lena", &["lv@x.example"], &[], n()),
            ],
        ),
        (
            "first/last swapped, two people, landline",
            vec![
                c("a", 0, "Martin Thomas", &[], &["+41440000015"], n()),
                c("b", 1, "Thomas Martin", &[], &["+41440000015"], n()),
            ],
        ),
        (
            "typo on third card",
            vec![
                c("a", 0, "Nina Baumann", &["nina@x.example"], &[], n()),
                c("a", 1, "Nina Baumann", &["nina@x.example"], &[], n()),
                c("a", 2, "Nina Bauman", &["nina@x.example"], &[], n()),
            ],
        ),
        (
            "mail address as name on third card",
            vec![
                c("a", 0, "Olaf Berg", &["olaf@x.example"], &[], n()),
                c("a", 1, "Olaf Berg", &["olaf@x.example"], &[], n()),
                c("a", 2, "olaf@x.example", &["olaf@x.example"], &[], n()),
            ],
        ),
        (
            "Herr / Frau on couple mailbox",
            vec![
                c(
                    "a",
                    0,
                    "Herr Zimmermann",
                    &["zimmermann@x.example"],
                    &[],
                    n(),
                ),
                c(
                    "b",
                    1,
                    "Frau Zimmermann",
                    &["zimmermann@x.example"],
                    &[],
                    n(),
                ),
            ],
        ),
        (
            "Mr / Mrs on couple mailbox",
            vec![
                c("a", 0, "Mr Smith", &["smiths@x.example"], &[], n()),
                c("b", 1, "Mrs Smith", &["smiths@x.example"], &[], n()),
            ],
        ),
        (
            "surname-only card on family mailbox",
            vec![
                c("a", 0, "Suter", &["suter@x.example"], &[], n()),
                c("b", 1, "Ruth Suter", &["suter@x.example"], &[], n()),
            ],
        ),
        (
            "initial, two relatives, one mailbox",
            vec![
                c("a", 0, "Jan Moser", &["jmoser@x.example"], &[], n()),
                c("b", 1, "J. Moser", &["jmoser@x.example"], &[], n()),
                c("b", 2, "Julia Moser", &["jmoser@x.example"], &[], n()),
            ],
        ),
        (
            "uid '1' from two exporters, nameless card",
            vec![
                c("a", 0, "Sara Koch", &["sara@x.example"], &[], u("1")),
                c("b", 1, "", &[], &["+41790000003"], u("1")),
            ],
        ),
        (
            "uid '2' from two exporters, first name",
            vec![
                c("a", 0, "Tom", &[], &["+41790000004"], u("2")),
                c("b", 1, "Tom Lang", &[], &["+41790000005"], u("2")),
            ],
        ),
        (
            "uid '3' namesakes two exporters",
            vec![
                c("a", 0, "Ali Kaya", &["ali1@x.example"], &[], u("3")),
                c("b", 1, "Ali Kaya", &["ali2@y.example"], &[], u("3")),
            ],
        ),
        (
            "Sen surname, one person, landline",
            vec![
                c("a", 0, "Rupa Sen", &[], &["+41790000006"], n()),
                c("a", 1, "Rupa Sen", &[], &["+41790000006"], n()),
            ],
        ),
        (
            "generation on one card only",
            vec![
                c("a", 0, "Max Egli Jr", &["max@x.example"], &[], n()),
                c("a", 1, "Max Egli", &["max@x.example"], &[], n()),
                c("b", 2, "Max Egli", &[], &["+41440000007"], n()),
                c("b", 0, "Max Egli Sr", &[], &["+41440000007"], n()),
            ],
        ),
        (
            "nameless by mail",
            vec![
                c("a", 0, "Uma Haas", &["uma@x.example"], &[], n()),
                c("a", 1, "", &["uma@x.example"], &[], n()),
            ],
        ),
        (
            "three books plain",
            vec![
                c(
                    "a",
                    0,
                    "Vera Lutz",
                    &["vera@x.example"],
                    &["+41790000008"],
                    n(),
                ),
                c("a", 1, "Vera Lutz", &["vera@x.example"], &[], n()),
                c("a", 2, "Vera Lutz", &[], &["+41790000008"], n()),
            ],
        ),
        (
            "national number one side (CH)",
            vec![
                c("a", 0, "Willi Ott", &[], &["079 000 00 09"], n()),
                c("a", 1, "Willi Ott", &[], &["+41790000009"], n()),
            ],
        ),
        (
            "role mailbox",
            vec![
                c("a", 0, "Xaver Pfister", &["info@pf.example"], &[], n()),
                c("a", 1, "Xaver Pfister", &["info@pf.example"], &[], n()),
            ],
        ),
        (
            "company card + person",
            vec![
                c(
                    "o",
                    0,
                    "Muster AG",
                    &["buchhaltung@muster.example"],
                    &["+41440000010"],
                    json!({"kind":"org"}),
                ),
                c(
                    "p",
                    1,
                    "Yann Muster",
                    &["yann@muster.example"],
                    &["+41440000010"],
                    n(),
                ),
            ],
        ),
        (
            "chain A-B-C",
            vec![
                c("a", 0, "John Paul Roos", &["jr@x.example"], &[], n()),
                c("a", 1, "J Roos", &["jr@x.example"], &[], n()),
                c("b", 2, "Jane Roos", &["jr@x.example"], &[], n()),
            ],
        ),
        (
            "HOLE father+son+mother one mailbox",
            vec![
                c("f", 0, "Hans Kuhn", &["kuhn@x.example"], &[], n()),
                c("s", 1, "Hans Kuhn", &["kuhn@x.example"], &[], n()),
                c("m", 2, "Ida Kuhn", &["kuhn@x.example"], &[], n()),
            ],
        ),
        (
            "CJK spaced",
            vec![
                c("a", 0, "王伟", &["wang@x-cn.example"], &[], n()),
                c("b", 1, "王 明", &["wang@x-cn.example"], &[], n()),
            ],
        ),
        (
            "Hindi virama",
            vec![
                c("a", 0, "प्रिया शर्मा", &["sh@x-in.example"], &[], n()),
                c("b", 1, "प्रताप शर्मा", &["sh@x-in.example"], &[], n()),
            ],
        ),
    ]
}

fn run(cards: &[(&str, C)], books: usize) -> Value {
    let books: Vec<SourceBook> = (0..books)
        .map(|b| {
            SourceBook::new(
                format!("book{b}"),
                String::new(),
                cards.iter().filter(|(_, c)| c.book == b).map(|(t, c)| {
                    let mut v = c.card.clone();
                    v["x-truth"] = json!(format!("{t}|{}", c.truth));
                    v
                }),
            )
        })
        .collect();
    plan(books, Some("41")).to_value()
}

#[test]
fn judge() {
    let (mut wrong, mut right, mut missed, mut offered, mut undecidable) = (0, 0, 0, 0, 0);
    for (label, cards) in scenarios() {
        let cards: Vec<(&str, C)> = cards.into_iter().map(|c| (label, c)).collect();
        let p = run(&cards, 3);
        let mut of: Vec<(String, String)> = Vec::new();
        for person in p["people"].as_array().unwrap() {
            for s in person["sources"].as_array().unwrap() {
                of.push((
                    s["card"]["x-truth"].as_str().unwrap().into(),
                    person["id"].as_str().unwrap().into(),
                ));
            }
        }
        let (mut w, mut r, mut m, mut o) = (0, 0, 0, 0);
        for i in 0..of.len() {
            for j in i + 1..of.len() {
                match (of[i].0 == of[j].0, of[i].1 == of[j].1) {
                    (false, true) => w += 1,
                    (true, true) => r += 1,
                    (true, false) => {
                        m += 1;
                        if p["suggestions"].as_array().unwrap().iter().any(|s| {
                            let a = &s["people"];
                            (a[0] == *of[i].1 && a[1] == *of[j].1)
                                || (a[1] == *of[i].1 && a[0] == *of[j].1)
                        }) {
                            o += 1
                        }
                    }
                    _ => {}
                }
            }
        }
        println!("{label:48} wrong {w} right {r} missed {m} offered {o}");
        // nothing on the cards tells father and son of one name apart
        if [
            "father+son one name, landline only",
            "HOLE father+son+mother one mailbox",
        ]
        .contains(&label)
        {
            undecidable += w;
            continue;
        }
        assert_eq!(w, 0, "{label}");
        assert_eq!(m, o, "{label}: a missed join is not offered");
        wrong += w;
        right += r;
        missed += m;
        offered += o;
    }
    println!(
        "TOTAL wrong {wrong} right {right} missed {missed} offered {offered}, undecidable {undecidable}"
    );
}

/// "J Smith" twice, one linked to John, the other to Jane: who wins?
#[test]
fn coin() {
    let mut got = BTreeMap::new();
    for k in 0..40 {
        let cards: Vec<(&str, C)> = vec![
            (
                "x",
                c(
                    "john",
                    0,
                    "John Smith",
                    &["m1@x.example"],
                    &[],
                    u(&format!("john{k}")),
                ),
            ),
            (
                "x",
                c(
                    "b",
                    0,
                    "J Smith",
                    &["m1@x.example", "m2@x.example"],
                    &[],
                    u(&format!("b{k}")),
                ),
            ),
            (
                "x",
                c(
                    "b",
                    1,
                    "J Smith",
                    &["m2@x.example", "m3@x.example"],
                    &[],
                    u(&format!("bb{k}")),
                ),
            ),
            (
                "x",
                c(
                    "jane",
                    1,
                    "Jane Smith",
                    &["m3@x.example"],
                    &[],
                    u(&format!("jane{k}")),
                ),
            ),
        ];
        let p = run(&cards, 2);
        let mut groups: Vec<String> = p["people"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| {
                let mut n: Vec<&str> = q["sources"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| s["card"]["name"]["full"].as_str().unwrap())
                    .collect();
                n.sort();
                n.join("+")
            })
            .collect();
        groups.sort();
        *got.entry(groups.join(" | ")).or_insert(0) += 1;
    }
    println!("COIN {got:#?}");
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        ["J Smith+J Smith | Jane Smith | John Smith"]
    );
}

#[test]
fn loss() {
    let a = json!({"@type":"Card","uid":"urn:uuid:00000000-0000-4000-8000-000000000001","name":{"full":"A B"},"emails":{"e":{"address":"ab@x.example"}},"personalInfo":{"k1":{"kind":"hobby","value":"chess"}},"vCard":{"properties":[["x-one",{},"unknown","1"]]}});
    let b = json!({"@type":"Card","uid":"urn:uuid:00000000-0000-4000-8000-000000000002","name":{"full":"A B"},"emails":{"e":{"address":"ab@x.example"}},"personalInfo":{"k1":{"kind":"hobby","value":"golf"}},"vCard":{"properties":[["x-two",{},"unknown","zebra"]]}});
    let p = plan(
        vec![
            SourceBook::new("1", "", vec![a]),
            SourceBook::new("2", "", vec![b]),
        ],
        None,
    )
    .to_value();
    let joined = p["people"][0]["card"].to_string();
    for text in ["chess", "golf", "x-one", "x-two"] {
        assert!(joined.contains(text), "{text}");
    }
    println!(
        "LOSS card={} conflicts={}",
        p["people"][0]["card"], p["people"][0]["conflicts"]
    );
}
