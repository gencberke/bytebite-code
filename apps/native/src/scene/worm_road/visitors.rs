use super::*;
use land::Lane;

pub(super) fn draw(c: &mut Canvas, l: &Lane, t: f64, alarm: f64) {
    let w = c.cols as f64;
    match c.depth {
        3 => {
            visit(c, l, (t - 200.).rem_euclid(470.), w * 0.6, false);
            great_ship(c, l, alarm);
        }
        4 => visit(c, l, (t - 290.).rem_euclid(470.), 11., true),
        5 | 6 => {
            let (at, edge, dir) = if c.depth == 5 {
                (30., w, -1.)
            } else {
                (138., 0., 1.)
            };
            let age = (t - at).rem_euclid(470.);
            if age <= 34. {
                let go = ease(age / 6.) * 24. + ((age - 6.) / 11.).clamp(0., 1.) * 9.;
                let rolled = go * (1. - ease((age - 21.) / 7.));
                picker(c, l, edge + dir * (rolled - 14.), age, dir, true);
            }
            let x = edge + dir * (43. - 4. * during(age, 9., 33., 4.));
            let pose = if (4.0..63.).contains(&alarm) {
                CRAWL
            } else if (10.0..25.).contains(&age) {
                SWING
            } else {
                STAND
            };
            c.stamp(animate(pose, t * 4.), x, l.ground(x), 1., dir > 0.);
        }
        _ => {}
    }
}
fn picker(c: &mut Canvas, l: &Lane, x: f64, t: f64, dir: f64, small: bool) {
    let y = l.ground(x);
    let digging = t > 13. && t < 31.;
    let h = if small { 1. } else { 2. };
    c.stamp(
        MELONS,
        x - dir * if small { 8. } else { 14. },
        y,
        1.,
        dir < 0.,
    );
    c.stamp(
        if small { SMALL_PICKER } else { PICKER },
        x,
        y - h,
        1.,
        dir < 0.,
    );
    for at in if small { [-3., 3.] } else { [-6., 5.] } {
        c.stamp(
            if (t * 4.) as usize % 2 == 0 {
                &["(+)"]
            } else {
                &["(x)"]
            },
            x + at * dir,
            y,
            1.,
            false,
        );
    }
    for i in 0..4 {
        let age = (t * 0.9 + i as f64 * 0.8) % 3.2;
        c.stamp(
            animate(PUFF, age),
            x + dir * (1. - age * 2.4),
            y - 4. * h - 1. - age * 1.5,
            0.8 - age * 0.2,
            false,
        );
    }
    let dig = x + dir * if small { 9. } else { 15. };
    c.stamp(
        animate(
            if small { SMALL_BLADES } else { BLADES },
            t * if digging { 7. } else { 1. },
        ),
        dig,
        l.ground(dig) + if digging { 1. } else { 0. },
        1.,
        dir < 0.,
    );
    if digging {
        for i in 0..12 {
            let age = (t * 1.5 + chance(i as f64, 2.)) % 1.;
            c.put(
                dig - dir * age * 9.,
                l.ground(dig) - age * (1. - age) * 16.,
                b'.',
                1. - age,
                1.,
            );
        }
    }
}
fn visit(c: &mut Canvas, l: &Lane, t: f64, x: f64, small: bool) {
    if t > 58. {
        return;
    }
    let y = l.ground(x);
    let lift = (1. - ease(t / 7.)) * (y + 12.) + ease((t - 43.) / 8.) * (y + 14.);
    if !small {
        let out = ease((t - 10.) / 3.) * 34. + ((t - 13.) / 13.).clamp(0., 1.) * 26.;
        let rolled = out * (1. - ease((t - 34.) / 6.));
        if (9.0..41.).contains(&t) {
            picker(c, l, x - 4. - rolled, t, -1., false);
        }
        for i in [0., 1.] {
            let come = ((t - 14. - i * 0.8) / 11.).clamp(0., 1.);
            let leave = ((t - 48. - i) / 9.).clamp(0., 1.);
            if come <= 0. || leave >= 1. {
                continue;
            }
            let at = x - 92. - i * 13. - 34. * (1. - come + leave);
            let pose = if leave > 0. {
                WALK
            } else if come < 0.6 {
                CRAWL
            } else if come < 1. {
                SNEAK
            } else if t < 33. {
                SWING
            } else {
                CHEER
            };
            c.stamp(
                animate(pose, (t + i) * 4.),
                at,
                l.ground(at),
                1.,
                leave > 0.,
            );
        }
    }
    for (n, dx) in (if small { &[13.][..] } else { &[25., 48.][..] })
        .iter()
        .enumerate()
    {
        let i = n as f64;
        let out = 8.5 + i * 0.7;
        let back = 35. + i * 0.4;
        let post = x + dx;
        let door = x + if small { 2. } else { 5. };
        let fighting = (21.0..32.).contains(&t);
        if t > out && t < back + 3.4 {
            let go = ((t - out) / ((post - door) / 5.)).min(1.);
            let flee = ((t - back) / 3.).clamp(0., 1.);
            let at = mix(mix(door, post, go), door, flee);
            let pose = if t > 32.5 && t < back {
                VISITOR_DIZZY
            } else if flee > 0. {
                VISITOR_RUN
            } else if go < 1. {
                VISITOR_WALK
            } else if fighting {
                VISITOR_SWING
            } else {
                VISITOR_STAND
            };
            c.stamp(animate(pose, t * 5.), at, l.ground(at), 1., flee > 0.);
        }
        let come = ((t - 9.5 - i * 0.7) / 10.).clamp(0., 1.);
        let leave = ((t - 51. - i * 0.3) / 6.).clamp(0., 1.);
        if come > 0. && leave < 1. {
            let at = post + 11. + 30. * (1. - come + leave);
            let pose = if leave > 0. {
                WALK
            } else if come < 0.55 {
                CRAWL
            } else if come < 1. {
                SNEAK
            } else if fighting {
                SWING
            } else if t > 41. {
                CHEER
            } else {
                STAND
            };
            c.stamp(animate(pose, t * 5.), at, l.ground(at), 1., leave <= 0.);
        }
    }
    if lift >= y + 12. {
        return;
    }
    let legs = if small { POD_LEGS } else { SHIP_LEGS };
    let sway = if lift > 0.5 {
        (t * 2.2).sin() * 1.5 + ease((t - 43.) / 8.) * if small { -26. } else { 26. }
    } else {
        0.
    };
    if lift < 1.5 {
        c.stamp(legs, x, y - lift, 1., false);
    }
    c.stamp(
        if small { POD } else { SHIP },
        x + sway,
        y - lift - legs.len() as f64,
        1.,
        false,
    );
}

