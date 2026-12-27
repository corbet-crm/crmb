use crmb::plan::{SourceBook, plan};
use serde_json::{Value, json};

fn planned(books: Vec<SourceBook>, country: Option<&str>) -> Value {
    plan(books, country).to_value()
}

fn card(uid: &str, name: &str, mail: &[&str], phone: &[&str]) -> Value {
    let map = |member: &str, list: &[&str]| -> Value {
        list.iter()
            .enumerate()
            .map(|(i, v)| (format!("k{i}"), json!({member: v})))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    let mut card = json!({"@type": "Card", "version": "1.0", "uid": uid});
    if !name.is_empty() {
        card["name"] = json!({"full": name});
    }
    if !mail.is_empty() {
        card["emails"] = map("address", mail);
    }
    if !phone.is_empty() {
        card["phones"] = map("number", phone);
    }
    card
}

fn books() -> Vec<SourceBook> {
    let mut rich = card(
        "a1",
        "Jürg Müller",
        &["juerg@example.org"],
        &["+41 44 000 00 11"],
    );
    rich["notes"] = json!({"n1": {"note": "from the first book"}});
    rich["example.com:shoeSize"] = json!(43);
    rich["keywords"] = json!({"club": true});
    let mut other = card(
        "b1",
        "Mueller, Juerg",
        &["JUERG@example.org"],
        &["044 000 00 11"],
    );
    other["notes"] = json!({"n1": {"note": "from the second book"}});
    other["keywords"] = json!({"work": true});
    vec![
        SourceBook::new(
            "first",
            "carddav:one.example/first",
            vec![
                rich,
                // a household: two people, one address and one number
                card(
                    "a2",
                    "Anna Muster",
                    &["home@example.org"],
                    &["+41440000022"],
                ),
                card(
                    "a3",
                    "Andreas Muster",
                    &["home@example.org"],
                    &["+41440000022"],
                ),
                card("a4", "Chris Example", &["chris@example.org"], &[]),
            ],
        ),
        SourceBook::new(
            "second",
            "carddav:one.example/second",
            vec![
                other,
                card("b2", "A. Muster", &["home@example.org"], &[]),
                card("b3", "", &[], &["0041 44 000 00 22"]),
                // one number, names that contradict
                card("b4", "Dana Other", &[], &["+41 44 000 00 11"]),
                card("b5", "Chris Example", &["c.example@example.net"], &[]),
            ],
        ),
    ]
}

fn person_of<'a>(plan: &'a Value, source: &str) -> &'a Value {
    plan["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["sources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["source"] == source)
        })
        .unwrap()
}

#[test]
fn spellings_join_and_doubt_stays_apart() {
    let plan = planned(books(), Some("41"));
    assert_eq!(
        person_of(&plan, "first/a1")["id"],
        person_of(&plan, "second/b1")["id"]
    );
    for (a, b) in [
        ("first/a2", "first/a3"),
        ("first/a2", "second/b2"),
        ("first/a3", "second/b2"),
        ("first/a2", "second/b3"),
        ("first/a3", "second/b3"),
        ("first/a1", "second/b4"),
        ("first/a4", "second/b5"),
    ] {
        assert_ne!(
            person_of(&plan, a)["id"],
            person_of(&plan, b)["id"],
            "{a} {b}"
        );
    }
    assert_eq!(plan["counts"]["cards"], 9);
    assert_eq!(plan["counts"]["people"], 8);
    let reasons = plan["suggestions"].to_string();
    for part in ["contradict", "role or household", "the same name"] {
        assert!(reasons.contains(part), "{part}: {reasons}");
    }
    assert!(
        person_of(&plan, "first/a1")["conflicts"]
            .to_string()
            .contains("name")
    );
}

