//! From several books one proposed book. Joining the wrong two people is worse than leaving two cards
//! apart, so everything doubtful is a suggestion, and every join says what it was based on. Nothing is
//! written to any book.
//!
//! Two cards are never one person when their names contradict, when marks tell the names apart, when one is
//! the card of an organisation and the other of a person, when a word telling generations apart
//! (junior, senior, II, III) is on one side only or differs, when they state different birthdays (with or
//! without a year), genders or kinds, or, with only a surname left, different titles (Herr, Frau). Otherwise:
//!
//! * an equal uid joins them; a uid that is not a UUID counts only inside its own account;
//! * the same words in another order join only by an equal UUID uid, or when both cards state given name
//!   and surname as components and these are equal;
//! * one letter before a surname may be a title (`M.`): against a full given name it joins only on a mail
//!   address that is clearly of one person, not of the surname alone;
//! * equal full names (two words or more) with an equal mail address join, whatever else is on that mailbox;
//! * an equal personal mail address joins names of two words or more when one is part of the other or has an
//!   initial; a single word joins only the same single word;
//! * equal full names with an equal telephone number join (`weak`), unless both have mail addresses and
//!   share none;
//! * a card without a name joins only by uid, or by a mail address that belongs to exactly one other
//!   person;
//! * a card that would fit two people who contradict each other joins neither, however many cards lie
//!   between;
//! * a role address (info@, office@, ...) and a mail address on cards with contradicting names join
//!   only equal full names.
//!
//! The order of books and cards decides only which card gives the preferred name (and the label of two
//! cards of one book with one uid).

use crate::fields::{self, Field};
use crate::{Address, AnyId, PersonId, addresses, card_id, derived_id, entries, fold, name_of};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write;

pub struct SourceBook {
    /// What the book is called, for people to read.
    pub name: String,
    /// The stable identity of the source, given by the caller and part of derived ids: [`crate::jmap_account`],
    /// [`crate::carddav_account`] or [`crate::file_account`]. Left empty, the name stands in for it.
    pub account: String,
    pub cards: Vec<Packed>,
}

impl SourceBook {
    /// Takes the cards one at a time: handed an iterator that reads them, they are never all held as
    /// parsed JSON, which is many times their text.
    pub fn new(
        name: impl Into<String>,
        account: impl Into<String>,
        cards: impl IntoIterator<Item = Value>,
    ) -> SourceBook {
        SourceBook {
            name: name.into(),
            account: account.into(),
            cards: cards.into_iter().map(Packed::from).collect(),
        }
    }
}

/// A card as its JSON text, members in one order. A clone shares the text: a caller that keeps what it has
/// read can plan over it again without holding it twice.
#[derive(Clone)]
pub struct Packed(std::sync::Arc<str>);