fn length(w: f64) -> f64 {
    (w * 0.56).clamp(90., 250.).round()
}

pub(super) fn shadow(c: &mut Canvas, lanes: &[Lane], t: f64) {
    if t > 66. {
        return;
    }
    let w = c.cols as f64;
    let len = length(w);
    let y = lanes[3].ground(30. + len * 0.4).round();
    let horizon = (0..c.cols)
        .map(|x| lanes[0].ground(x as f64))
        .fold(0., f64::max)
        .ceil()
        + 1.;
    let sand = c.rows as f64 - horizon;
    let near = ease((t - 11.) / 11.) * (1. - ease((t - 54.) / 5.));
    let high = if t < 30. {
        mix(w * 2., w * 0.55, ease(t / 10.))
    } else {
        mix(w * 0.55, -w * 1.3, ease((t - 55.) / 9.))
    };
    let x = mix(high, 30. + len / 2., near);
    let row = mix(horizon + sand * 0.5, y + 3., near);
    let half = mix(w * 0.95, len * 0.5, near);
    let deep = mix(sand * 0.66, 3.5, near);
    if deep <= 0. {
        return;
    }
    for r in (row - deep).ceil().max(horizon) as usize..=((row + deep) as usize).min(c.rows - 1) {
        let off = (r as f64 - row).abs() / deep;
        let from = x + half * (-1. + 1.35 * off.powf(1.25));
        let to = x + half
            * if off < 0.16 {
                0.74
            } else if off > 0.5 {
                1.
            } else {
                0.86
            };
        for i in (from.round() as i32).max(0)..=(to.round() as i32).min(c.cols as i32 - 1) {
            let cell = &mut c.cells[r * c.cols + i as usize];
            let edge = i as f64 - from < 2. || to - (i as f64) < 2.;
            cell.ink *= 0.45;
            if edge || (cell.glyph == 0 || cell.ink <= 30. / 255.) && (i as usize + r) % 2 == 0 {
                *cell = Cell {
                    glyph: b'/' - 32,
                    tone: 0.3,
                    ink: if edge { 0.6 } else { 0.3 },
                };
            }
        }
    }
}

