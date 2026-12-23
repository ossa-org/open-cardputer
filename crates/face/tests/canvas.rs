use open_cardputer_face::{Canvas, Colour, HEIGHT, WIDTH};

fn painted(canvas: &Canvas, ink: [u8; 3]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if canvas.rgb(x, y) == ink {
                found.push((x, y));
            }
        }
    }
    found
}

fn blank() -> (Canvas, [u8; 3]) {
    let mut canvas = Canvas::new();
    canvas.clear(Colour::BLACK);
    let back = canvas.rgb(0, 0);
    (canvas, back)
}

#[test]
fn a_shape_over_every_edge_and_corner_paints_only_inside_the_screen() {
    let (w, h) = (WIDTH as f32, HEIGHT as f32);
    let spots = [
        (-50.0, -50.0),
        (w - 10.0, -50.0),
        (-50.0, h - 10.0),
        (w - 10.0, h - 10.0),
        (w / 2.0, -50.0),
        (w / 2.0, h - 10.0),
        (-50.0, h / 2.0),
        (w - 10.0, h / 2.0),
        (-1e9, 1e9),
    ];
    for (x, y) in spots {
        let (mut canvas, back) = blank();
        canvas.rect(x, y, 60.0, 60.0, Colour::WHITE);
        canvas.disc(x + 30.0, y + 30.0, 40.0, Colour::WHITE);
        canvas.polygon(
            &[(x, y), (x + 80.0, y), (x + 40.0, y + 80.0)],
            Colour::WHITE,
        );
        canvas.strokes(&[vec![(x, y), (x + 70.0, y + 70.0)]], 6.0, Colour::WHITE);
        let white = Colour::WHITE;
        let ink = {
            let mut probe = Canvas::new();
            probe.clear(white);
            probe.rgb(0, 0)
        };
        assert_ne!(ink, back);
        let inside = painted(&canvas, ink);
        let expect = (x + 60.0 > 0.0 && x < w && y + 60.0 > 0.0 && y < h)
            || (x + 70.0 > 0.0 && x < w && y + 70.0 > 0.0 && y < h);
        assert_eq!(!inside.is_empty(), expect, "{x},{y}");
    }
}

#[test]
fn a_rect_larger_than_the_screen_covers_every_pixel_and_a_clip_holds_it_back() {
    let (mut canvas, back) = blank();
    canvas.rect(
        -10.0,
        -10.0,
        WIDTH as f32 + 20.0,
        HEIGHT as f32 + 20.0,
        Colour::WHITE,
    );
    let ink = {
        let mut probe = Canvas::new();
        probe.clear(Colour::WHITE);
        probe.rgb(0, 0)
    };
    assert_eq!(painted(&canvas, ink).len(), WIDTH * HEIGHT);
    let (mut canvas, _) = blank();
    canvas.clip(10, 20, 30, 40);
    canvas.rect(-10.0, -10.0, 500.0, 500.0, Colour::WHITE);
    canvas.disc(25.0, 40.0, 500.0, Colour::WHITE);
    let hits = painted(&canvas, ink);
    assert_eq!(hits.len(), 30 * 40);
    assert!(
        hits.iter()
            .all(|(x, y)| (10..40).contains(x) && (20..60).contains(y))
    );
    assert_eq!(canvas.rgb(9, 20), back);
    assert_eq!(canvas.rgb(40, 59), back);
}