impl Packed {
    pub fn value(&self) -> Value {
        serde_json::from_str(&self.0).expect("written by us from a JSON value")
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<Value> for Packed {
    fn from(card: Value) -> Packed {
        Packed(card.to_string().into())
    }
}

/// A telephone number or address on more cards than this is compared by name only, not pair by pair.
const SHARED: usize = 20;

/// Mail addresses of a function or a team, not of one person: the whole local part.
const ROLES: &[&str] = &[
    "accounting",
    "accounts",
    "admin",
    "billing",
    "contact",
    "contacts",
    "hello",
    "home",
    "hr",
    "info",
    "jobs",
    "kontakt",
    "mail",
    "marketing",
    "newsletter",
    "noreply",
    "no-reply",
    "office",
    "post",
    "postmaster",
    "reception",
    "sales",
    "secretariat",
    "sekretariat",
    "service",
    "support",
    "team",
    "webmaster",
];
/// Words of a household mailbox, anywhere in the local part (`family.muster`).
const HOUSEHOLDS: &[&str] = &[
    "family",
    "familie",
    "famille",
    "famiglia",
    "household",
    "haushalt",
];

fn role(address: &str) -> bool {
    let local = address.split(['@', '+']).next().unwrap_or_default();
    let bare = |part: &str| {
        part.trim_end_matches(|c: char| c.is_ascii_digit())
            .to_owned()
    };
    ROLES.contains(&bare(local).as_str())
        || local
            .split(['.', '-', '_'])
            .any(|part| HOUSEHOLDS.contains(&bare(part).as_str()))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Names {
    Equal,
    /// One is part of the other, or has an initial where the other has the word.
    Part,
    Contradict,
}

/// What joining looks at, and nothing else.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Person {
    /// The words of the name, sorted.
    name: Vec<String>,
    /// The words as written, "Last, First" turned round.
    order: Vec<String>,
    generation: BTreeSet<&'static str>,
    birthdays: BTreeSet<(Option<i64>, i64, i64)>,
    gender: Option<String>,
    kind: String,
    /// Herr or Frau, kept only when a single word is left of the name.
    title: Option<bool>,
    /// Given name and surname, when the card states both as components.
    parts: Option<(Vec<String>, Vec<String>)>,
    /// The words with their marks.
    marked: Vec<Marked>,
    /// A card of an organisation without a person's name.
    firm: bool,
}

/// A word letter by letter: the folded letter and what marked it (`\0` for nothing).
type Marked = Vec<(char, char)>;

/// Precomposed letters as base and combining mark; a letter that has no such form stands for its own mark.
const COMPOSED: &[(char, &str)] = &[
    ('\u{300}', "àaèeìiòoùu"),
    ('\u{301}', "áaćcéeíiĺlńnóoŕrśsúuýyźz"),
    ('\u{302}', "âaêeîiôoûu"),
    ('\u{303}', "ãañnõo"),
    ('\u{304}', "āaēeīiōoūu"),
    ('\u{306}', "ăağg"),
    ('\u{307}', "ėeżz"),
    ('\u{308}', "ëeïiÿy"),
    ('\u{30a}', "åaůu"),
    ('\u{30b}', "őoűu"),
    ('\u{30c}', "čcďděeľlňnřršsťtžz"),
    ('\u{326}', "șsțt"),
    ('\u{327}', "çcşsţt"),
    ('\u{328}', "ąaęeįiųu"),
];

/// The words of a name with their marks, split as [`words`] splits. Ä, ö, ü and ß are written out: their
/// transliteration is the same name.
fn marked(text: &str) -> Vec<Marked> {
    let mut letters: Marked = Vec::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if ('\u{300}'..='\u{36f}').contains(&c) {
            if c == '\u{308}' && matches!(letters.last(), Some(('a' | 'o' | 'u', '\0'))) {
                letters.push(('e', '\0'));
            } else if let Some(last) = letters.last_mut() {
                last.1 = c;
            }
            continue;
        }
        let composed = COMPOSED.iter().find_map(|(mark, pairs)| {
            let mut pairs = pairs.chars();
            while let (Some(one), Some(base)) = (pairs.next(), pairs.next()) {
                if one == c {
                    return Some((base, *mark));
                }
            }
            None
        });
        match composed {
            Some(letter) => letters.push(letter),
            None => {
                let folded = fold(c.encode_utf8(&mut [0; 4]));
                let own = matches!(c, 'ø' | 'đ' | 'ł' | 'ı');
                letters.extend(folded.chars().map(|f| (f, if own { c } else { '\0' })));
            }
        }
    }
    letters
        .split(|&(c, _)| between(c))
        .filter(|w| !w.is_empty())
        .map(<[_]>::to_vec)
        .collect()
}

/// Vietnamese, where every mark makes another name. A circumflex alone does not say so: French has it too.
fn tonal(words: &[Marked]) -> bool {
    words.iter().flatten().any(|&(letter, mark)| {
        ('\u{1ea0}'..='\u{1ef9}').contains(&letter)
            || matches!(letter, 'ơ' | 'ư' | 'đ')
            || matches!(mark, 'đ' | '\u{306}' | '\u{309}' | '\u{31b}' | '\u{323}')
    })
}

/// Both names carry marks and a word of both is marked in two ways. A name without any mark says nothing;
/// elsewhere than in Vietnamese a marked letter against a plain one is a way of writing it.
fn marks_differ(a: &Person, b: &Person) -> bool {
    let carries = |p: &Person| {
        p.marked
            .iter()
            .flatten()
            .any(|l| l.1 != '\0' || !l.0.is_ascii())
    };
    if !carries(a) || !carries(b) {
        return false;
    }
    let strict = tonal(&a.marked) || tonal(&b.marked);
    let same_letters = |x: &Marked, y: &Marked| x.iter().map(|l| l.0).eq(y.iter().map(|l| l.0));
    a.marked.iter().any(|x| {
        let mut others = b.marked.iter().filter(|y| same_letters(x, y)).peekable();
        others.peek().is_some()
            && !others.any(|y| {
                x.iter()
                    .zip(y)
                    .all(|(l, r)| l.1 == r.1 || (!strict && (l.1 == '\0' || r.1 == '\0')))
            })
    })
}

/// The same words in another order, without both cards stating that the parts are the same.
fn swapped(a: &Person, b: &Person) -> bool {
    !a.name.is_empty()
        && a.name == b.name
        && a.order != b.order
        && !(a.parts.is_some() && a.parts == b.parts)
}

/// Words that belong to the surname that follows.
const PARTICLES: &[&str] = &[
    "da", "de", "del", "den", "der", "di", "du", "la", "le", "ten", "ter", "van", "von", "zu",
    "zur",
];

/// `short` is one letter and a surname, `full` that surname with a given name beginning with the letter:
/// the surname and the given name.
fn abbreviated<'p>(short: &'p Person, full: &'p Person) -> Option<(String, &'p str)> {
    let (letter, rest) = short.order.split_first()?;
    let surname: Vec<&String> = rest.iter().collect();
    if !initial(letter)
        || surname
            .iter()
            .filter(|w| !PARTICLES.contains(&w.as_str()))
            .count()
            != 1
        || full.order.len() != short.order.len()
        || !surname.iter().all(|w| full.order.contains(w))
    {
        return None;
    }
    let given = full.order.iter().find(|w| !rest.contains(w))?;
    (!initial(given) && given.starts_with(letter.as_str()))
        .then(|| (surname.iter().map(|w| w.as_str()).collect(), given.as_str()))
}

/// Whether a mail address is clearly of the person with this given name: it says more than the surname,
/// or does not say the surname at all.
fn of_one(address: &str, surname: &str, given: &str) -> bool {
    let local: String = fold(address.split(['@', '+']).next().unwrap_or_default())
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect();
    if !local.contains(surname) {
        return true;
    }
    let rest = local.replacen(surname, "", 1);
    rest.contains(given) || (initial(&rest) && given.starts_with(&rest))
}

/// A letter of a script whose names are shortened to their first letter.
fn lettered(c: char) -> bool {
    c.is_alphabetic() && (c < '\u{590}' || ('\u{1e00}'..='\u{1fff}').contains(&c))
}

fn initial(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(lettered) && chars.next().is_none()
}

impl Person {
    /// Two words or more, not counting initials.
    fn full_name(&self) -> bool {
        self.name.iter().filter(|t| !initial(t)).count() > 1
    }
}

/// Between words. Marks of a script (a virama, a vowel sign) are part of their word.
fn between(c: char) -> bool {
    c.is_whitespace()
        || (c.is_ascii() && !c.is_ascii_alphanumeric())
        || matches!(c, '\u{a1}'..='\u{bf}' | '\u{60c}' | '\u{964}' | '\u{2010}'..='\u{206f}'
            | '\u{3000}'..='\u{303f}' | '\u{30fb}' | '\u{ff08}' | '\u{ff09}' | '\u{ff0c}')
}

fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(between)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `sen` and `jun` are surnames too: they tell generations only after two other words.
fn generation(word: &str, others: usize) -> Option<&'static str> {
    match word {
        "jr" | "junior" => Some("junior"),
        "sr" | "senior" => Some("senior"),
        "jun" if others > 1 => Some("junior"),
        "sen" if others > 1 => Some("senior"),
        "ii" => Some("second"),
        "iii" => Some("third"),
        _ => None,
    }
}

fn birthdays(card: &Value) -> BTreeSet<(Option<i64>, i64, i64)> {
    entries(card, "anniversaries")
        .into_iter()
        .filter(|a| a["kind"] == "birth")
        .filter_map(|a| {
            let date = &a["date"];
            if let Some(utc) = date["utc"].as_str() {
                let mut parts = utc.get(..10)?.split('-').map(|p| p.parse().ok());
                return Some((Some(parts.next()??), parts.next()??, parts.next()??));
            }
            Some((
                date["year"].as_i64(),
                date["month"].as_i64()?,
                date["day"].as_i64()?,
            ))
        })
        .collect()
}

/// An explicit gender: vCard GENDER and X-GENDER as the converter keeps them, or the grammatical gender.
fn gender(card: &Value) -> Option<String> {
    let kept = ["properties", "convertedProperties"]
        .iter()
        .filter_map(|m| card["vCard"][m].as_array())
        .flatten()
        .filter(|p| {
            p[0].as_str().is_some_and(|n| {
                n.eq_ignore_ascii_case("gender") || n.eq_ignore_ascii_case("x-gender")
            })
        })
        .filter_map(|p| {
            let value = p[3].as_str().or_else(|| p[3][0].as_str())?;
            Some(value.split(';').next().unwrap_or_default().to_lowercase())
        })
        .find(|v| !v.is_empty());
    let value = kept.or_else(|| {
        card["speakToAs"]["grammaticalGender"]
            .as_str()
            .map(str::to_lowercase)
    })?;
    match value.as_str() {
        "f" | "female" | "feminine" => Some("female".into()),
        "m" | "male" | "masculine" => Some("male".into()),
        "u" | "unknown" => None,
        other => Some(other.into()),
    }
}

fn person(card: &Value) -> Person {
    // a mail address written where the name goes is no name
    let written = name_of(&card["name"])
        .filter(|n| !(n.contains('@') && !n.contains(char::is_whitespace)))
        .unwrap_or_default();
    let marked = marked(&written);
    let turned = match written.split_once(',') {
        Some((last, first)) if !first.contains(',') => format!("{first} {last}"),
        _ => written,
    };
    let mut title = None;
    let mut all = words(&turned);
    all.retain(|w| match w.as_str() {
        "herr" | "herrn" | "mr" | "monsieur" | "signor" | "senor" | "meneer" => {
            title = Some(false);
            false
        }
        "frau" | "mrs" | "ms" | "mme" | "madame" | "mlle" | "mademoiselle" | "signora"
        | "signorina" | "senora" | "senorita" | "mevrouw" => {
            title = Some(true);
            false
        }
        "dr" | "prof" => false,
        _ => true,
    });
    let mut told = BTreeSet::new();
    let count = all.len();
    let order: Vec<String> = all
        .into_iter()
        .filter(|w| match generation(w, count.saturating_sub(1)) {
            // the generation is compared by itself: "Jr" and "junior" are one name
            Some(g) => {
                told.insert(g);
                false
            }
            None => true,
        })
        .collect();
    let parts = card["name"]["components"].as_array().into_iter().flatten();
    let stated = |kinds: &[&str]| -> Vec<String> {
        parts
            .clone()
            .filter(|c| c["kind"].as_str().is_some_and(|k| kinds.contains(&k)))
            .filter_map(|c| c["value"].as_str())
            .flat_map(words)
            .collect()
    };
    let (given, surname) = (stated(&["given"]), stated(&["surname", "surname2"]));
    let no_parts = given.is_empty() && surname.is_empty();
    let firms: Vec<Vec<String>> = entries(card, "organizations")
        .into_iter()
        .map(|o| words(o["name"].as_str().unwrap_or_default()))
        .collect();
    let firm =
        !firms.is_empty() && no_parts && (order.is_empty() || firms.contains(&words(&turned)));
    let both = (!given.is_empty() && !surname.is_empty()).then_some((given, surname));
    told.extend(
        parts
            .clone()
            .filter(|c| c["kind"] == "generation" || c["kind"] == "credential")
            .filter_map(|c| c["value"].as_str())
            .flat_map(words)
            .filter_map(|w| generation(&w, 2)),
    );
    let mut name = order.clone();
    name.sort();
    name.dedup();
    Person {
        title: title.filter(|_| name.len() == 1),
        name,
        order,
        generation: told,
        birthdays: birthdays(card),
        gender: gender(card),
        kind: card["kind"].as_str().unwrap_or("individual").to_lowercase(),
        parts: both,
        marked,
        firm,
    }
}

fn names(a: &[String], b: &[String]) -> Names {
    if a.is_empty() || b.is_empty() || a == b {
        return Names::Equal;
    }
    let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut free: Vec<&String> = large.iter().collect();
    // exact words first, then initials, each word of the larger name used once
    let mut rest: Vec<&String> = Vec::new();
    for t in small {
        match free.iter().position(|f| *f == t) {
            Some(i) => drop(free.remove(i)),
            None => rest.push(t),
        }
    }
    for t in rest {
        let fits = |f: &&String| {
            (initial(t) && f.starts_with(t.as_str())) || (initial(f) && t.starts_with(f.as_str()))
        };
        match free.iter().position(fits) {
            Some(i) => drop(free.remove(i)),
            None => return Names::Contradict,
        }
    }
    Names::Part
}

