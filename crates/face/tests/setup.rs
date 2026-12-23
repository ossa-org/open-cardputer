mod common;

use open_cardputer_face::{Canvas, Face, Home, Key, Network, News, Settings, Wish};

fn nets() -> Vec<Network> {
    vec![
        Network {
            name: "Home".into(),
            strength: 90,
            secured: true,
        },
        Network {
            name: "Open".into(),
            strength: 50,
            secured: false,
        },
    ]
}

fn homes(n: usize) -> Vec<Home> {
    (0..n)
        .map(|i| Home {
            id: format!("h{i}"),
            name: format!("Home {i}"),
        })
        .collect()
}

fn draw(face: &mut Face) {
    face.draw(&mut Canvas::new());
}

#[test]
fn the_first_start_goes_from_networks_to_things() {
    let mut face = Face::new(Settings::default());
    assert_eq!(face.screen(), "connecting");
    draw(&mut face);
    face.hear(News::Networks(nets()), 0);
    assert_eq!(face.screen(), "networks");
    draw(&mut face);
    face.press(Key::Down, 0);
    face.press(Key::Up, 0);
    face.press(Key::Ok, 0);
    assert_eq!(face.screen(), "password");
    for c in "sekret".chars() {
        face.press(Key::Char(c), 0);
    }
    face.press(Key::Del, 0);
    draw(&mut face);
    let wishes = face.press(Key::Ok, 0);
    assert_eq!(
        wishes,
        [Wish::Join {
            ssid: "Home".into(),
            password: "sekre".into()
        }]
    );
    assert_eq!(face.screen(), "joining");
    draw(&mut face);
    face.hear(News::Joining("Home".into()), 0);
    let wishes = face.hear(News::Homes(homes(2)), 0);
    assert!(wishes.is_empty());
    assert_eq!(face.screen(), "homes");
    draw(&mut face);
    face.press(Key::Down, 0);
    assert_eq!(face.press(Key::Ok, 0), [Wish::Pair { home: "h1".into() }]);
    assert_eq!(face.screen(), "waiting");
    draw(&mut face);
    face.hear(News::Code("ABC DEF".into()), 0);
    assert_eq!(face.screen(), "code");
    draw(&mut face);
    face.hear(News::Paired, 0);
    assert_eq!(face.screen(), "paired");
    draw(&mut face);
    face.hear(News::Things(Vec::new()), 0);
    assert_eq!(face.screen(), "home");
}

#[test]
fn an_open_network_joins_without_a_password() {
    let mut face = Face::new(Settings::default());
    face.hear(News::Networks(nets()), 0);
    face.press(Key::Down, 0);
    assert_eq!(
        face.press(Key::Ok, 0),
        [Wish::Join {
            ssid: "Open".into(),
            password: String::new()
        }]
    );
}

#[test]
fn a_wrong_password_asks_again_and_escape_goes_back() {
    let mut face = Face::new(Settings::default());
    face.hear(News::Networks(nets()), 0);
    face.press(Key::Ok, 0);
    face.press(Key::Char('x'), 0);
    face.press(Key::Ok, 0);
    face.hear(News::JoinFailed, 0);
    assert_eq!(face.screen(), "password");
    draw(&mut face);
    face.press(Key::Esc, 0);
    assert_eq!(face.screen(), "networks");
    let mut fresh = Face::new(Settings::default());
    assert_eq!(fresh.hear(News::JoinFailed, 0), [Wish::Scan]);
    assert_eq!(fresh.screen(), "scanning");
}

#[test]
fn one_home_is_paired_at_once_and_none_says_so() {
    let mut face = Face::new(Settings::default());
    face.hear(News::Networks(nets()), 0);
    let wishes = face.hear(News::Homes(homes(1)), 0);
    assert_eq!(wishes, [Wish::Pair { home: "h0".into() }]);
    assert_eq!(face.screen(), "waiting");
    face.hear(News::Homes(Vec::new()), 0);
    assert_eq!(face.screen(), "no-home");
    let mut other = Face::new(Settings::default());
    other.hear(News::Homes(Vec::new()), 0);
    assert_eq!(other.screen(), "no-home");
    draw(&mut other);
    assert_eq!(other.press(Key::Esc, 0), [Wish::Scan]);
    other.hear(News::Networks(Vec::new()), 0);
    assert_eq!(other.screen(), "no-wifi");
    draw(&mut other);
    assert_eq!(other.press(Key::Esc, 0), [Wish::Scan]);
    other.press(Key::Ok, 0);
    draw(&mut other);
}

#[test]
fn escape_from_the_choices_scans_again() {
    for screen in 0..4 {
        let mut face = Face::new(Settings::default());
        match screen {
            0 => drop(face.hear(News::Networks(nets()), 0)),
            1 => drop(face.hear(News::Homes(homes(2)), 0)),
            2 => drop(face.hear(News::Searching, 0)),
            _ => drop(face.hear(News::Code("1".into()), 0)),
        };
        assert_eq!(face.press(Key::Esc, 0), [Wish::Scan]);
        face.press(Key::Ok, 0);
        assert!(face.press(Key::Up, 0).is_empty());
    }
}