fn great_ship(c: &mut Canvas, l: &Lane, t: f64) {
    if !(9.0..=64.).contains(&t) {
        return;
    }
    let w = c.cols as f64;
    let len = length(w);
    let tall = (c.rows as f64 * 0.12).clamp(8., 18.).round();
    let belly = (c.rows as f64 * 0.04).clamp(3., 6.).round();
    let y = l.ground(30. + len * 0.4).round();
    let down = 1. - ease((t - 10.) / 12.);
    let away = ((t - 54.) / 9.).clamp(0., 1.).powi(2);
    let lift = down * (y + 6.) + away * (y + tall + 24.);
    let x = 30. + down * 34. - away * w * 0.45;
    let keel = y - 7. - lift;
    let deck = keel - belly - tall;
    if lift < 9. {
        for at in [0.38, 0.6, 0.82] {
            c.stamp(GREAT_LEG, x + len * at, y - lift, 1., false);
        }
    }
    if lift <= 0.6 {
        let door = x + 46.;
        let open = ease((t - 24.) / 1.6) * (1. - ease((t - 51.6) / 1.4));
        for i in 0..(14. * open).ceil() as i32 {
            let row = y - 6. + (i / 2) as f64;
            c.put(
                door - i as f64,
                row,
                if i % 2 == 0 { b'_' } else { b'/' },
                1.,
                1.,
            );
        }
        for (out, home, post, speed) in [
            (26., 46.4, door - 21., 5.5),
            (27.8, 42.6, (door - 48.).max(8.), 6.5),
        ] {
            let go = ((t - out) * speed / (door - post)).clamp(0., 1.);
            let back = ((t - home) * speed / (door - post)).clamp(0., 1.);
            if go <= 0. || back >= 1. {
                continue;
            }
            let at = mix(mix(door, post, go), door, back);
            let pose = if go < 1. || back > 0. {
                VISITOR_WALK
            } else if t > home - 2.4 {
                VISITOR_SHRUG
            } else {
                VISITOR_SCAN
            };
            c.stamp(
                animate(pose, t * 4.),
                at,
                if at > door - 14. {
                    y - (at - door + 14.) / 2.
                } else {
                    l.ground(at)
                },
                1.,
                back <= 0.,
            );
        }
    }
    for (i, at) in [0.44, 0.55, 0.66].into_iter().enumerate() {
        c.stamp(GREAT_CHIMNEY, x + len * at, deck, 1., false);
        for j in 0..4 {
            let age = (t * 0.7 + j as f64 * 0.9 + i as f64 * 0.4) % 3.6;
            c.stamp(
                animate(PUFF, age),
                x + len * at + 1. + age * 3.,
                deck - 5. - age * 1.5,
                0.8 - age * 0.18,
                false,
            );
        }
    }
    c.stamp(GREAT_BRIDGE, x + len * 0.3, deck, 1., false);
    c.stamp(GREAT_FIN, x + len * 0.885, deck + tall * 0.4, 1., false);
    c.stamp(
        animate(GREAT_DISH, t * 1.5),
        x + len * 0.76,
        deck,
        1.,
        false,
    );
    for col in 0..len as i32 {
        let u = col as f64 / (len - 1.);
        let over = tall * (u / 0.24).min(1.).powf(0.55) * (1. - 0.82 * ease((u - 0.8) / 0.2));
        let under = belly * (u / 0.3).min(1.).powf(0.7) * (1. - ease((u - 0.72) / 0.28)) + 0.6;
        for up in 1 - under.ceil() as i32..=over.ceil() as i32 {
            let tier = (up - 2) / 4;
            let along = col + tier * 7;
            let ch = if up == over.ceil() as i32 || up == 1 - under.ceil() as i32 {
                b'_'
            } else if up <= 0 {
                if col % 11 == 0 {
                    b'|'
                } else if up % 2 == 0 {
                    b'#'
                } else {
                    b'%'
                }
            } else if up == 1 {
                if col % 3 == 1 { b':' } else { b'=' }
            } else if along % 15 == 0 {
                b'|'
            } else if (up - 2) % 4 == 3 {
                b'-'
            } else if (up - 2) % 4 == 1
                && tier % 2 == 0
                && along % 5 == 2
                && chance((along / 15) as f64, tier as f64) > 0.25
            {
                b'o'
            } else {
                let light = 0.8 - 0.3 * u - 0.25 * (1. - up as f64 / tall)
                    + 0.35 * (chance((along / 15) as f64, tier as f64 + 9.) - 0.5);
                if light > 0.7 {
                    b'='
                } else if light > 0.52 {
                    b':'
                } else if light > 0.3 {
                    b'.'
                } else {
                    b'$'
                }
            };
            c.put(x + col as f64, keel - belly + 1. - up as f64, ch, 0.9, 1.);
        }
    }
    for i in 0..(len / 18.).ceil() as i32 {
        if ((t * 4.) as i32 + i) % 4 == 0 {
            c.stamp(&["(*)"], x + 12. + i as f64 * 18., keel - belly, 1., false);
        }
    }
}
