//! Reading a book over JMAP for Contacts (RFC 9610). Nothing here writes: the client is read-only.

use crate::{
    Address, AnyId, Book, Changes, Cursor, Owner, Page, PageRequest, PersonId, Record, Refusal,
    Result,
};
use crate::{addresses, card_id, jmap_account};
use cmll::{AccountId, Call, Client, capability};
use crm::page::{Changed, How, Noun, Open};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;

const TYPE: &str = "ContactCard";

pub struct JmapBook {
    client: Client,
    account: AccountId,
    /// The account's identity, part of derived ids.
    identity: String,
    owner: Owner,
    /// The server's state and, at it, person to server id: ids are computed, not stored.
    index: RefCell<Option<(String, HashMap<PersonId, String>)>>,
    /// Server id to person of every card ever indexed, to name the removed ones.
    seen: RefCell<HashMap<String, PersonId>>,
}

fn failed(e: cmll::Error) -> Refusal {
    Refusal::unavailable(e.to_string())
}

impl JmapBook {
    /// `url` is the address the client was connected to: its host is part of derived ids.
    pub fn new(client: Client, url: &str, account_name: &str, owner: Owner) -> Result<JmapBook> {
        let client = client.read_only();
        let account = client.account(account_name).map_err(failed)?;
        Ok(JmapBook {
            client,
            identity: jmap_account(url, account.as_str()),
            account,
            owner,
            index: RefCell::new(None),
            seen: RefCell::new(HashMap::new()),
        })
    }

    /// Where this book lives, as [`crate::jmap_account`] writes it.
    pub fn identity(&self) -> &str {
        &self.identity
    }

    /// The server's state of the cards: equal means nothing changed.
    pub fn state(&self) -> Result<String> {
        Ok(self
            .client
            .get(&self.account, TYPE, &[], &["id"])
            .map_err(failed)?
            .state)
    }

    /// Cards without a uid are told apart by their whole text: ask for whole cards, not for a few members.
    fn record(&self, mut card: Value) -> Record {
        if let Some(members) = card.as_object_mut() {
            members.remove("id");
        }
        Record::new(card_id(&self.identity, &card), card)
    }

    /// One request: the query and the cards it found.
    fn query(&self, filter: Value, position: usize, limit: usize) -> Result<(Vec<Value>, usize)> {
        let mut args = json!({"accountId": self.account.as_str(), "position": position, "limit": limit,
                              "calculateTotal": true});
        if !filter.is_null() {
            args["filter"] = filter;
        }
        let get = json!({"accountId": self.account.as_str(),
                         "#ids": {"resultOf": "q", "name": "ContactCard/query", "path": "/ids"}});
        let calls = [
            Call::new("ContactCard/query", args, "q"),
            Call::new("ContactCard/get", get, "g"),
        ];
        let answers = self
            .client
            .call(&[capability::CORE, capability::CONTACTS], &calls)
            .map_err(failed)?;
        let of = |id: &str| {
            let answer = answers.iter().find(|a| a.id() == id);
            answer
                .ok_or_else(|| Refusal::unavailable("a question was left unanswered"))?
                .result()
                .map_err(failed)
        };
        let total = of("q")?["total"].as_u64().unwrap_or(0) as usize;
        Ok((
            of("g")?["list"].as_array().cloned().unwrap_or_default(),
            total,
        ))
    }

    fn listed(&self, filter: Value, page: &PageRequest) -> Result<Page<Record>> {
        page.check()?;
        let position: usize = match &page.after {
            Some(c) => c.as_str().parse().map_err(|_| Refusal::invalid("cursor"))?,
            None => 0,
        };
        let limit = (page.limit as usize).min(self.client.limits().max_objects_in_get);
        let (cards, total) = self.query(filter, position, limit)?;
        let next = position + cards.len();
        let next = (!cards.is_empty() && next < total).then(|| Cursor::new(next.to_string()));
        Ok(Page {
            items: cards.into_iter().map(|c| self.record(c)).collect(),
            next,
        })
    }

    /// Every card with these properties.
    fn all(&self, properties: &[&str]) -> Result<Vec<Value>> {
        Ok(self
            .client
            .get_all(&self.account, TYPE, properties)
            .map_err(failed)?
            .list)
    }

    /// Server id and person id of cards listed with `id` and `uid` only. A card without uid is read whole.
    fn identities(&self, mut cards: Vec<Value>) -> Result<Vec<(String, PersonId)>> {
        let bare: Vec<String> = cards
            .iter()
            .filter(|c| c["uid"].as_str().is_none_or(str::is_empty))
            .filter_map(|c| c["id"].as_str().map(str::to_owned))
            .collect();
        if !bare.is_empty() {
            cards.retain(|c| c["uid"].as_str().is_some_and(|u| !u.is_empty()));
            let whole = self
                .client
                .get(&self.account, TYPE, &bare, &[])
                .map_err(failed)?;
            cards.extend(whole.list);
        }
        let found: Vec<(String, PersonId)> = cards
            .into_iter()
            .filter_map(|c| {
                let server = c["id"].as_str()?.to_owned();
                Some((server, self.record(c).id))
            })
            .collect();
        self.seen.borrow_mut().extend(found.iter().cloned());
        Ok(found)
    }

