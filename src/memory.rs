//! The stand-in: a book in memory, the reference for [`crate::Book`] and [`crate::BookWrite`].

use crate::{
    Address, AnyId, Book, BookWrite, Changes, Cursor, Owner, Page, PageRequest, PersonId, Record,
};
use crate::{Refusal, Result, addresses, fields, fold, holds, paged, person_id};
use crm::page::{Changed, How, Noun, Open};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone)]
struct Absorbed {
    id: PersonId,
    card: Value,
    before: Value,
    /// The absorbed person this one had been merged into before.
    via: Option<PersonId>,
}

#[derive(Default)]
struct Store {
    people: BTreeMap<PersonId, Record>,
    absorbed: BTreeMap<PersonId, Vec<Absorbed>>,
    log: Vec<(PersonId, How, Option<PersonId>)>,
}

impl Store {
    /// The person an id answers as.
    fn now(&self, id: PersonId) -> Result<PersonId> {
        if self.people.contains_key(&id) {
            return Ok(id);
        }
        self.absorbed
            .iter()
            .find(|(_, parts)| parts.iter().any(|p| p.id == id))
            .map(|(into, _)| *into)
            .ok_or_else(|| Refusal::not_found("no such person"))
    }
}

#[derive(Default)]
pub struct Memory {
    stores: BTreeMap<Owner, Store>,
}

impl Memory {
    fn store(&self, owner: Owner) -> Option<&Store> {
        self.stores.get(&owner)
    }

    fn known(&self, owner: Owner) -> Result<&Store> {
        self.store(owner)
            .ok_or_else(|| Refusal::not_found("no such person"))
    }

    /// Puts a card under a given id (for adapters that keep a snapshot).
    pub fn put(&mut self, owner: Owner, id: PersonId, card: Value) {
        let store = self.stores.entry(owner).or_default();
        store.people.insert(id, Record::new(id, card));
        store.log.push((id, How::Changed, None));
    }

    fn records(&self, owner: Owner) -> impl Iterator<Item = &Record> {
        self.store(owner)
            .into_iter()
            .flat_map(|s| s.people.values())
    }
}

impl Book for Memory {
    fn get(&self, owner: Owner, id: PersonId) -> Result<Record> {
        let store = self.known(owner)?;
        Ok(store.people[&store.now(id)?].clone())
    }

    fn resolve(
        &self,
        owner: Owner,
        address: &Address,
        country: Option<&str>,
    ) -> Result<Vec<PersonId>> {
        // the local part of an address is compared without case here: a lookup, not a merge
        let same = |a: &Address| a.as_str().eq_ignore_ascii_case(address.as_str());
        Ok(self
            .records(owner)
            .filter(|r| addresses(&r.card, country).iter().any(same))
            .map(|r| r.id)
            .collect())
    }

    fn page(&self, owner: Owner, page: &PageRequest) -> Result<Page<Record>> {
        paged(self.records(owner), page)
    }

    fn search(&self, owner: Owner, text: &str, page: &PageRequest) -> Result<Page<Record>> {
        let needle = fold(text);
        paged(
            self.records(owner).filter(|r| holds(&r.card, &needle)),
            page,
        )
    }

    fn count(&self, owner: Owner) -> Result<usize> {
        Ok(self.records(owner).count())
    }

    fn changes(&self, owner: Owner, since: Option<&Cursor>) -> Result<Changes> {
        let log = self.store(owner).map_or(&[][..], |s| &s.log);
        let from: usize = match since {
            None => 0,
            Some(c) => c
                .as_str()
                .parse()
                .ok()
                .filter(|n| *n <= log.len())
                .ok_or_else(|| Refusal::invalid("cursor"))?,
        };
        let mut latest = BTreeMap::new();
        for (at, (id, how, into)) in log.iter().enumerate().skip(from) {
            latest.insert(*id, (at, *how, *into));
        }
        let mut rows: Vec<_> = latest.into_iter().collect();
        rows.sort_by_key(|(_, (at, ..))| *at);
        let items = rows
            .into_iter()
            .map(|(id, (_, how, into))| Changed {
                noun: Open::Known(Noun::Person),
                id: AnyId::from(id),
                how: how.into(),
                into: into.map(AnyId::from),
            })
            .collect();
        Ok(Changes {
            items,
            next: Cursor::new(log.len().to_string()),
            more: false,
        })
    }
}

