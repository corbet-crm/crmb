//! A card taken apart into fields, each with where it came from, and put together again. Joining and
//! merging are one thing: the fields of several cards, equal ones once. Nothing is dropped: a second value
//! of a single-valued member stays in the field list.

use serde_json::{Map, Value, json};

/// JSContact members whose value is a map of entries (RFC 9553): they are joined entry by entry.
const MAPS: [&str; 17] = [
    "personalInfo",
    "nicknames",
    "organizations",
    "titles",
    "emails",
    "onlineServices",
    "phones",
    "preferredLanguages",
    "calendars",
    "schedulingAddresses",
    "addresses",
    "cryptoKeys",
    "directories",
    "links",
    "media",
    "anniversaries",
    "notes",
];
/// Maps whose keys are meaningful themselves (keyword, uid): joined by key.
const SETS: [&str; 3] = ["keywords", "members", "relatedTo"];
/// The other JSContact members.
const SINGLE: [&str; 11] = [
    "@type",
    "version",
    "uid",
    "kind",
    "name",
    "speakToAs",
    "localizations",
    "addressBookIds",
    "created",
    "updated",
    "prodId",
];
/// Members that are objects of which the parts of every card are wanted.
const DEEP: [&str; 3] = ["relatedTo", "localizations", "vCard"];

/// Whether this is a member name of our fixed list; any other is text of whoever wrote the card.
pub fn known(member: &str) -> bool {
    keyed(member) || SINGLE.contains(&member) || member == "vCard"
}

/// Everything of `from` into `into`: objects member by member, lists entry by entry. `false` when two
/// values differ and the first stays.
fn absorb(into: &mut Value, from: &Value) -> bool {
    match (into, from) {
        (Value::Object(a), Value::Object(b)) => b.iter().fold(true, |ok, (k, v)| {
            let same = match a.get_mut(k) {
                Some(have) => absorb(have, v),
                None => {
                    a.insert(k.clone(), v.clone());
                    true
                }
            };
            ok && same
        }),
        (Value::Array(a), Value::Array(b)) => {
            let have: std::collections::HashSet<String> = a.iter().map(Value::to_string).collect();
            a.extend(b.iter().filter(|v| !have.contains(&v.to_string())).cloned());
            true
        }
        (a, b) => a == b,
    }
}

/// One value and every source that has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub member: String,
    /// The key in a map member.
    pub key: Option<String>,
    pub value: Value,
    pub from: Vec<String>,
}

impl Field {
    pub fn json(&self) -> Value {
        json!({"member": self.member, "key": self.key, "value": self.value, "from": self.from})
    }
}

fn keyed(member: &str) -> bool {
    MAPS.contains(&member) || SETS.contains(&member)
}

/// The fields of the cards, in the order given: the first card's values come first.
pub fn join(cards: &[(String, &Value)]) -> Vec<Field> {
    let mut all: Vec<Field> = Vec::new();
    // member and value (and key for sets) to the place in `all`: linear, not every pair
    let mut seen = std::collections::HashMap::<(String, String), usize>::new();
    for (source, card) in cards {
        for (member, value) in card.as_object().into_iter().flatten() {
            let parts: Vec<(Option<&String>, &Value)> = match value.as_object() {
                Some(map) if keyed(member) => map.iter().map(|(k, v)| (Some(k), v)).collect(),
                _ => vec![(None, value)],
            };
            for (key, value) in parts {
                let by_key = if SETS.contains(&member.as_str()) {
                    key.map(String::as_str)
                } else {
                    None
                };
                let id = (member.clone(), format!("{}\0{value}", by_key.unwrap_or("")));
                match seen.get(&id) {
                    Some(&at) => {
                        // the cards come one after the other: this one can only be the last
                        if all[at].from.last() != Some(source) {
                            all[at].from.push(source.clone());
                        }
                    }
                    None => {
                        seen.insert(id, all.len());
                        all.push(Field {
                            member: member.clone(),
                            key: key.cloned(),
                            value: value.clone(),
                            from: vec![source.clone()],
                        });
                    }
                }
            }
        }
    }
    all
}