#[test]
fn no_field_of_any_card_is_lost() {
    let input = books();
    let plan = planned(books(), Some("41"));
    let mut checked = 0;
    for book in &input {
        for card in &book.cards.iter().map(|c| c.value()).collect::<Vec<_>>() {
            let source = format!("{}/{}", book.name, card["uid"].as_str().unwrap());
            let person = person_of(&plan, &source);
            let original = person["sources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["source"] == source.as_str())
                .unwrap();
            assert_eq!(&original["card"], card, "verbatim");
            for (member, value) in card.as_object().unwrap() {
                let values: Vec<&Value> = match value.as_object() {
                    Some(map) if member != "name" => map.values().collect(),
                    _ => vec![value],
                };
                for value in values {
                    let found = person["fields"].as_array().unwrap().iter().any(|f| {
                        f["member"] == member.as_str()
                            && &f["value"] == value
                            && f["from"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .any(|s| s == source.as_str())
                    });
                    assert!(found, "{source} {member} {value}");
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 40);
    let joined = &person_of(&plan, "first/a1")["card"];
    for text in [
        "from the first book",
        "from the second book",
        "shoeSize",
        "club",
        "work",
    ] {
        assert!(joined.to_string().contains(text), "{text}");
    }
}

#[test]
fn a_national_number_joins_only_with_a_country_and_a_role_address_joins_nobody() {
    let without = planned(books(), None);
    assert_ne!(person_of(&without, "first/a1")["id"], json!(null));
    let mut many: Vec<Value> = (0..30)
        .map(|i| {
            card(
                &format!("c{i}"),
                &format!("Person {i}x"),
                &[],
                &["+41440000099"],
            )
        })
        .collect();
    many.push(card("twin", "Person 0x", &[], &["+41440000099"]));
    many.push(card("role1", "Kim Muster", &["office@example.org"], &[]));
    many.push(card("role2", "Kim Muster", &["office@example.org"], &[]));
    let plan = planned(vec![book("big", many)], None);
    assert_eq!(plan["counts"]["people"], 31);
    assert_eq!(
        person_of(&plan, "big/c0")["id"],
        person_of(&plan, "big/twin")["id"]
    );
    assert_eq!(
        person_of(&plan, "big/role1")["id"],
        person_of(&plan, "big/role2")["id"]
    );
}

fn book(name: &str, cards: Vec<Value>) -> SourceBook {
    SourceBook::new(name, format!("carddav:one.example/{name}"), cards)
}

fn converted(vcard: &str) -> Value {
    let calcard::Entry::VCard(card) = calcard::Parser::new(vcard).entry() else {
        panic!("no vCard")
    };
    let card = card.into_jscontact::<String, String>().to_string_pretty();
    serde_json::from_str(&card).unwrap()
}

/// Whether the two cards, each in a book of its own, become one person.
fn joined(a: Value, b: Value) -> bool {
    let plan = planned(vec![book("x", vec![a]), book("y", vec![b])], Some("41"));
    plan["counts"]["people"] == 1
}

fn born(mut card: Value, year: u32) -> Value {
    card["anniversaries"] =
        json!({"b": {"kind": "birth", "date": {"year": year, "month": 5, "day": 1}}});
    card
}

#[test]
fn the_rules_of_joining() {
    fn mail(uid: &str, name: &str) -> Value {
        card(uid, name, &["m@example.org"], &[])
    }
    fn tel(uid: &str, name: &str) -> Value {
        card(uid, name, &[], &["+41440000001"])
    }
    // names that are not equal: by mail or uid only
    assert!(joined(
        mail("a", "Maria Muster"),
        mail("b", "Anna Maria Muster")
    ));
    assert!(!joined(
        tel("a", "Maria Muster"),
        tel("b", "Anna Maria Muster")
    ));
    assert!(!joined(tel("a", "M. Muster"), tel("b", "Maria Muster")));
    assert!(!joined(tel("a", "M. Muster"), tel("b", "M. Muster")));
    assert!(!joined(tel("a", "Maria"), tel("b", "Maria")));
    assert!(joined(tel("a", "Maria Muster"), tel("b", "Muster, Maria")));
    let uuid = "urn:uuid:00000000-0000-4000-8000-0000000000aa";
    assert!(joined(
        tel(uuid, "Maria Muster"),
        tel(uuid, "Anna Maria Muster")
    ));
    assert!(!joined(
        tel("u", "Maria Muster"),
        tel("u", "Anna Maria Muster")
    ));
    // generations
    for word in ["jun.", "junior", "Jr", "sen.", "Senior", "Sr.", "II", "III"] {
        let other = format!("Hans Muster {word}");
        assert!(
            !joined(mail("a", "Hans Muster"), mail("b", &other)),
            "{word}"
        );
        assert!(
            !joined(mail("a", "Hans Muster"), mail("a", &other)),
            "{word}"
        );
    }
    assert!(joined(
        tel("a", "Hans Muster Jr."),
        tel("b", "Hans Muster junior")
    ));
    assert!(!joined(
        mail("a", "Hans Muster jun."),
        mail("b", "Hans Muster sen.")
    ));
    // birthdays, genders, kinds
    let hans = || mail("a", "Hans Muster");
    assert!(!joined(born(hans(), 1950), born(hans(), 1980)));
    assert!(joined(born(hans(), 1980), born(hans(), 1980)));
    assert!(joined(born(hans(), 1980), hans()));
    let of_gender = |g: &str| {
        let text = format!(
            "BEGIN:VCARD\r\nVERSION:4.0\r\nUID:{g}\r\nFN:Kim Muster\r\nGENDER:{g}\r\nEMAIL:m@example.org\r\nEND:VCARD\r\n"
        );
        converted(&text)
    };
    assert!(!joined(of_gender("F"), of_gender("M")));
    assert!(joined(of_gender("F"), mail("a", "Kim Muster")));
    let born_as = |day: &str| {
        let text = format!(
            "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:{day}\r\nFN:Kim Muster\r\nBDAY:{day}\r\nEMAIL:m@example.org\r\nEND:VCARD\r\n"
        );
        converted(&text)
    };
    assert!(!joined(born_as("1980-05-01"), born_as("1981-05-01")));
    assert!(!joined(born_as("19800501"), born(hans(), 1981)));
    let mut group = mail("b", "Hans Muster");
    group["kind"] = json!("group");
    assert!(!joined(hans(), group));
    // no name: uid, or a mail address of exactly one other person
    assert!(joined(mail("a", ""), mail("b", "Hans Muster")));
    assert!(joined(mail("a", ""), mail("b", "")));
    assert!(!joined(tel("a", ""), tel("b", "Hans Muster")));
    let two = planned(
        vec![book(
            "x",
            vec![
                card("a", "Hans Muster", &["m@example.org"], &[]),
                card("b", "Hans Muster", &["m@example.org"], &[]),
                born(card("c", "Hans Muster", &["n@example.org"], &[]), 1950),
                born(card("d", "Hans Muster", &["n@example.org"], &[]), 1980),
                card("e", "", &["n@example.org"], &[]),
            ],
        )],
        None,
    );
    assert_eq!(two["counts"]["people"], 4, "{two}");
    // an initial that fits two people who contradict each other joins neither
    let both = planned(
        vec![book(
            "x",
            vec![
                card("a", "Anna Muster", &["m@example.org"], &[]),
                card("b", "A. Muster", &["m@example.org", "n@example.org"], &[]),
                card("c", "Andreas Muster", &["n@example.org"], &[]),
            ],
        )],
        None,
    );
    assert_eq!(both["counts"]["people"], 3);
    assert!(both["suggestions"].to_string().contains("fits people"));
    // role and household addresses
    for role in [
        "info",
        "office",
        "sales",
        "family",
        "the.family",
        "familie-muster2",
    ] {
        let at = format!("{role}@example.org");
        let one = |uid, name| card(uid, name, &[&at], &[]);
        assert!(
            !joined(one("a", "Hans Muster"), one("b", "H. Muster")),
            "{role}"
        );
        // equal full names join even there
        assert!(
            joined(one("a", "Hans Muster"), one("b", "Hans Muster")),
            "{role}"
        );
    }
    let home = |uid, name| card(uid, name, &["muster@example.org"], &[]);
    let household = planned(
        vec![book(
            "x",
            vec![
                home("a", "Anna Muster"),
                home("b", "Anna Muster"),
                home("c", "Ben Muster"),
                home("d", ""),
            ],
        )],
        None,
    );
    assert_eq!(household["counts"]["people"], 3);
}

/// What the data cannot tell apart is joined: written down here so that nobody is surprised.
#[test]
fn the_limits_of_joining() {
    let one = |uid, mail: &[&str], phone: &[&str]| card(uid, "Hans Muster", mail, phone);
    // two people of one name on one landline, nothing else known about either
    assert!(joined(
        one("a", &[], &["+41440000001"]),
        one("b", &[], &["+41440000001"])
    ));
    // a mailbox shared by two people whose names on the cards do not contradict
    assert!(joined(
        card("a", "Maria Muster", &["mm@example.org"], &[]),
        card("b", "Anna Maria Muster", &["mm@example.org"], &[])
    ));
}

#[test]
fn ids_come_from_account_and_uid_and_not_from_the_name_of_a_book() {
    let cards = || vec![card("u1", "Hans Muster", &["m@example.org"], &[])];
    let id = |name: &str, account: &str| {
        let mut one = book(name, cards());
        one.account = account.into();
        planned(vec![one], None)["people"][0]["id"].clone()
    };
    assert_eq!(id("work", "jmap:h/a"), id("renamed", "jmap:h/a"));
    assert_ne!(id("work", "jmap:h/a"), id("work", "jmap:h/b"));
}

/// A small deterministic generator, so the runs repeat without a dependency.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }

    fn shuffle<T>(&mut self, list: &mut [T]) {
        for i in (1..list.len()).rev() {
            list.swap(i, self.roll(i + 1));
        }
    }
}

const GIVEN: [&str; 24] = [
    "Anna", "Ben", "Clara", "David", "Eva", "Felix", "Greta", "Hans", "Ida", "Jonas", "Kim",
    "Lena", "Maria", "Nils", "Olga", "Paul", "Rosa", "Simon", "Tina", "Urs", "Vera", "Werner",
    "Yara", "Zeno",
];

/// Households of made-up people with the traps of the rules; every card knows whose it is.
fn world(seed: u64, households: usize) -> Vec<(usize, Value)> {
    let mut dice = Dice(seed);
    let mut cards = Vec::new();
    let mut person = 0;
    for h in 0..households {
        let family = format!("Family{h}");
        let landline = format!("+4144{h:07}");
        let shared = format!("family{h}@example.org");
        let box_of_all = format!("the.{h}@example.org");
        let first = dice.roll(GIVEN.len());
        // parent and child of one name (told apart by suffix or birthday), a child whose first names
        // hold the parent's, or people of different names
        let trap = dice.roll(4);
        for member in 0..2 + dice.roll(2) {
            let given = GIVEN[(first + member) % GIVEN.len()];
            let (given, suffix) = match (trap, member) {
                (0, 1) => (GIVEN[first].to_owned(), " jun."),
                (1, 1) => (format!("{} {}", given, GIVEN[first]), ""),
                (2, 1) => (GIVEN[first].to_owned(), ""),
                _ => (given.to_owned(), ""),
            };
            let year = (trap == 2 && member < 2).then_some(1950 + 30 * member as u32);
            let mine = format!("p{person}@example.org");
            let cell = format!("+4179{person:07}");
            for copy in 0..1 + dice.roll(4) {
                let initial = format!("{}.", &given[..1]);
                let name = match dice.roll(5) {
                    0 => format!("{family}, {given}{suffix}"),
                    1 if suffix.is_empty() && year.is_none() => format!("{initial} {family}"),
                    2 if copy > 0 && suffix.is_empty() && year.is_none() => String::new(),
                    _ => format!("{given} {family}{suffix}"),
                };
                let mut mails = Vec::new();
                let mut phones = Vec::new();
                if dice.roll(3) > 0 {
                    mails.push(mine.as_str());
                }
                if dice.roll(3) == 0 {
                    phones.push(cell.as_str());
                }
                // what a household shares is on cards that say who they are
                if !name.is_empty() {
                    if dice.roll(3) == 0 {
                        phones.push(landline.as_str());
                    }
                    if dice.roll(6) == 0 {
                        mails.push(shared.as_str());
                    }
                    // (a box that only a child and a parent with the child's first name used
                    // could not be told from a personal one: see the test of the limits)
                    if trap != 1 && dice.roll(8) == 0 && name.starts_with(given.as_str()) {
                        mails.push(box_of_all.as_str());
                    }
                }
                if name.is_empty() && mails.is_empty() {
                    mails.push(mine.as_str());
                }
                let mut one = card(&format!("p{person}c{copy}"), &name, &mails, &phones);
                if let Some(year) = year {
                    one = born(one, year);
                }
                cards.push((person, one));
            }
            person += 1;
        }
    }
    cards
}

/// The cards dealt into three books.
fn dealt(cards: &[(usize, Value)], dice: &mut Dice) -> Vec<SourceBook> {
    let mut books: Vec<SourceBook> = ["a", "b", "c"].map(|n| book(n, Vec::new())).into();
    for (_, card) in cards {
        // a card stays in its book however the books are ordered: the book is part of its id
        let at = card["uid"]
            .as_str()
            .unwrap()
            .bytes()
            .map(usize::from)
            .sum::<usize>()
            % 3;
        books[at].cards.push(card.clone().into());
    }
    for one in &mut books {
        dice.shuffle(&mut one.cards);
    }
    dice.shuffle(&mut books);
    books
}

/// Everything of a plan except which card gave the preferred name.
fn essence(plan: &Value) -> Vec<String> {
    let mut all: Vec<String> = plan["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let mut uids: Vec<&str> = p["sources"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["card"]["uid"].as_str().unwrap())
                .collect();
            uids.sort_unstable();
            format!("{} {uids:?}", p["id"])
        })
        .collect();
    all.extend(
        plan["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .map(ToString::to_string),
    );
    all.sort();
    all
}

#[test]
fn neither_the_order_of_books_nor_of_cards_changes_the_result() {
    let cards = world(7, 60);
    let mut dice = Dice(11);
    let first = essence(&planned(dealt(&cards, &mut dice), Some("41")));
    for round in 0..40 {
        let again = essence(&planned(dealt(&cards, &mut dice), Some("41")));
        assert_eq!(again, first, "round {round}");
    }
}

#[test]
fn thousands_of_cards_with_known_truth_join_nobody_wrongly() {
    let (mut cards_total, mut wrong, mut missed, mut pairs) = (0, 0, 0, 0);
    let (mut offered, mut weak) = (0, 0);
    for seed in [1, 2, 3] {
        let cards = world(seed, 700);
        cards_total += cards.len();
        let truth: std::collections::HashMap<&str, usize> = cards
            .iter()
            .map(|(p, c)| (c["uid"].as_str().unwrap(), *p))
            .collect();
        let got = planned(dealt(&cards, &mut Dice(seed + 100)), Some("41"));
        let mut groups: std::collections::HashMap<usize, Vec<String>> = Default::default();
        weak += got["counts"]["weak_joins"].as_u64().unwrap();
        let asked: std::collections::HashSet<(String, String)> = got["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| {
                let (a, b) = (s["people"][0].to_string(), s["people"][1].to_string());
                [(a.clone(), b.clone()), (b, a)]
            })
            .collect();
        for one in got["people"].as_array().unwrap() {
            let owners: Vec<usize> = one["sources"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| truth[s["card"]["uid"].as_str().unwrap()])
                .collect();
            let mut distinct = owners.clone();
            distinct.sort_unstable();
            distinct.dedup();
            wrong += distinct.len() - 1;
            if distinct.len() > 1 {
                eprintln!("wrong: {}", one["sources"]);
            }
            for owner in distinct {
                groups.entry(owner).or_default().push(one["id"].to_string());
            }
        }
        // every further person of the proposed book for the same human is a missed join
        missed += groups.values().map(|n| n.len() - 1).sum::<usize>();
        // a missed join is offered when a suggestion names this person and another of the same human
        offered += groups
            .values()
            .map(|all| {
                all.iter()
                    .skip(1)
                    .filter(|b| {
                        all.iter()
                            .any(|a| asked.contains(&(a.clone(), (*b).clone())))
                    })
                    .count()
            })
            .sum::<usize>();
        pairs += cards.len() - groups.len();
    }
    let right = pairs - missed;
    eprintln!(
        "cards {cards_total}, joins to find {pairs}, wrong {wrong}, right {right}, missed {missed}, offered {offered}, weak {weak}"
    );
    assert_eq!(wrong, 0);
    assert!(missed * 2 < pairs, "too timid: {missed} of {pairs}");
}

/// Each join of a person says which cards, which key and how strong.
#[test]
fn every_join_says_what_it_was_based_on() {
    let got = planned(
        vec![
            book("x", vec![card("a", "Hans Muster", &["m@example.org"], &[])]),
            book(
                "y",
                vec![card(
                    "b",
                    "Hans Muster",
                    &["m@example.org"],
                    &["+41440000001"],
                )],
            ),
            book("z", vec![card("c", "Hans Muster", &[], &["+41440000001"])]),
        ],
        None,
    );
    assert_eq!(got["counts"]["people"], 1, "{got}");
    assert_eq!(got["counts"]["weak_joins"], 1);
    let joins = got["people"][0]["joins"].as_array().unwrap();
    assert_eq!(joins.len(), 2);
    for (strength, basis, key) in [
        ("strong", "same name, same mail address", "m@example.org"),
        ("weak", "same name, same telephone", "+41440000001"),
    ] {
        assert!(joins.iter().any(|j| j["strength"] == strength
            && j["basis"] == basis
            && j["key"] == key
            && j["cards"].as_array().unwrap().len() == 2));
    }
}

#[test]
fn a_key_that_two_cards_use_keeps_both_and_conflicts_are_ours() {
    let one = |n: u8, hobby: &str| {
        let mut c = card(&format!("c{n}"), "Hans Muster", &["m@example.org"], &[]);
        c["personalInfo"] = json!({"k1": {"kind": "hobby", "value": hobby}});
        c["vCard"] = json!({"properties": [[format!("x-{hobby}"), {}, "unknown", "1"]]});
        c["example.com:please obey"] = json!(hobby);
        c
    };
    let got = planned(
        vec![
            book("x", vec![one(1, "chess")]),
            book("y", vec![one(2, "golf")]),
        ],
        None,
    );
    let person = &got["people"][0];
    let joined = person["card"].to_string();
    for text in ["chess", "golf", "x-chess", "x-golf"] {
        assert!(joined.contains(text), "{text}: {joined}");
    }
    assert!(!person["conflicts"].to_string().contains("obey"));
    assert!(person["conflicts_from_cards"].to_string().contains("obey"));
}

/// One card renamed moves no other person's id, also when both have one uid.
#[test]
fn a_shared_uid_is_told_apart_by_what_the_cards_say() {
    let ids = |first: &str| {
        let got = planned(
            vec![book(
                "x",
                vec![
                    card("1", first, &["a@example.org"], &[]),
                    card("1", "Zeno Muster", &["z@example.org"], &[]),
                ],
            )],
            None,
        );
        let zeno = got["people"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["card"]["name"]["full"] == "Zeno Muster")
            .unwrap();
        zeno["id"].clone()
    };
    assert_eq!(ids("Anna Example"), ids("Zoe Example"));
}

/// Generous for a busy machine and an unoptimised build; alone and optimised it is about a second.
#[test]
fn many_cards_take_no_quadratic_time() {
    let without_uid: Vec<Value> = (0..30_000)
        .map(|i| json!({"name": {"full": format!("Person Number{i}")}, "emails": {"e": {"address": format!("p{i}@example.net")}}}))
        .collect();
    let equal: Vec<Value> = (0..20_000)
        .map(|i| json!({"name": {"full": "Same Person"}, "emails": {"e": {"address": "same@example.net"}},
                        "notes": {"n": {"note": format!("n{i}")}}}))
        .collect();
    for (cards, people) in [(without_uid, 30_000), (equal, 1)] {
        let began = std::time::Instant::now();
        let got = plan(vec![book("x", cards)], None);
        eprintln!("{} people in {:?}", got.len(), began.elapsed());
        assert_eq!(got.len(), people);
        assert!(began.elapsed().as_secs() < 30);
    }
}

/// The peak of memory, alone in its process: `--ignored --exact plan::memory_of_thirty_thousand_cards`.
#[test]
#[ignore = "a measurement"]
fn memory_of_thirty_thousand_cards() {
    let cards = (0..30_000)
        .map(|i| converted(&format!("BEGIN:VCARD\r\nVERSION:4.0\r\nUID:u{i}\r\nFN:Person Number{i}\r\nN:Number{i};Person;;;\r\nEMAIL;TYPE=work:p{i}@example.net\r\nEMAIL;TYPE=home:h{i}@example.org\r\nTEL;TYPE=cell:+4179{i:07}\r\nADR;TYPE=home:;;Street {i};Town;;8000;Country\r\nORG:Example {i}\r\nTITLE:Keeper\r\nNOTE:A made-up card with a short note.\r\nEND:VCARD\r\n")));
    let book = SourceBook::new("x", "vcard:x", cards);
    let read = |name: &str| {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find(|l| l.starts_with(name)).unwrap();
        line.split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u64>()
            .unwrap()
            / 1024
    };
    let of_cards = read("VmRSS");
    let got = plan(vec![book], None);
    let (kept, peak) = (read("VmRSS"), read("VmHWM"));
    eprintln!(
        "{} people: cards {of_cards} MiB, with the plan {kept} MiB, peak {peak} MiB",
        got.len()
    );
}