fn object(card: Value) -> Result<Value> {
    if card.is_object() {
        Ok(card)
    } else {
        Err(Refusal::invalid("a card is a JSON object"))
    }
}

impl BookWrite for Memory {
    fn create(&mut self, owner: Owner, card: Value) -> Result<PersonId> {
        let mut card = object(card)?;
        let id = match card["uid"].as_str() {
            Some(uid) => person_id(&serde_json::to_string(&owner).unwrap_or_default(), uid),
            None => {
                let id = PersonId::mint()?;
                card["uid"] = json!(format!("urn:uuid:{id}"));
                id
            }
        };
        if self.store(owner).is_some_and(|s| s.now(id).is_ok()) {
            return Err(Refusal::conflict("a card with this uid is there"));
        }
        self.put(owner, id, card);
        Ok(id)
    }

    fn change(
        &mut self,
        owner: Owner,
        id: PersonId,
        expected: &str,
        card: Value,
    ) -> Result<String> {
        let now = self.get(owner, id)?;
        if now.version != expected {
            return Err(Refusal::conflict("the card changed since it was read"));
        }
        let mut card = object(card)?;
        card["uid"] = now.card["uid"].clone();
        self.put(owner, now.id, card);
        Ok(self.get(owner, now.id)?.version)
    }

    fn merge(&mut self, owner: Owner, into: PersonId, from: PersonId) -> Result<()> {
        let store = self
            .stores
            .get_mut(&owner)
            .ok_or_else(|| Refusal::not_found("no such person"))?;
        let (into, from) = (store.now(into)?, store.now(from)?);
        if into == from {
            return Err(Refusal::conflict("they are one person already"));
        }
        let gone = store
            .people
            .remove(&from)
            .ok_or_else(|| Refusal::not_found("no such person"))?;
        let parts = store.absorbed.remove(&from).unwrap_or_default();
        let target = store
            .people
            .get_mut(&into)
            .ok_or_else(|| Refusal::not_found("no such person"))?;
        let before = target.card.clone();
        *target = Record::new(
            into,
            fields::build(&fields::join(&[
                (into.to_string(), &before),
                (from.to_string(), &gone.card),
            ]))
            .0,
        );
        let list = store.absorbed.entry(into).or_default();
        list.push(Absorbed {
            id: from,
            card: gone.card,
            before,
            via: None,
        });
        list.extend(parts.into_iter().map(|p| Absorbed {
            via: p.via.or(Some(from)),
            ..p
        }));
        store.log.push((into, How::Changed, None));
        store.log.push((from, How::Merged, Some(into)));
        Ok(())
    }

    fn split(&mut self, owner: Owner, merged: PersonId) -> Result<()> {
        let store = self
            .stores
            .get_mut(&owner)
            .ok_or_else(|| Refusal::not_found("no such person"))?;
        let into = store.now(merged)?;
        if into == merged {
            return Err(Refusal::conflict("this id was not merged"));
        }
        let list = store.absorbed.entry(into).or_default();
        let at = list
            .iter()
            .position(|p| p.id == merged)
            .ok_or_else(|| Refusal::not_found("no such person"))?;
        let part = list.remove(at);
        // those that had come with it go with it
        let mut along = vec![merged];
        let mut own = Vec::new();
        while let Some(i) = list
            .iter()
            .position(|p| p.via.is_some_and(|v| along.contains(&v)))
        {
            let mut child = list.remove(i);
            along.push(child.id);
            child.via = child.via.filter(|v| *v != merged);
            own.push(child);
        }
        // and it leaves the cards of those it had come with
        let mut via = part.via;
        while let Some(parent) = via {
            let Some(p) = list.iter_mut().find(|p| p.id == parent) else {
                break;
            };
            p.card = fields::without(&p.card, &part.card, &part.before);
            via = p.via;
        }
        let target = store
            .people
            .get_mut(&into)
            .ok_or_else(|| Refusal::not_found("no such person"))?;
        *target = Record::new(
            into,
            fields::without(&target.card, &part.card, &part.before),
        );
        store.people.insert(merged, Record::new(merged, part.card));
        if !own.is_empty() {
            store.absorbed.insert(merged, own);
        }
        store.log.push((into, How::Changed, None));
        store.log.push((merged, How::Changed, None));
        Ok(())
    }
}