/// Under this key, or the next one that is free. `tried` remembers the last number of each key, so that
/// thousands of entries under one key take no quadratic time.
fn insert_free(
    map: &mut Map<String, Value>,
    member: &str,
    key: &str,
    value: Value,
    tried: &mut std::collections::HashMap<(String, String), usize>,
) {
    let mut free = key.to_owned();
    if map.contains_key(key) {
        let n = tried
            .entry((member.to_owned(), key.to_owned()))
            .or_insert(1);
        while map.contains_key(&free) {
            *n += 1;
            free = format!("{key}-{n}");
        }
    }
    map.insert(free, value);
}

/// The card of these fields, and the members where sources disagree (the first value is in the card).
pub fn build(fields: &[Field]) -> (Value, Vec<String>) {
    let mut card = Map::new();
    let mut conflicts = Vec::new();
    let mut others = Vec::new();
    let mut tried = std::collections::HashMap::new();
    let mut note = |m: &str| {
        if !conflicts.iter().any(|c| c == m) {
            conflicts.push(m.to_owned());
        }
    };
    for field in fields {
        if let Some(key) = &field.key {
            let map = card
                .entry(field.member.clone())
                .or_insert_with(|| json!({}));
            let Some(map) = map.as_object_mut() else {
                note(&field.member);
                continue;
            };
            if SETS.contains(&field.member.as_str()) {
                match map.get_mut(key) {
                    Some(have) => {
                        if !absorb(have, &field.value) {
                            note(&field.member);
                        }
                    }
                    None => {
                        map.insert(key.clone(), field.value.clone());
                    }
                }
            } else {
                insert_free(map, &field.member, key, field.value.clone(), &mut tried);
            }
        } else if !card.contains_key(&field.member) {
            card.insert(field.member.clone(), field.value.clone());
        } else if DEEP.contains(&field.member.as_str()) {
            let same = card
                .get_mut(&field.member)
                .is_some_and(|have| absorb(have, &field.value));
            if !same {
                note(&field.member);
            }
        } else if !matches!(
            field.member.as_str(),
            "uid" | "created" | "updated" | "prodId" | "@type" | "version" | "addressBookIds"
        ) {
            note(&field.member);
            if field.member == "name" {
                others.extend(crate::name_of(&field.value));
            }
        }
    }
    // another name is still a name the person goes by
    let written = card.get("name").and_then(crate::name_of);
    for other in others.into_iter().filter(|o| Some(o) != written.as_ref()) {
        let map = card.entry("nicknames").or_insert_with(|| json!({}));
        if let Some(map) = map.as_object_mut() {
            insert_free(map, "nicknames", "also", json!({"name": other}), &mut tried);
        }
    }
    (Value::Object(card), conflicts)
}

/// `current` without what only `gone` brought: what `before` had too, or what was added later, stays.
pub fn without(current: &Value, gone: &Value, before: &Value) -> Value {
    let here = |fields: &[Field], f: &Field| {
        fields
            .iter()
            .any(|g| g.member == f.member && g.value == f.value)
    };
    let one = |card| join(&[(String::new(), card)]);
    let (mut gone, before_fields) = (one(gone), one(before));
    let as_nickname: Vec<Field> = gone
        .iter()
        .filter(|f| f.member == "name")
        .filter_map(|f| {
            Some(Field {
                member: "nicknames".into(),
                value: json!({"name": crate::name_of(&f.value)?}),
                ..f.clone()
            })
        })
        .collect();
    gone.extend(as_nickname);
    let kept: Vec<Field> = one(current)
        .into_iter()
        .filter(|f| !here(&gone, f) || here(&before_fields, f))
        .collect();
    let (mut card, _) = build(&kept);
    for (member, value) in before.as_object().into_iter().flatten() {
        if card.get(member).is_none() {
            card[member] = value.clone();
        }
    }
    card
}
