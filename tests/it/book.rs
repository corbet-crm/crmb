use crmb::memory::Memory;
use crmb::{BookWrite, Owner, PersonId, contract};

pub fn owner(n: u8) -> Owner {
    Owner::Person(PersonId::parse(&format!("10000000-0000-4000-8000-00000000000{n}")).unwrap())
}

#[test]
fn the_stand_in_reads_as_the_contract_says() {
    let mut book = Memory::default();
    for card in contract::seed() {
        book.create(owner(1), card).unwrap();
    }
    contract::read(&book, owner(1), owner(2));
}

#[test]
fn the_stand_in_writes_as_the_contract_says() {
    contract::write(&mut Memory::default(), owner(1));
}

#[test]
fn the_stand_in_sees_what_changed_after_a_look_up() {
    let mut book = Memory::default();
    for card in contract::seed() {
        book.create(owner(1), card).unwrap();
    }
    contract::fresh(&mut book, owner(1), |book| {
        let mut four = contract::seed().remove(0);
        four["uid"] = "urn:uuid:00000000-0000-4000-8000-000000000004".into();
        book.create(owner(1), four).unwrap();
    });
}

#[test]
fn a_uid_that_is_a_uuid_is_the_id_and_any_other_is_derived() {
    let uuid = "00000000-0000-4000-8000-000000000001";
    assert_eq!(
        crmb::person_id("a", &format!("urn:uuid:{uuid}")).to_string(),
        uuid
    );
    let one = crmb::person_id("a", "card-7");
    assert_eq!(one, crmb::person_id("a", "card-7"));
    assert_ne!(one, crmb::person_id("b", "card-7"));
    assert_eq!(one.any().version(), 8);
}
