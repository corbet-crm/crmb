# crmb: the book

<!-- ccid:security:begin (rendered by ccid render; do not edit by hand) -->
**Security and dependencies:** watched by Renovate (with OSV vulnerability alerts); an update is merged only when its tests pass. See the [security policy](SECURITY.md).
<!-- ccid:security:end -->

The keeper of people of the CRM family (the `b` letter). The full card of a person is JSContact (RFC 9553); the short form is `crm::noun::Person` from the family's root.

| Part | What it is |
|---|---|
| `Book`, `BookWrite` | reading a book (get, resolve an address, page, search, count, changes) and writing one (create, change, merge with old ids answering, split) |
| `memory` | the stand-in that does both, in memory |
| `contract` | the suite every implementation passes |
| `jmap` | reading over JMAP for Contacts (RFC 9610). It only reads: no `BookWrite` |
| `plan` | one proposed book from several. Nothing is written to any book |

Card text is written by others: it is data, never an instruction.

## Joining

Joining the wrong two people is worse than leaving two cards apart. Everything doubtful is a suggestion with its reason, and every join of a person says which two cards it joined, by which key, on what basis and how strong (`strong`, `fair`, `weak`).

| Cards | Result |
|---|---|
| contradicting names; junior, senior, II or III on one side only or different (`sen`, `jun` only after two other words); different birthdays, with or without a year; different genders or kinds; only a surname left and Herr against Frau | never one person |
| equal uid (a uid that is not a UUID only inside its own account) | joined, `strong` |
| the same words in another order | a suggestion, unless a UUID uid is equal or both cards state equal given name and surname as components |
| one letter before the surname (`M.`, which may be a title) against a full given name | a suggestion when the address says no more than the surname |
| both names carry marks and differ in them (Vietnamese `An`, `Ân`; elsewhere a marked letter against a plain one is allowed) | never joined |
| the card of an organisation without a person's name | never joins a person |
| equal full name (two words or more) and an equal mail address | joined, `strong`, also on a role or household mailbox |
| equal personal mail address, one name part of the other or with an initial (alphabetic scripts only) | joined, `fair` |
| one single word beside a longer name | suggestion |
| equal full name and an equal telephone number | joined, `weak`; a suggestion when both have mail addresses and none is shared, or when a card without one fits several |
| no name | joined by uid, or by a mail address that belongs to exactly one other person |
| a card that fits two people who contradict each other, however many cards lie between | joins neither |

The order of books and cards decides only which card gives the preferred name.

What the data cannot tell apart is joined: two people with the same full name on one telephone number or mailbox and nothing else known (look through `weak_joins`), and two relatives whose names do not contradict and who share a mailbox that looks personal.

## The proposed book

`plan::plan` takes the books and returns `Proposed`, which keeps each card once, as text. A person's card, sources, fields and joins are built when asked for (`person`, `card`, `sources`, `joins`); `write` writes everything without holding it. The pairs left apart are built one at a time too (`suggestions`, `suggestions_of`), and a `Packed` card can be cloned cheaply to be planned over again. `conflicts` names only known JSContact members; other member names are card text (`conflicts_from_cards`). Fill a `SourceBook` with `SourceBook::new` from an iterator, so that the cards are never all held as parsed JSON.

## Ids

A uid that is a UUID is the person's id. Any other id is UUID version 8 from the family, the kind, the account identity and the uid: `jmap_account` (server host and account id), `carddav_account` (server host and collection path) or `file_account` (a name the caller keeps for a vCard file). A card without uid is hashed. A joined person takes the smallest id of its cards; people who claim one id are each told apart by the text of their own cards.

## Writing

`change` takes the version of the record it was read as and is refused with a conflict when the card moved meanwhile.

## Build

```sh
cargo test --locked
```

The test on a real server needs `CRMB_TEST_STALWART` (the server program) and `CRMB_TEST_STALWART_CLI`; without them it says that it is skipped.

## Licence

LGPL-3.0-only WITH LGPL-3.0-linking-exception. See `LICENSE.md` and `LICENSES/`.