/// Why two cards can never be one person.
fn against(a: &Person, b: &Person) -> Option<&'static str> {
    let nameless = a.name.is_empty() || b.name.is_empty();
    let born = |x: &(Option<i64>, i64, i64)| {
        b.birthdays
            .iter()
            .any(|y| x.1 == y.1 && x.2 == y.2 && (x.0.is_none() || y.0.is_none() || x.0 == y.0))
    };
    if names(&a.name, &b.name) == Names::Contradict {
        Some("the names contradict")
    } else if marks_differ(a, b) {
        Some("marks tell the names apart")
    } else if a.firm != b.firm {
        Some("one is the card of an organisation")
    } else if !nameless && a.generation != b.generation {
        Some("the names tell generations apart")
    } else if a.title.is_some() && b.title.is_some() && a.title != b.title {
        Some("the titles differ")
    } else if !a.birthdays.is_empty() && !b.birthdays.is_empty() && !a.birthdays.iter().any(born) {
        Some("the birthdays differ")
    } else if a.gender.is_some() && b.gender.is_some() && a.gender != b.gender {
        Some("the genders differ")
    } else if a.kind != b.kind {
        Some("the kinds differ")
    } else {
        None
    }
}

/// A single word beside a longer name says too little to join by an address.
fn too_little(a: &Person, b: &Person) -> bool {
    names(&a.name, &b.name) == Names::Part && a.name.len().min(b.name.len()) == 1
}

/// So many people of one name are compared with each further one.
const NAMESAKES: usize = 8;

struct Card {
    book: u32,
    /// The place in the order of the books and cards: the preferred name, nothing else.
    precedence: u32,
    /// `book name/uid`, for people.
    source: String,
    text: Packed,
}

/// What two cards share, each with the key.
#[derive(Default)]
struct Shared<'k> {
    uid: Option<&'k str>,
    /// A mail address that is one person's.
    mail: Option<&'k str>,
    /// A mail address of a role, a household or of different names.
    shut: Option<&'k str>,
    phone: Option<&'k str>,
}

impl<'k> Shared<'k> {
    fn any(&self) -> &'k str {
        self.uid
            .or(self.mail)
            .or(self.phone)
            .or(self.shut)
            .unwrap_or_default()
    }
}

/// What one join was based on.
#[derive(Clone)]
struct Join {
    cards: (u32, u32),
    key: String,
    basis: &'static str,
    strength: &'static str,
}

const SWAPPED: &str = "the same words in another order";
const UID: (&str, &str) = ("same uid", "strong");
const NAME_MAIL: (&str, &str) = ("same name, same mail address", "strong");
const MAIL: (&str, &str) = ("names fit, same mail address", "fair");
const PHONE: (&str, &str) = ("same name, same telephone", "weak");
const NAMELESS: (&str, &str) = ("no name, same mail address", "fair");

struct Sets(Vec<u32>);

impl Sets {
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] as usize != i {
            self.0[i] = self.0[self.0[i] as usize];
            i = self.0[i] as usize;
        }
        i
    }
}

/// Why two cards are asked about, in our words.
#[derive(Clone, Copy)]
enum Why {
    Is(&'static str),
    /// So many cards share a key that only equal names were joined.
    Shared(u32),
}

impl Why {
    fn text(self) -> std::borrow::Cow<'static, str> {
        match self {
            Why::Is(text) => text.into(),
            Why::Shared(n) => format!("{n} cards share it, only equal names joined").into(),
        }
    }
}

/// A pair to ask about: the cards, the reason and what they share.
type Question<'k> = (u32, u32, Why, Option<&'k str>);

/// A pair left apart, kept small: there can be many more of them than cards.
struct Asked {
    people: (u32, u32),
    cards: (u32, u32),
    why: Why,
    /// Index of the shared key; `u32::MAX` for none.
    key: u32,
}

struct Joining<'p, 'k> {
    persons: &'p [Person],
    sets: Sets,
    members: Vec<Vec<u32>>,
    /// The different persons among the members of a group.
    distinct: Vec<BTreeSet<&'p Person>>,
    /// Per card: every different person that could be reached from it.
    reach: Sets,
    reachable: HashMap<usize, BTreeSet<&'p Person>>,
    joins: Vec<(u32, Join)>,
    questions: Vec<Question<'k>>,
}

impl<'k> Joining<'_, 'k> {
    fn root(&mut self, i: usize) -> usize {
        self.sets.root(i)
    }

    fn ask(&mut self, i: usize, j: usize, why: Why, key: &'k str) {
        self.questions.push((i as u32, j as u32, why, Some(key)));
    }

    /// Why the two groups may not become one, asked for a join on `key`.
    fn refused(&self, a: usize, b: usize, key: &str, how: (&str, &str)) -> Option<&'static str> {
        let by_name = how == PHONE;
        let by_uuid = how == UID && PersonId::parse(key).is_ok();
        for x in &self.distinct[a] {
            for y in &self.distinct[b] {
                if let Some(why) = against(x, y) {
                    return Some(why);
                }
                if !by_uuid && swapped(x, y) {
                    return Some(SWAPPED);
                }
                if how == MAIL
                    && let Some((surname, given)) = abbreviated(x, y).or_else(|| abbreviated(y, x))
                    && !of_one(key, &surname, given)
                {
                    return Some(
                        "one letter before the surname may be a title, the address is not clearly of one person",
                    );
                }
                if by_name && (x.name != y.name || !x.full_name()) {
                    return Some("the names are not equal and only a telephone number is shared");
                }
            }
        }
        None
    }

    /// Whether joining these two would pick a side between people who contradict each other.
    fn takes_a_side(&mut self, i: usize, j: usize) -> bool {
        let persons = self.persons;
        let (a, b) = (&persons[i], &persons[j]);
        if a == b {
            return false;
        }
        let root = self.reach.root(i);
        self.reachable.get(&root).is_some_and(|all| {
            let fits = |x: &Person, y: &Person| against(x, y).is_none() && !swapped(x, y);
            all.iter().any(|y| fits(a, y) != fits(b, y))
        })
    }

    /// Joins the groups of two cards unless something speaks against it.
    fn join(&mut self, i: usize, j: usize, key: &'k str, how: (&'static str, &'static str)) {
        let (a, b) = (self.root(i), self.root(j));
        if a == b {
            return;
        }
        let why = if how != UID && how != NAMELESS && self.takes_a_side(i, j) {
            Some("fits people who contradict each other")
        } else {
            self.refused(a, b, key, how)
        };
        if let Some(why) = why {
            return self.ask(i, j, Why::Is(why), key);
        }
        let (into, from) = if self.members[a].len() >= self.members[b].len() {
            (a, b)
        } else {
            (b, a)
        };
        let moved = std::mem::take(&mut self.members[from]);
        self.members[into].extend(moved);
        let moved = std::mem::take(&mut self.distinct[from]);
        self.distinct[into].extend(moved);
        self.sets.0[from] = into as u32;
        self.joins.push((
            i as u32,
            Join {
                cards: (i as u32, j as u32),
                key: key.to_owned(),
                basis: how.0,
                strength: how.1,
            },
        ));
    }
}

