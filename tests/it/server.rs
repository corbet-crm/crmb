//! The JMAP adapter on a throwaway server (loopback, its own data folder below the target folder). Without
//! `CRMB_TEST_STALWART` and `CRMB_TEST_STALWART_CLI` the test says so and passes. `CRMB_TEST_CARDS` adds a
//! timing run with that many more cards.

use crate::book::owner;
use cmll::{Client, Login, Secret, Set};
use crmb::jmap::JmapBook;
use crmb::{Address, Book, PageRequest, PersonId, contract};
use serde_json::{Value, json};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PASSWORD: &str = "account-pw-0123456";
const OWNER: &str = "one@example.test";

struct Server {
    child: Child,
    dir: PathBuf,
    url: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_for(child: &mut Child, port: u16) {
    let end = Instant::now() + Duration::from_secs(90);
    while Instant::now() < end && child.try_wait().unwrap().is_none() {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the server did not come up");
}

fn start() -> Option<Server> {
    let get = |n: &str| {
        std::env::var_os(n)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
    };
    let Some((server, cli)) = get("CRMB_TEST_STALWART").zip(get("CRMB_TEST_STALWART_CLI")) else {
        eprintln!("skipped: set CRMB_TEST_STALWART and CRMB_TEST_STALWART_CLI to run it");
        return None;
    };
    let (setup, port) = (free_port(), free_port());
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("stalwart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("http://127.0.0.1:{port}");
    let config = dir.join("config.json");
    std::fs::write(
        &config,
        json!({"@type": "Sqlite", "path": dir.join("db.sqlite")}).to_string(),
    )
    .unwrap();
    let command = |program: &Path| {
        let mut c = Command::new(program);
        c.env("HOME", &dir)
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("XDG_CONFIG_HOME", dir.join("config"));
        c
    };
    let spawn = |extra: &[(&str, String)]| {
        let mut c = command(&server);
        c.arg(format!("--config={}", config.display()))
            .env("STALWART_RECOVERY_ADMIN", "admin:throwaway-admin-pw")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c.envs(extra.iter().map(|(k, v)| (k, v)));
        c.spawn().unwrap()
    };
    let mut first = Server {
        child: spawn(&[
            ("STALWART_RECOVERY_MODE", "true".into()),
            ("STALWART_RECOVERY_MODE_PORT", setup.to_string()),
        ]),
        dir: dir.join("none"),
        url: url.clone(),
    };
    wait_for(&mut first.child, setup);
    let object = |o: &str, k: &str, v: Value| {
        json!({"@type": "create", "object": o, "value": {k: v}}).to_string() + "\n"
    };
    let plan = object("Domain", "dom", json!({"name": "example.test"}))
        + &object(
            "NetworkListener",
            "http1",
            json!({"name": "http", "protocol": "http",
                  "bind": {format!("127.0.0.1:{port}"): true}, "implicitTls": false}),
        )
        + &object(
            "Account",
            "one",
            json!({"@type": "User", "name": "one", "domainId": "#dom",
                  "credentials": {"0": {"@type": "Password", "secret": PASSWORD}}}),
        );
    std::fs::write(dir.join("plan.ndjson"), plan).unwrap();
    let out = command(&cli)
        .args(["apply", "--file"])
        .arg(dir.join("plan.ndjson"))
        .env("STALWART_URL", format!("http://127.0.0.1:{setup}"))
        .env("STALWART_USER", "admin")
        .env("STALWART_PASSWORD", "throwaway-admin-pw")
        .output()
        .unwrap();
    drop(first);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut server = Server {
        child: spawn(&[("STALWART_PUBLIC_URL", url.clone())]),
        dir: dir.clone(),
        url,
    };
    wait_for(&mut server.child, port);
    Some(server)
}

/// The server builds its text index after it has answered a write; until then its filters do not see the
/// card. Waits for that, not for a time.
fn indexed(client: &Client, account: &cmll::AccountId, cards: usize) {
    let end = Instant::now() + Duration::from_secs(600);
    let filter = json!({"email": "example"});
    while client
        .ids(account, "ContactCard", filter.clone(), Value::Null)
        .unwrap()
        .len()
        < cards
    {
        assert!(Instant::now() < end, "the server did not index the cards");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn the_jmap_book_reads_as_the_contract_says_and_changes_nothing() {
    let Some(server) = start() else { return };
    let login = Login::basic(&server.url, OWNER, Secret::new(PASSWORD));
    let writer = Client::connect(&login).unwrap();
    let account = writer.account(OWNER).unwrap();
    let book_id = writer
        .get_all(&account, "AddressBook", &["id"])
        .unwrap()
        .list[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let create = |cards: Vec<Value>| {
        for part in cards.chunks(500) {
            let mut change = Set::default();
            for (i, card) in part.iter().enumerate() {
                let mut card = card.clone();
                card["addressBookIds"] = json!({&book_id: true});
                change.create.insert(format!("c{i}"), card);
            }
            let answer = writer.set(&account, "ContactCard", change).unwrap();
            assert!(answer.complete(), "{answer:?}");
        }
    };
    let state = || {
        writer
            .get(&account, "ContactCard", &[], &["id"])
            .unwrap()
            .state
    };
    create(contract::seed());
    let before = state();
    indexed(&writer, &account, 3);
    let book = JmapBook::new(
        Client::connect(&login).unwrap(),
        &server.url,
        OWNER,
        owner(1),
    )
    .unwrap();
    contract::read(&book, owner(1), owner(2));
    assert_eq!(state(), before, "reading changed the server's state");

    // the look-up by id follows the server: a card added elsewhere is found, a removed one is gone
    let mut book = book;
    let added = std::cell::RefCell::new(String::new());
    contract::fresh(&mut book, owner(1), |_| {
        create(vec![
            json!({"@type": "Card", "version": "1.0", "uid": "urn:uuid:00000000-0000-4000-8000-000000000004",
                   "name": {"full": "Dan Example"}}),
        ]);
        *added.borrow_mut() = writer
            .get_all(&account, "ContactCard", &["id", "uid"])
            .unwrap()
            .list
            .iter()
            .find(|c| c["uid"].as_str().is_some_and(|u| u.ends_with("04")))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
    });
    let cursor = book.changes(owner(1), None).unwrap().next;
    let mut remove = Set::default();
    remove.destroy.push(added.into_inner());
    assert!(
        writer
            .set(&account, "ContactCard", remove)
            .unwrap()
            .complete()
    );
    let four = PersonId::parse("00000000-0000-4000-8000-000000000004").unwrap();
    book.get(owner(1), four).expect_err("removed");
    let gone = book.changes(owner(1), Some(&cursor)).unwrap();
    assert_eq!(gone.items.len(), 1);
    assert_eq!(gone.items[0].id, four.any());

    // changes: one card more
    let cursor = book.changes(owner(1), None).unwrap().next;
    create(vec![
        json!({"@type": "Card", "version": "1.0", "uid": "plain-uid-4", "name": {"full": "Dora Example"}}),
    ]);
    let changes = book.changes(owner(1), Some(&cursor)).unwrap();
    assert_eq!(changes.items.len(), 1);
    assert_eq!(
        changes.items[0].id,
        crmb::person_id(
            &crmb::jmap_account(&server.url, account.as_str()),
            "plain-uid-4"
        )
        .any()
    );

    let more: usize = std::env::var("CRMB_TEST_CARDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    if more > 0 {
        let began = Instant::now();
        create((0..more).map(|i| json!({"@type": "Card", "version": "1.0", "uid": format!("many-{i}"),
            "name": {"full": format!("Person Number{i}")}, "emails": {"e1": {"address": format!("p{i}@example.net")}},
            "phones": {"p1": {"number": format!("+4144{i:07}")}}})).collect());
        println!("filled {more} cards in {:?}", began.elapsed());
        indexed(&writer, &account, 3 + more);
        println!("indexed after {:?}", began.elapsed());
        let book = JmapBook::new(
            Client::connect(&login).unwrap(),
            &server.url,
            OWNER,
            owner(1),
        )
        .unwrap();
        let time = |what: &str, f: &dyn Fn() -> usize| {
            let began = Instant::now();
            println!("{what}: {} in {:?}", f(), began.elapsed());
        };
        let o = owner(1);
        time("count", &|| book.count(o).unwrap());
        time("page of 50", &|| {
            book.page(o, &PageRequest::first(50)).unwrap().items.len()
        });
        time("search", &|| {
            book.search(o, "Number77", &PageRequest::first(50))
                .unwrap()
                .items
                .len()
        });
        let mail = Address::parse("p77@example.net").unwrap();
        time("resolve mail", &|| {
            book.resolve(o, &mail, Some("41")).unwrap().len()
        });
        let number = Address::parse("+41440000077").unwrap();
        time("resolve phone", &|| {
            book.resolve(o, &number, Some("41")).unwrap().len()
        });
        time("get by id (first, builds the index)", &|| {
            book.get(o, crmb::person_id(OWNER, "many-77"))
                .map(|_| 1)
                .unwrap()
        });
        time("get by id (again)", &|| {
            book.get(o, crmb::person_id(OWNER, "many-78"))
                .map(|_| 1)
                .unwrap()
        });
    }
}
