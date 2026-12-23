mod common;

use common::Rig;
use open_cardputer_face::{Canvas, Face, Home, Key, Network, News, Settings, Thing};

fn picture(face: &mut Face) -> Vec<u16> {
    let mut canvas = Canvas::new();
    face.draw(&mut canvas);
    canvas.pixels().to_vec()
}

fn network(name: &str) -> Network {
    Network {
        name: name.into(),
        strength: 3,
        secured: true,
    }
}

fn home(id: &str) -> Home {
    Home {
        id: id.into(),
        name: format!("Home {id}"),
    }
}

fn lamp(on: bool) -> Thing {
    let text = format!(
        r#"{{"plugin":"hue","level":"control","thing":{{"id":"desk","title":"Desk",
        "properties":{{"on":{{"type":"boolean","means":"on-off","writable":true}}}},
        "values":{{"on":{on}}}}}}}"#
    );
    Thing::parse(&text).expect("a lamp")
}

fn news(which: u64) -> News {
    match which % 24 {
        0 => News::Networks(vec![network("Attic"), network("Garden")]),
        1 => News::Networks(Vec::new()),
        2 => News::Joining("Attic".into()),
        3 => News::JoinFailed,
        4 => News::Homes(vec![home("a"), home("b")]),
        5 => News::Homes(Vec::new()),
        6 => News::Homes(vec![home("a")]),
        7 => News::Waiting,
        8 => News::Code("7KQ2MX".into()),
        9 => News::Paired,
        10 => News::Things(vec![lamp(true)]),
        11 => News::Thing(lamp(false)),
        12 => News::Gone {
            plugin: "hue".into(),
            thing: "desk".into(),
        },
        13 => News::Lost,
        14 => News::Battery {
            percent: 40,
            charging: false,
        },
        15 => News::Unpaired,
        16 => News::Stranger,
        23 => News::Searching,
        17 => News::ListBegin,
        18 => News::ListItem(lamp(true)),
        19 => News::ListEnd,
        20 => News::ListAbort,
        21 => News::Online,
        _ => News::Settings(Settings::default()),
    }
}

#[test]
fn a_picture_that_is_out_of_date_is_always_said_to_have_changed() {
    let keys = [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Ok,
        Key::Tab,
        Key::Esc,
        Key::Char('s'),
    ];
    let mut dice = 0x9E37_79B9_7F4A_7C15_u64;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..20 {
        let mut rig = Rig::home();
        rig.face = Face::new(Settings::default());
        let mut before = picture(&mut rig.face);
        for _ in 0..60 {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            let what = match dice % 3 {
                0 => {
                    let key = keys[(dice >> 8) as usize % keys.len()];
                    rig.press(key);
                    format!("{key:?}")
                }
                1 => {
                    rig.wait((dice >> 8) % 1500);
                    "time".into()
                }
                _ => {
                    let news = news(dice >> 8);
                    let what = format!("{news:?}");
                    rig.hear(news);
                    what
                }
            };
            let changed = rig.face.changed();
            let after = picture(&mut rig.face);
            assert!(
                changed || before == after,
                "{what} changed the screen to {} and did not say so",
                rig.face.screen()
            );
            seen.insert(rig.face.screen());
            before = after;
        }
    }
    assert!(seen.len() >= 8, "only {seen:?}");
}

#[test]
fn a_typed_password_does_not_stay_in_the_picture_when_the_screen_goes() {
    for next in [0, 1, 2, 4, 5, 7, 8, 9, 15, 16] {
        let mut rig = Rig::home();
        rig.face = Face::new(Settings::default());
        rig.hear(news(0));
        rig.press(Key::Ok);
        rig.type_text("hunter22");
        assert_eq!(rig.face.screen(), "password");
        picture(&mut rig.face);
        rig.hear(news(next));
        assert_ne!(rig.face.screen(), "password");
        assert!(rig.face.changed(), "{}", rig.face.screen());
    }
}