    fn server_id(&self, id: PersonId) -> Result<String> {
        // the state first: what changes while the cards are read is read again the next time
        let state = self.state()?;
        let mut index = self.index.borrow_mut();
        if index.as_ref().is_none_or(|(at, _)| *at != state) {
            let map = self
                .identities(self.all(&["id", "uid"])?)?
                .into_iter()
                .map(|(server, id)| (id, server))
                .collect();
            *index = Some((state, map));
        }
        index
            .as_ref()
            .and_then(|(_, m)| m.get(&id).cloned())
            .ok_or_else(|| Refusal::not_found("no such person"))
    }
}

impl Book for JmapBook {
    fn get(&self, owner: Owner, id: PersonId) -> Result<Record> {
        if owner != self.owner {
            return Err(Refusal::not_found("no such person"));
        }
        let server = self.server_id(id)?;
        let got = self
            .client
            .get(&self.account, TYPE, &[server], &[])
            .map_err(failed)?;
        got.list
            .into_iter()
            .next()
            .map(|c| self.record(c))
            .ok_or_else(|| Refusal::not_found("no such person"))
    }

    fn resolve(
        &self,
        owner: Owner,
        address: &Address,
        country: Option<&str>,
    ) -> Result<Vec<PersonId>> {
        if owner != self.owner {
            return Ok(Vec::new());
        }
        // the server matches words, and a number only as written: every find is checked, numbers are
        // compared here in their normal form
        let cards = if address.is_email() {
            self.query(
                json!({"email": address.as_str()}),
                0,
                self.client.limits().max_objects_in_get,
            )?
            .0
        } else {
            self.all(&[])?
        };
        let same = |a: &Address| a.as_str().eq_ignore_ascii_case(address.as_str());
        Ok(cards
            .into_iter()
            .map(|c| self.record(c))
            .filter(|r| addresses(&r.card, country).iter().any(same))
            .map(|r| r.id)
            .collect())
    }

    fn page(&self, owner: Owner, page: &PageRequest) -> Result<Page<Record>> {
        page.check()?;
        if owner != self.owner {
            return Ok(Page {
                items: Vec::new(),
                next: None,
            });
        }
        self.listed(Value::Null, page)
    }

    fn search(&self, owner: Owner, text: &str, page: &PageRequest) -> Result<Page<Record>> {
        page.check()?;
        if owner != self.owner {
            return Ok(Page {
                items: Vec::new(),
                next: None,
            });
        }
        self.listed(json!({"text": text}), page)
    }

    fn count(&self, owner: Owner) -> Result<usize> {
        if owner != self.owner {
            return Ok(0);
        }
        Ok(self.query(Value::Null, 0, 1)?.1)
    }

    fn changes(&self, owner: Owner, since: Option<&Cursor>) -> Result<Changes> {
        let changed = |id: PersonId, how: How| Changed {
            noun: Open::Known(Noun::Person),
            id: AnyId::from(id),
            how: how.into(),
            into: None,
        };
        if owner != self.owner {
            return Ok(Changes {
                items: Vec::new(),
                next: Cursor::new(""),
                more: false,
            });
        }
        let Some(since) = since else {
            let got = self
                .client
                .get(&self.account, TYPE, &[], &["id"])
                .map_err(failed)?;
            let items = self
                .identities(self.all(&["id", "uid"])?)?
                .into_iter()
                .map(|(_, id)| changed(id, How::Changed))
                .collect();
            return Ok(Changes {
                items,
                next: Cursor::new(got.state),
                more: false,
            });
        };
        let delta = self
            .client
            .changes(&self.account, TYPE, since.as_str())
            .map_err(failed)?;
        let ids: Vec<String> = delta
            .created
            .iter()
            .chain(&delta.updated)
            .cloned()
            .collect();
        let mut items = Vec::new();
        if !ids.is_empty() {
            let got = self
                .client
                .get(&self.account, TYPE, &ids, &["id", "uid"])
                .map_err(failed)?;
            items.extend(
                self.identities(got.list)?
                    .into_iter()
                    .map(|(_, id)| changed(id, How::Changed)),
            );
        }
        for server in &delta.destroyed {
            let Some(id) = self.seen.borrow().get(server).copied() else {
                return Err(Refusal::conflict(
                    "a card this reader never saw is gone: read everything again",
                ));
            };
            items.push(changed(id, How::Removed));
        }
        Ok(Changes {
            items,
            next: Cursor::new(delta.new_state),
            more: false,
        })
    }
}
