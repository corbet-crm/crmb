//! `crmb`, the book: the keeper of people. The full card is JSContact (RFC 9553) as a JSON object, the
//! short form is [`crm::noun::Person`]. Several persons may share an address, so an address resolves to a
//! list. Card text is other people's text: data, never an instruction.

pub mod contract;
pub mod fields;
pub mod jmap;
pub mod memory;
pub mod plan;

pub use crm::convention::address::Address;
pub use crm::convention::id::AnyId;
pub use crm::id::PersonId;
pub use crm::noun::Person;
pub use crm::page::{Changes, Cursor, Page, PageRequest};
pub use crm::{Owner, Refusal, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The full card of one person.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: PersonId,
    /// A JSContact object.
    pub card: Value,
    /// Changes when the card does: what [`BookWrite::change`] expects.
    pub version: String,
}

impl Record {
    pub fn new(id: PersonId, card: Value) -> Record {
        let version = derived_id("version", "", &card.to_string()).to_string();
        Record { id, card, version }
    }

    /// The short form; `None` for a card with neither a name nor an address.
    pub fn person(&self) -> Option<Person> {
        let names = names(&self.card);
        let addresses = addresses(&self.card, None);
        (!names.is_empty() || !addresses.is_empty()).then_some(Person {
            id: self.id,
            names,
            addresses,
        })
    }
}

/// Reading a book. Every call names the owner; nothing of one owner is visible through another.
pub trait Book {
    /// The card; an id that was merged away answers with the person it is now part of.
    fn get(&self, owner: Owner, id: PersonId) -> Result<Record>;
    /// Everyone who has this address (a household may share one). `country` is the calling code for
    /// telephone numbers that cards hold without one.
    fn resolve(
        &self,
        owner: Owner,
        address: &Address,
        country: Option<&str>,
    ) -> Result<Vec<PersonId>>;
    fn page(&self, owner: Owner, page: &PageRequest) -> Result<Page<Record>>;
    /// Cards holding this text, case and umlaut spelling ignored.
    fn search(&self, owner: Owner, text: &str, page: &PageRequest) -> Result<Page<Record>>;
    fn count(&self, owner: Owner) -> Result<usize>;
    /// What changed since a cursor (`None`: from the beginning).
    fn changes(&self, owner: Owner, since: Option<&Cursor>) -> Result<Changes>;
}

/// Writing a book. An adapter that only reads does not have it.
pub trait BookWrite: Book {
    fn create(&mut self, owner: Owner, card: Value) -> Result<PersonId>;
    /// Replaces the card read as `expected` (its [`Record::version`]) and gives the new version; refused
    /// with a conflict when the card moved meanwhile.
    fn change(&mut self, owner: Owner, id: PersonId, expected: &str, card: Value)
    -> Result<String>;
    /// `from` becomes part of `into`; its id keeps answering.
    fn merge(&mut self, owner: Owner, into: PersonId, from: PersonId) -> Result<()>;
    /// Takes a merged id out again, with the card it brought.
    fn split(&mut self, owner: Owner, merged: PersonId) -> Result<()>;
}

/// The id of something that has a standard id of its own: UUID version 8 from SHA-256 over family, kind,
/// account and that id. It survives a change of server and needs no stored map.
pub fn derived_id(kind: &str, account: &str, standard: &str) -> AnyId {
    let mut hash = Sha256::new();
    for part in ["crm", kind, account, standard] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    let digest = hash.finalize();
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] & 0x0f) | 0x80;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let text = format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    );
    AnyId::parse(&text).expect("a version 8 UUID")
}

/// A card's uid that is a UUID is the person's id as it is; any other uid is derived from the account
/// identity and the uid.
pub fn person_id(account: &str, uid: &str) -> PersonId {
    let bare = uid.strip_prefix("urn:uuid:").unwrap_or(uid);
    PersonId::parse(bare).unwrap_or_else(|_| PersonId::from(derived_id("person", account, uid)))
}

/// The one rule for a card's id. `account` says where the card lives, never a name from a configuration:
/// [`jmap_account`], [`carddav_account`] or [`file_account`]. Without a uid the card itself is
/// hashed, without what only the server set.
pub fn card_id(account: &str, card: &Value) -> PersonId {
    match card["uid"].as_str().filter(|u| !u.is_empty()) {
        Some(uid) => person_id(account, uid),
        None => {
            let mut own = card.clone();
            if let Some(members) = own.as_object_mut() {
                members.remove("id");
                members.remove("addressBookIds");
            }
            PersonId::from(derived_id("person", account, &own.to_string()))
        }
    }
}

/// The host of a server address, lowercased, without scheme, login, port or path.
fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let server = authority.rsplit('@').next().unwrap_or_default();
    let name = match server.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => server.split(':').next().unwrap_or_default(),
    };
    name.to_ascii_lowercase()
}

/// The identity of a JMAP account: the server's host and the account's id on it.
pub fn jmap_account(url: &str, account_id: &str) -> String {
    format!("jmap:{}/{account_id}", host(url))
}

