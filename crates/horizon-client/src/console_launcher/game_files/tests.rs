use super::*;
use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("hz-game-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Answers every path with itself, `/broken` always with something else. What was asked for.
fn server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let tell = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut first = String::new();
            stream.read_line(&mut first).unwrap();
            let mut line = String::from("-");
            while !line.trim().is_empty() {
                line.clear();
                stream.read_line(&mut line).unwrap();
            }
            let path = first.split(' ').nth(1).unwrap().to_owned();
            let body = if path == "/broken" { "/BROKEN" } else { &path };
            let length = body.len();
            write!(
                stream.get_mut(),
                "HTTP/1.1 200 .\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            )
            .unwrap();
            tell.lock().unwrap().push(path);
        }
    });
    (at, asked)
}

#[test]
fn a_download_goes_on_where_it_stopped_and_keeps_no_wrong_file() {
    let folder = Folder::new("goes-on");
    let (at, asked) = server();
    // The hashes are of "/one", "/two" and "/broken", by sha1sum.
    let file = |name: &str, sha1: &str| File {
        url: format!("{at}/{name}"),
        path: None,
        sha1: sha1.into(),
        size: Some(name.len() as u64 + 1),
    };
    let one = || file("one", "6734dbeeed1b6f8b0402db9349182a4eb40baa39");
    let two = || file("two", "1a9a5d689d2ee4502649ac5566534eaa6893e927");
    let broken = file("broken", "71d48ce0659d5b67238496c44916ce1392082fcf");
    let path = folder.0.join("objects");
    let open = || Mutex::new(Store::open(&path).unwrap());
    let store = open();
    fetch_all(&[one()], &store, &|_| true).unwrap();
    let failed = fetch_all(&[one(), broken], &store, &|_| true);
    assert!(failed.unwrap_err().contains("not the file"));
    fetch_all(&[two()], &store, &|_| true).unwrap();
    asked.lock().unwrap().clear();
    // What is whole isn't asked for again; what was cut short is, and takes its place.
    let length = fs::metadata(&path).unwrap().len();
    let cut = fs::OpenOptions::new().write(true).open(&path).unwrap();
    cut.set_len(length - 1).unwrap();
    fetch_all(&[one(), two()], &open(), &|_| true).unwrap();
    assert_eq!(*asked.lock().unwrap(), ["/two"]);
    let store = open();
    assert_eq!(held(&store).read(&one().sha1).unwrap(), b"/one");
    assert_eq!(held(&store).read(&two().sha1).unwrap(), b"/two");
    assert_eq!(fs::metadata(&path).unwrap().len(), length);
    // Nobody waits for it.
    let file = File {
        path: Some(folder.0.join("two")),
        ..two()
    };
    assert_eq!(
        fetch_all(&[file], &store, &|_| false).unwrap_err(),
        "stopped"
    );
}

#[test]
fn an_index_names_nothing_outside_its_folder() {
    let index = |name: &str, hash: &str| {
        assets(&serde_json::json!({"objects": {name: {"hash": hash, "size": 1}}}))
    };
    let hash = "a".repeat(40);
    assert!(index("minecraft/sounds/a.ogg", &hash).is_ok());
    assert!(index("minecraft/../../a", &hash).is_err());
    assert!(index("/etc/a", &hash).is_err());
    assert!(index("minecraft/a", "../../a").is_err());
}

/// The whole of it, from Mojang: HORIZON_FACTS is the tables, HORIZON_GAME_FILES where the files go.
#[test]
#[ignore = "downloads the game, 530 MB"]
fn the_game_comes_from_mojang() {
    let path = |name: &str| PathBuf::from(std::env::var_os(name).unwrap());
    let missing = Missing::at(&path("HORIZON_GAME_FILES"), &path("HORIZON_FACTS")).unwrap();
    get(&missing, &Mojang::pinned().unwrap(), &|_, _| true).unwrap();
    assert!(Missing::at(missing.resources(), &missing.tables).is_none());
}