struct Joined {
    id: PersonId,
    members: Vec<u32>,
    joins: Vec<Join>,
}

/// The proposed book. The cards are kept once; a person's card, sources and fields are built when asked for.
pub struct Proposed {
    books: Vec<String>,
    cards: Vec<Card>,
    /// In the order of the ids.
    people: Vec<Joined>,
    suggestions: Vec<Asked>,
    shared_keys: Vec<Box<str>>,
    counts: Value,
}

impl Proposed {
    /// How many people; the places `0..len()` are in the order of their ids.
    pub fn len(&self) -> usize {
        self.people.len()
    }

    pub fn is_empty(&self) -> bool {
        self.people.is_empty()
    }

    pub fn id(&self, at: usize) -> PersonId {
        self.people[at].id
    }

    pub fn find(&self, id: PersonId) -> Option<usize> {
        self.people.binary_search_by_key(&id, |p| p.id).ok()
    }

    pub fn counts(&self) -> &Value {
        &self.counts
    }

    /// The pairs left apart, each built when it is taken. Card text is inside `cards` and `reason`.
    pub fn suggestions(&self) -> impl ExactSizeIterator<Item = Value> {
        self.suggestions.iter().map(|s| self.asked(s))
    }

    /// The pairs left apart that this person is one side of.
    pub fn suggestions_of(&self, at: usize) -> impl Iterator<Item = Value> {
        let at = at as u32;
        self.suggestions
            .iter()
            .filter(move |s| s.people.0 == at || s.people.1 == at)
            .map(|s| self.asked(s))
    }

    fn asked(&self, s: &Asked) -> Value {
        let source = |i: u32| &self.cards[i as usize].source;
        let why = s.why.text();
        let reason = match self.shared_keys.get(s.key as usize) {
            Some(key) => format!("{why}; shared: {key}"),
            None => why.into_owned(),
        };
        json!({"people": [self.id(s.people.0 as usize), self.id(s.people.1 as usize)],
               "cards": [source(s.cards.0), source(s.cards.1)], "reason": reason})
    }

    /// The source cards of a person: label, book name, card.
    pub fn sources(&self, at: usize) -> impl Iterator<Item = (&str, &str, Value)> {
        self.people[at].members.iter().map(|&i| {
            let card = &self.cards[i as usize];
            (
                card.source.as_str(),
                self.books[card.book as usize].as_str(),
                card.text.value(),
            )
        })
    }

    /// The fields, the joined card and the conflicts.
    fn built(&self, at: usize) -> (Vec<Field>, Value, Vec<String>) {
        let group = &self.people[at].members;
        let values: Vec<(&Card, Value)> = group
            .iter()
            .map(|&i| &self.cards[i as usize])
            .map(|c| (c, c.text.value()))
            .collect();
        let list: Vec<(String, &Value)> =
            values.iter().map(|(c, v)| (c.source.clone(), v)).collect();
        let mut fields = fields::join(&list);
        // the order of the books is the order of precedence, for the name
        let preferred = values
            .iter()
            .filter(|(_, v)| name_of(&v["name"]).is_some())
            .min_by_key(|(c, _)| c.precedence);
        if let Some((_, value)) = preferred {
            let name = &value["name"];
            fields.sort_by_cached_key(|f| !(f.member == "name" && &f.value == name));
        }
        let (mut card, conflicts) = fields::build(&fields);
        card["uid"] = json!(format!("urn:uuid:{}", AnyId::from(self.id(at))));
        (fields, card, conflicts)
    }

    /// The joined card of a person.
    pub fn card(&self, at: usize) -> Value {
        self.built(at).1
    }

    /// What each join of this person was based on. The labels and keys are card text.
    pub fn joins(&self, at: usize) -> Vec<Value> {
        let source = |i: u32| &self.cards[i as usize].source;
        self.people[at]
            .joins
            .iter()
            .map(|j| {
                json!({"cards": [source(j.cards.0), source(j.cards.1)], "key": j.key,
                       "basis": j.basis, "strength": j.strength})
            })
            .collect()
    }

    /// Everything of one person. `conflicts` are JSContact member names; other member names are card
    /// text and are in `conflicts_from_cards`.
    pub fn person(&self, at: usize) -> Value {
        let (fields, card, conflicts) = self.built(at);
        let (known, other): (Vec<String>, Vec<String>) =
            conflicts.into_iter().partition(|c| fields::known(c));
        json!({
            "id": self.id(at),
            "card": card,
            "conflicts": known,
            "conflicts_from_cards": other,
            "joins": self.joins(at),
            "sources": self.sources(at)
                .map(|(source, book, card)| json!({"source": source, "book": book, "card": card}))
                .collect::<Vec<_>>(),
            "fields": fields.iter().map(Field::json).collect::<Vec<_>>(),
        })
    }

