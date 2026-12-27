//! The contract suite: what every implementation must do. It panics on the first breach.

use crate::{Address, Book, BookWrite, Owner, PageRequest, PersonId, Refusal};
use crm::page::{How, Open};
use serde_json::{Value, json};

/// The cards the reading part expects in the owner's book, and nothing else.
pub fn seed() -> Vec<Value> {
    let card = |n: u8, name: &str, mail: &str| {
        json!({"@type": "Card", "version": "1.0", "uid": format!("urn:uuid:00000000-0000-4000-8000-00000000000{n}"),
               "name": {"full": name}, "emails": {"e1": {"address": mail}}})
    };
    let mut anna = card(1, "Anna Müller", "anna@example.org");
    anna["phones"] = json!({"p1": {"number": "+41 44 000 00 01"}});
    // a number written without its country
    let mut bert = card(2, "Bert Muster", "home@example.org");
    bert["phones"] = json!({"p1": {"number": "044 000 00 02"}});
    vec![anna, bert, card(3, "Clara Muster", "home@example.org")]
}

fn id(n: u8) -> PersonId {
    PersonId::parse(&format!("00000000-0000-4000-8000-00000000000{n}")).expect("an id")
}

fn refused<T: std::fmt::Debug>(r: Result<T, Refusal>) {
    r.expect_err("must be refused");
}

/// Reading a book that holds [`seed`] for `owner`; `other` has nothing.
pub fn read(book: &impl Book, owner: Owner, other: Owner) {
    assert_eq!(book.count(owner).unwrap(), 3);
    let anna = book.get(owner, id(1)).unwrap();
    assert_eq!(anna.person().unwrap().names, ["Anna Müller"]);
    let home = Address::parse("home@example.org").unwrap();
    let mut found = book.resolve(owner, &home, None).unwrap();
    found.sort();
    assert_eq!(found, [id(2), id(3)], "a shared address is both persons");
    let number = |n: &str| Address::parse(n).unwrap();
    let anna_tel = number("+41440000001");
    assert_eq!(book.resolve(owner, &anna_tel, None).unwrap(), [id(1)]);
    let bert_tel = number("+41440000002");
    assert_eq!(book.resolve(owner, &bert_tel, Some("41")).unwrap(), [id(2)]);
    assert!(book.resolve(owner, &bert_tel, None).unwrap().is_empty());
    let (mut seen, mut page) = (Vec::new(), PageRequest::first(2));
    loop {
        let got = book.page(owner, &page).unwrap();
        assert!(got.items.len() <= 2);
        seen.extend(got.items.iter().map(|r| r.id));
        match got.next {
            Some(next) => page = PageRequest::after(next, 2),
            None => break,
        }
    }
    seen.sort();
    assert_eq!(seen, [id(1), id(2), id(3)], "each once over the pages");
    refused(book.page(owner, &PageRequest::first(0)));
    let muller = book
        .search(owner, "Müller", &PageRequest::first(10))
        .unwrap();
    assert_eq!(muller.items.len(), 1);
    let start = book.changes(owner, None).unwrap();
    assert!(
        book.changes(owner, Some(&start.next))
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(book.count(other).unwrap(), 0);
    refused(book.get(other, id(1)));
    assert!(book.resolve(other, &home, None).unwrap().is_empty());
}

/// Writing, on an empty book.
pub fn write(book: &mut impl BookWrite, owner: Owner) {
    for card in seed() {
        book.create(owner, card).unwrap();
    }
    refused(book.create(owner, seed().remove(0)));
    let cursor = book.changes(owner, None).unwrap().next;
    let (bert, clara) = (
        book.get(owner, id(2)).unwrap(),
        book.get(owner, id(3)).unwrap(),
    );
    book.merge(owner, id(2), id(3)).unwrap();
    assert_eq!(book.count(owner).unwrap(), 2);
    assert_eq!(
        book.get(owner, id(3)).unwrap().id,
        id(2),
        "the old id answers"
    );
    let merged = book.get(owner, id(2)).unwrap();
    assert!(crate::holds(&merged.card, "clara") && crate::holds(&merged.card, "bert"));
    let changes = book.changes(owner, Some(&cursor)).unwrap().items;
    assert!(
        changes
            .iter()
            .any(|c| c.how == Open::Known(How::Merged) && c.into == Some(id(2).into()))
    );
    refused(book.merge(owner, id(2), id(3)));
    // merged again into a third: both old ids answer, and each splits off on its own
    book.merge(owner, id(1), id(2)).unwrap();
    assert_eq!(book.get(owner, id(3)).unwrap().id, id(1));
    let read = book.get(owner, id(1)).unwrap();
    let mut grown = read.card.clone();
    grown["titles"] = json!({"t1": {"name": "added later"}});
    let now = book
        .change(owner, id(1), &read.version, grown.clone())
        .unwrap();
    assert_ne!(now, read.version);
    assert_eq!(book.get(owner, id(1)).unwrap().version, now);
    grown["titles"] = json!({"t1": {"name": "from a stale reader"}});
    let stale = book.change(owner, id(1), &read.version, grown);
    assert_eq!(
        stale.expect_err("must be refused"),
        Refusal::conflict("the card changed since it was read")
    );
    book.split(owner, id(3)).unwrap();
    book.split(owner, id(2)).unwrap();
    assert_eq!(book.count(owner).unwrap(), 3);
    assert_eq!(book.get(owner, id(2)).unwrap(), bert);
    assert_eq!(book.get(owner, id(3)).unwrap(), clara);
    let anna = book.get(owner, id(1)).unwrap().card;
    assert!(
        !crate::holds(&anna, "muster") && !crate::holds(&anna, "home@"),
        "{anna}"
    );
    assert!(
        crate::holds(&anna, "added later"),
        "a later change survives a split"
    );
    refused(book.split(owner, id(1)));
}

/// A reader of the [`seed`] finds by id what was added elsewhere after its first look-up by id.
/// `elsewhere` adds the card with id 4.
pub fn fresh<B: Book>(book: &mut B, owner: Owner, elsewhere: impl FnOnce(&mut B)) {
    book.get(owner, id(3)).unwrap();
    refused(book.get(owner, id(4)));
    elsewhere(book);
    assert_eq!(book.get(owner, id(4)).unwrap().id, id(4));
}