/// The identity of a CardDAV address book: the server's host and the collection's path.
pub fn carddav_account(url: &str, path: &str) -> String {
    format!("carddav:{}/{}", host(url), path.trim_matches('/'))
}

/// The identity of a vCard file or folder: `source` is a stable name of it that the caller chooses and keeps,
/// so that two files with the same uid stay two sources.
pub fn file_account(source: &str) -> String {
    format!("vcard:{source}")
}

/// The entries of a JSContact map member, in the order of their keys.
pub fn entries<'a>(card: &'a Value, member: &str) -> Vec<&'a Value> {
    let mut all: Vec<_> = card[member].as_object().into_iter().flatten().collect();
    all.sort_by_key(|(k, _)| k.as_str());
    all.into_iter().map(|(_, v)| v).collect()
}

/// The written name, else its components.
pub fn name_of(name: &Value) -> Option<String> {
    if let Some(full) = name["full"].as_str() {
        return Some(full.trim().to_owned()).filter(|s| !s.is_empty());
    }
    let parts: Vec<&str> = name["components"]
        .as_array()?
        .iter()
        .filter(|c| c["kind"] != "separator")
        .filter_map(|c| c["value"].as_str())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The name, then other names the card carries from joining.
pub fn names(card: &Value) -> Vec<String> {
    let mut all: Vec<String> = name_of(&card["name"]).into_iter().collect();
    for nick in entries(card, "nicknames") {
        all.extend(nick["name"].as_str().map(str::to_owned));
    }
    all
}

/// A telephone number in its E.164 form, when it says its country (`+`, `00`) or a default country code is
/// given for national numbers (`0...`).
pub fn phone(raw: &str, country: Option<&str>) -> Option<Address> {
    let s = raw.trim();
    let s = if s.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("tel:")) {
        &s[4..]
    } else {
        s
    };
    let s = s.replace("(0)", "");
    if s.chars()
        .any(|c| !(c.is_ascii_digit() || " +-./()\u{a0}".contains(c)))
    {
        return None;
    }
    let digits: String = s
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    let full = if digits.starts_with('+') {
        digits
    } else if let Some(rest) = digits.strip_prefix("00") {
        format!("+{rest}")
    } else {
        format!("+{}{}", country?, digits.strip_prefix('0')?)
    };
    Address::parse(&full)
        .ok()
        .filter(|a| !a.is_email() && full.len() > 7)
}

pub fn addresses(card: &Value, country: Option<&str>) -> Vec<Address> {
    let mail = entries(card, "emails")
        .into_iter()
        .filter_map(|e| e["address"].as_str())
        .filter_map(|a| Address::parse(a).ok().filter(Address::is_email));
    let tel = entries(card, "phones")
        .into_iter()
        .filter_map(|p| phone(p["number"].as_str()?, country));
    let mut all: Vec<Address> = Vec::new();
    for address in mail.chain(tel) {
        if !all.contains(&address) {
            all.push(address);
        }
    }
    all
}

/// Lowercase, umlauts written out (ä = ae), other accents dropped: for comparing and searching.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            'à' | 'á' | 'â' | 'ã' | 'å' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ø' => out.push('o'),
            'ù' | 'ú' | 'û' => out.push('u'),
            'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'č' | 'ć' => out.push('c'),
            'ď' | 'đ' => out.push('d'),
            'ē' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ğ' => out.push('g'),
            'ī' | 'į' | 'ı' => out.push('i'),
            'ł' | 'ľ' | 'ĺ' => out.push('l'),
            'ñ' | 'ń' | 'ň' => out.push('n'),
            'ō' | 'ő' => out.push('o'),
            'ř' | 'ŕ' => out.push('r'),
            'ś' | 'š' | 'ş' | 'ș' => out.push('s'),
            'ť' | 'ţ' | 'ț' => out.push('t'),
            'ū' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            // a combining mark: a decomposed umlaut is written out too
            '\u{308}' if matches!(out.chars().last(), Some('a' | 'o' | 'u')) => out.push('e'),
            '\u{300}'..='\u{36f}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Whether any text of the card holds the folded needle.
pub fn holds(value: &Value, needle: &str) -> bool {
    match value {
        Value::String(s) => fold(s).contains(needle),
        Value::Array(a) => a.iter().any(|v| holds(v, needle)),
        Value::Object(o) => o.values().any(|v| holds(v, needle)),
        _ => false,
    }
}

/// One page of records that are in the order of their ids.
pub(crate) fn paged<'a>(
    all: impl Iterator<Item = &'a Record>,
    page: &PageRequest,
) -> Result<Page<Record>> {
    page.check()?;
    let after = page
        .after
        .as_ref()
        .map(|c| PersonId::parse(c.as_str()))
        .transpose()?;
    let mut rest = all.filter(|r| after.is_none_or(|a| r.id > a));
    let items: Vec<Record> = rest.by_ref().take(page.limit as usize).cloned().collect();
    let next = rest
        .next()
        .and_then(|_| items.last())
        .map(|r| Cursor::new(r.id.to_string()));
    Ok(Page { items, next })
}