    pub fn to_value(&self) -> Value {
        json!({"counts": self.counts, "suggestions": self.suggestions().collect::<Vec<_>>(),
               "people": (0..self.len()).map(|at| self.person(at)).collect::<Vec<_>>()})
    }

    /// [`Proposed::to_value`] as JSON text, one person at a time.
    pub fn write(&self, out: &mut impl Write) -> std::io::Result<()> {
        write!(out, "{{\"counts\":{},\"suggestions\":[", self.counts)?;
        for (n, s) in self.suggestions().enumerate() {
            write!(out, "{}{s}", if n > 0 { "," } else { "" })?;
        }
        write!(out, "],\"people\":[")?;
        for at in 0..self.len() {
            write!(out, "{}{}", if at > 0 { "," } else { "" }, self.person(at))?;
        }
        write!(out, "]}}")
    }
}

/// The key under which a uid joins: a UUID anywhere, any other only inside its account.
fn uid_key(account: &str, uid: &str) -> String {
    match PersonId::parse(uid.strip_prefix("urn:uuid:").unwrap_or(uid)) {
        Ok(id) => id.to_string(),
        Err(_) => format!("{uid} in {account}"),
    }
}

/// The proposed book. `country` is the calling code for telephone numbers written without one.
pub fn plan(books: Vec<SourceBook>, country: Option<&str>) -> Proposed {
    /// What one pass over a card keeps of it.
    struct Taken {
        id: PersonId,
        card: Card,
        uid: Option<String>,
        person: Person,
        addresses: Vec<Address>,
    }
    let mut accounts = Vec::new();
    let mut titles = Vec::new();
    let mut taken: Vec<Taken> = Vec::new();
    for (number, book) in books.into_iter().enumerate() {
        let account = if book.account.is_empty() {
            format!("book:{}", book.name)
        } else {
            book.account
        };
        for text in book.cards {
            let value = text.value();
            taken.push(Taken {
                id: card_id(&account, &value),
                uid: value["uid"]
                    .as_str()
                    .filter(|u| !u.is_empty())
                    .map(str::to_owned),
                person: person(&value),
                addresses: addresses(&value, country),
                card: Card {
                    book: number as u32,
                    precedence: taken.len() as u32,
                    source: String::new(),
                    text,
                },
            });
        }
        accounts.push(account);
        titles.push(book.name);
    }
    // from here on an order that the order of the books does not change
    taken.sort_by(|x, y| {
        let book = |t: &Taken| t.card.book as usize;
        x.id.cmp(&y.id)
            .then_with(|| accounts[book(x)].cmp(&accounts[book(y)]))
            .then_with(|| x.card.text.0.cmp(&y.card.text.0))
            .then_with(|| titles[book(x)].cmp(&titles[book(y)]))
            .then_with(|| x.card.precedence.cmp(&y.card.precedence))
    });
    let count = taken.len();
    let mut ids = Vec::with_capacity(count);
    let mut cards = Vec::with_capacity(count);
    let mut persons = Vec::with_capacity(count);
    let mut uids = Vec::with_capacity(count);
    let mut found = Vec::with_capacity(count);
    let mut labels = HashSet::new();
    let mut counted: HashMap<String, usize> = HashMap::new();
    for mut one in taken {
        let base = format!(
            "{}/{}",
            titles[one.card.book as usize],
            one.uid.as_deref().unwrap_or("?")
        );
        let n = counted.entry(base.clone()).or_insert(1);
        let mut label = base.clone();
        if *n > 1 {
            label = format!("{base}#{n}");
        }
        while !labels.insert(label.clone()) {
            *n += 1;
            label = format!("{base}#{n}");
        }
        *n += 1;
        one.card.source = label;
        ids.push(one.id);
        cards.push(one.card);
        persons.push(one.person);
        uids.push(one.uid);
        found.push(one.addresses);
    }
    drop((labels, counted));

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum By {
        Uid,
        Mail,
        Phone,
    }
    let mut keys: BTreeMap<(By, String), Vec<usize>> = BTreeMap::new();
    for (at, card) in cards.iter().enumerate() {
        for address in &found[at] {
            let by = if address.is_email() {
                By::Mail
            } else {
                By::Phone
            };
            keys.entry((by, address.as_str().to_lowercase()))
                .or_default()
                .push(at);
        }
        if let Some(uid) = &uids[at] {
            let key = uid_key(&accounts[card.book as usize], uid);
            keys.entry((By::Uid, key)).or_default().push(at);
        }
    }
    drop((found, uids));

    let mut joining = Joining {
        persons: &persons,
        sets: Sets((0..cards.len() as u32).collect()),
        members: (0..cards.len() as u32).map(|i| vec![i]).collect(),
        distinct: persons.iter().map(|p| BTreeSet::from([p])).collect(),
        reach: Sets((0..cards.len() as u32).collect()),
        reachable: HashMap::new(),
        joins: Vec::new(),
        questions: Vec::new(),
    };
    // the pairs that share something
    let mut near: BTreeMap<(usize, usize), Shared> = BTreeMap::new();
    // the cards of every personal mail address, for the cards without a name
    let mut mails: BTreeMap<&str, &[usize]> = BTreeMap::new();
    let mut mailed = vec![Vec::<&str>::new(); cards.len()];
    for ((by, key), group) in &keys {
        let key = key.as_str();
        let mut personal = true;
        if *by == By::Mail {
            for &i in group {
                mailed[i].push(key);
            }
            let held: BTreeSet<(&[String], &BTreeSet<&str>, Option<bool>)> = group
                .iter()
                .map(|&i| &persons[i])
                .filter(|p| !p.name.is_empty())
                .map(|p| (&p.name[..], &p.generation, p.title))
                .collect();
            let clash = held.len() > SHARED
                || held.iter().enumerate().any(|(n, a)| {
                    held.iter().skip(n + 1).any(|b| {
                        a.1 != b.1
                            || (a.2.is_some() && b.2.is_some() && a.2 != b.2)
                            || names(a.0, b.0) == Names::Contradict
                    })
                });
            personal = !clash && !role(key);
            if personal {
                mails.insert(key, group);
            }
        }
        let mut pair = |i: usize, j: usize| {
            let shared = near.entry((i.min(j), i.max(j))).or_default();
            let slot = match by {
                By::Uid => &mut shared.uid,
                By::Mail if personal => &mut shared.mail,
                By::Mail => &mut shared.shut,
                By::Phone => &mut shared.phone,
            };
            slot.get_or_insert(key);
        };
        if group.len() > SHARED {
            // only equal names, each with the first of its name
            let mut first_of = BTreeMap::new();
            for &i in group
                .iter()
                .filter(|&&i| *by == By::Uid || persons[i].full_name())
            {
                match first_of.get(&persons[i]) {
                    Some(&first) => pair(first, i),
                    None => drop(first_of.insert(&persons[i], i)),
                }
            }
            joining.ask(group[0], group[1], Why::Shared(group.len() as u32), key);
            continue;
        }
        for (n, &i) in group.iter().enumerate() {
            for &j in &group[n + 1..] {
                pair(i, j);
            }
        }
    }

    // which pairs could join, and how
    let mut edges: [Vec<(bool, usize, usize, &str)>; 4] = Default::default();
    for (&(i, j), shared) in &near {
        if i == j {
            continue;
        }
        let (a, b) = (&persons[i], &persons[j]);
        let nameless = a.name.is_empty() || b.name.is_empty();
        let same_full = a.name == b.name && a.full_name();
        let why = against(a, b);
        let edge = if let Some(why) = why {
            joining.ask(i, j, Why::Is(why), shared.any());
            continue;
        } else if swapped(a, b) && !shared.uid.is_some_and(|u| PersonId::parse(u).is_ok()) {
            joining.ask(i, j, Why::Is(SWAPPED), shared.any());
            continue;
        } else if let Some(key) = shared.uid {
            (0, key)
        } else if let Some(key) = shared.mail.or(shared.shut).filter(|_| same_full) {
            (1, key)
        } else if let Some(key) = shared.mail {
            // without a name: below, when it is known who has the address
            if nameless {
                continue;
            }
            if too_little(a, b) {
                joining.ask(i, j, Why::Is("one of the names is a single word"), key);
                continue;
            }
            (2, key)
        } else if let Some(key) = shared.phone {
            if nameless {
                let why = "a card without a name joins by uid or mail address only";
                joining.ask(i, j, Why::Is(why), key);
                continue;
            }
            if !same_full {
                let why = "the names are not equal and only a telephone number is shared";
                joining.ask(i, j, Why::Is(why), key);
                continue;
            }
            (3, key)
        } else {
            let why = "a role or household address, or one with different names, joins nobody else";
            joining.ask(i, j, Why::Is(why), shared.any());
            continue;
        };
        edges[edge.0].push((a != b, i, j, edge.1));
        let (x, y) = (joining.reach.root(i), joining.reach.root(j));
        joining.reach.0[y] = x as u32;
    }
    for (at, one) in persons.iter().enumerate() {
        let root = joining.reach.root(at);
        joining.reachable.entry(root).or_default().insert(one);
    }
    let [by_uid, by_name, by_mail, by_phone] = edges;
    for (list, how) in [(by_uid, UID), (by_name, NAME_MAIL), (by_mail, MAIL)] {
        let mut list = list;
        // equal cards first
        list.sort_unstable();
        for (_, i, j, key) in list {
            joining.join(i, j, key, how);
        }
    }

    // by telephone: first the groups without a mail address among themselves, then each of them to the
    // one group with mail addresses that it fits. Two groups with mail addresses and none shared stay two.
    let held = |joining: &Joining<'_, '_>, g: usize| -> BTreeSet<&str> {
        joining.members[g]
            .iter()
            .flat_map(|&i| mailed[i as usize].iter().copied())
            .collect()
    };
    let has_mail = |joining: &Joining, g: usize| {
        joining.members[g]
            .iter()
            .any(|&i| !mailed[i as usize].is_empty())
    };
    let mut later = Vec::new();
    for &(_, i, j, key) in &by_phone {
        let (a, b) = (joining.root(i), joining.root(j));
        match (has_mail(&joining, a), has_mail(&joining, b)) {
            _ if a == b => {}
            (false, false) => joining.join(i, j, key, PHONE),
            (true, true) if held(&joining, a).is_disjoint(&held(&joining, b)) => {
                let why = "both have mail addresses and none is shared";
                joining.ask(i, j, Why::Is(why), key);
            }
            (true, true) => joining.join(i, j, key, PHONE),
            _ => later.push((i, j, key)),
        }
    }
    // (card of the group without mail, group with mail) for each, decided before any is moved
    let mut fits: BTreeMap<usize, BTreeMap<usize, (usize, usize, &str)>> = BTreeMap::new();
    for (i, j, key) in later {
        let (a, b) = (joining.root(i), joining.root(j));
        let (bare, with) = if has_mail(&joining, a) {
            (b, a)
        } else {
            (a, b)
        };
        fits.entry(bare).or_default().insert(with, (i, j, key));
    }
    for with in fits.into_values() {
        let several = with.len() > 1;
        for (i, j, key) in with.into_values() {
            if several {
                joining.ask(
                    i,
                    j,
                    Why::Is("fits several people with mail addresses"),
                    key,
                );
            } else {
                joining.join(i, j, key, PHONE);
            }
        }
    }

    // groups without any name: among themselves by a mail address nobody else has, then to the one
    // other person who has it
    let named =
        |joining: &Joining, g: usize| joining.distinct[g].iter().any(|p| !p.name.is_empty());
    for (key, group) in &mails {
        if group.iter().any(|&i| {
            let root = joining.root(i);
            named(&joining, root)
        }) {
            continue;
        }
        for &other in &group[1..] {
            joining.join(group[0], other, key, NAMELESS);
        }
    }
    // who each nameless group could belong to (group to one of its cards)
    let mut owners: BTreeMap<usize, (usize, BTreeMap<usize, usize>, &str)> = BTreeMap::new();
    for (&key, group) in &mails {
        let roots: BTreeMap<usize, usize> = group.iter().map(|&i| (joining.root(i), i)).collect();
        let (with, without): (Vec<_>, Vec<_>) =
            roots.into_iter().partition(|&(r, _)| named(&joining, r));
        for (bare, card) in without {
            let entry = owners.entry(bare).or_insert((card, BTreeMap::new(), key));
            entry.1.extend(with.iter().copied());
        }
    }
    for (card, with, key) in owners.into_values() {
        let several = with.len() > 1;
        for one in with.into_values() {
            if several {
                let why = "a card without a name, the address has several people";
                joining.ask(one, card, Why::Is(why), key);
            } else {
                joining.join(one, card, key, NAMELESS);
            }
        }
    }

    let Joining {
        mut sets,
        members,
        joins,
        mut questions,
        ..
    } = joining;
    // against the people of that name so far, not only the first: that one may be a relative
    let mut same: BTreeMap<&[String], Vec<usize>> = BTreeMap::new();
    for (i, one) in persons.iter().enumerate().filter(|(_, p)| p.full_name()) {
        let namesakes = same.entry(&one.name).or_default();
        let own = sets.root(i);
        if namesakes.iter().any(|&n| sets.root(n) == own) {
            continue;
        }
        for &other in namesakes.iter() {
            if against(&persons[other], one).is_none() {
                let why = Why::Is("the same name, nothing else shared");
                questions.push((other as u32, i as u32, why, None));
            }
        }
        if namesakes.len() < NAMESAKES {
            namesakes.push(i);
        }
    }
    let mut joins_of: HashMap<usize, Vec<Join>> = HashMap::new();
    for (card, join) in joins {
        joins_of
            .entry(sets.root(card as usize))
            .or_default()
            .push(join);
    }

    // the smallest id of its cards; two people with one standard id are told apart by what their own
    // cards say, never by their order
    let mut groups: Vec<(usize, Vec<u32>)> = members
        .into_iter()
        .enumerate()
        .filter(|(_, g)| !g.is_empty())
        .collect();
    groups.iter_mut().for_each(|(_, g)| g.sort_unstable());
    let mut claims: HashMap<PersonId, usize> = HashMap::new();
    for (_, group) in &groups {
        *claims.entry(ids[group[0] as usize]).or_default() += 1;
    }
    let mut twins: HashMap<PersonId, usize> = HashMap::new();
    let mut people: Vec<Joined> = groups
        .into_iter()
        .map(|(root, group)| {
            let first = group[0] as usize;
            let mut id = ids[first];
            if claims[&id] > 1 {
                let mut own: Vec<&str> = group
                    .iter()
                    .filter(|&&i| ids[i as usize] == id)
                    .map(|&i| &*cards[i as usize].text.0)
                    .collect();
                own.sort_unstable();
                let account = &accounts[cards[first].book as usize];
                let text = format!("{id}\n{}", own.join("\n"));
                id = PersonId::from(derived_id("person", account, &text));
                // the very same cards twice as two people: nothing but a number is left
                let n = twins.entry(id).or_default();
                *n += 1;
                if *n > 1 {
                    id = PersonId::from(derived_id("person", account, &format!("{text}\n{n}")));
                }
            }
            Joined {
                id,
                members: group,
                joins: joins_of.remove(&root).unwrap_or_default(),
            }
        })
        .collect();
    people.sort_by_key(|p| p.id);
    let mut place_of = vec![0u32; cards.len()];
    for (at, person) in people.iter().enumerate() {
        for &i in &person.members {
            place_of[i as usize] = at as u32;
        }
    }
    questions.sort_by(|x, y| {
        (x.0, x.1)
            .cmp(&(y.0, y.1))
            .then_with(|| x.2.text().cmp(&y.2.text()))
            .then_with(|| x.3.cmp(&y.3))
    });
    let mut asked = HashSet::new();
    let mut shared_keys: Vec<Box<str>> = Vec::new();
    let mut key_at: HashMap<&str, u32> = HashMap::new();
    let suggestions: Vec<Asked> = questions
        .into_iter()
        .filter_map(|(i, j, why, key)| {
            let (a, b) = (place_of[i as usize], place_of[j as usize]);
            (a != b && asked.insert((a.min(b), a.max(b)))).then(|| Asked {
                people: (a, b),
                cards: (i, j),
                why,
                key: key.map_or(u32::MAX, |key| {
                    *key_at.entry(key).or_insert_with(|| {
                        shared_keys.push(key.into());
                        shared_keys.len() as u32 - 1
                    })
                }),
            })
        })
        .collect();
    drop((asked, key_at, place_of));
    let weak = people
        .iter()
        .flat_map(|p| &p.joins)
        .filter(|j| j.strength == "weak")
        .count();
    let mut proposed = Proposed {
        books: titles,
        cards,
        people,
        suggestions,
        shared_keys,
        counts: Value::Null,
    };
    let conflicted = (0..proposed.len())
        .filter(|&at| proposed.people[at].members.len() > 1 && !proposed.built(at).2.is_empty())
        .count();
    proposed.counts = json!({
        "books": proposed.books.len(), "cards": proposed.cards.len(), "people": proposed.len(),
        "joined_away": proposed.cards.len() - proposed.len(), "suggestions": proposed.suggestions.len(),
        "people_with_conflicts": conflicted, "weak_joins": weak,
    });
    proposed
}
