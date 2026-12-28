use super::{
    content::number,
    expression::Expression,
    fragment::{Fragment, Part},
};

#[test]
fn visual_shares_named_ranges_and_calculations_across_tabs() {
    let model = Fragment::parse(concat!(
        "<section data-tab='Queue'><output data-expr='max(0,18-pool/0.4)'></output></section>",
        "<label>Connections<input type='range' name='pool' min='1' max='12' value='5'></label>",
        "<section data-tab='Capacity'><meter max='30' data-expr='pool/0.4'></meter></section>",
        "<details open><summary>Assumptions</summary>400 ms</details>",
    ))
    .unwrap();
    assert_eq!(model.tabs[0].0, "Queue");
    assert_eq!(model.tabs[1].0, "Capacity");
    assert_eq!(model.disclosures, [true]);
    let pool = &model.sliders[0];
    assert_eq!(pool.label, "Connections");
    let Part::Reading { value: queue, .. } = &model.tabs[0].1[0] else {
        panic!()
    };
    let Part::Reading {
        value: capacity,
        meter,
        ..
    } = &model.tabs[1].1[0]
    else {
        panic!()
    };
    assert_eq!(*meter, Some((0., 30.)));
    assert_eq!(queue.evaluate(&[pool.initial]), 5.5);
    let next = pool.value(pool.position(pool.initial) + 3.);
    assert_eq!(queue.evaluate(&[next]), 0.);
    assert_eq!(capacity.evaluate(&[next]), 20.);
}

#[test]
fn arithmetic_is_local_bounded_and_reports_undefined_results() {
    let calculate = |expr| Expression::parse(expr, &[]).unwrap().evaluate(&[]);
    assert_eq!(calculate("min(-2,-3)*(4+2)"), -18.);
    assert_eq!(calculate("12/2/3-1-.5"), 0.5);
    assert_eq!(number(calculate("max(0,0/0)")), "—");
    assert_eq!(number(calculate("1/0")), "—");
    assert_eq!(number(calculate("1/3")), "0.3333333333");
    assert_eq!(number(12345678901.), "12,345,678,900");
    for invalid in [
        "",
        "x",
        "Math.random()",
        "constructor.constructor(1)",
        "1+",
        "2(4)",
        "min(1)",
        "2e3",
        "1.2.3",
    ] {
        assert!(Expression::parse(invalid, &[]).is_none(), "{invalid}");
    }
    assert!(Expression::parse(&format!("{}1", "-".repeat(63)), &[]).is_some());
    assert!(Expression::parse(&format!("{}1", "-".repeat(64)), &[]).is_none());
    assert!(Expression::parse(&"1".repeat(241), &[]).is_none());
}

#[test]
fn unsupported_markup_is_never_partially_rendered() {
    for source in [
        "<script>alert(1)</script>",
        "<img src='http://127.0.0.1/'>",
        "<iframe srcdoc='x'></iframe>",
        "<svg><a href='https://example.org'>x</a></svg>",
        "<p style='background:url(a)'>x</p>",
        "<details ontoggle='run()'>x</details>",
        "<form><input name='x'></form>",
        "<input type='text' name='x'>",
        "<input name='x' type='range' step='0'>",
        "<input type='range' name='x' max='1e13'>",
        "<input type='range' name=' x '>",
        "<input type='range' name='x'><input type='range' name='x'>",
        "<output data-expr='x'><input type='range' name='x'></output>",
        "<output data-expr='missing'></output>",
        "<meter min='2' value='0'></meter>",
        "<section data-tab='A'></section><section data-tab='A'></section>",
        "<div><section data-tab='A'></section></div>",
        "<label>Empty</label>",
        "<p>good</p><a href='/tmp/file'>bad</a>",
        "<p id='a' id='b'>text</p>",
        " ",
        "<!-- only a comment -->",
        "<div",
    ] {
        assert!(Fragment::parse(source).is_none(), "{source}");
    }
}

#[test]
fn budgets_count_utf16_nodes_depth_inputs_and_views() {
    let sliders = |n| {
        (0..n)
            .map(|i| format!("<input type=range name=x{i}>"))
            .collect::<String>()
    };
    let tabs = |n| {
        (0..n)
            .map(|i| format!("<section data-tab='{i}'></section>"))
            .collect::<String>()
    };
    let nested = |n| format!("{}x{}", "<div>".repeat(n), "</div>".repeat(n));
    for (allowed, over) in [
        ("🦀".repeat(8192), "🦀".repeat(8193)),
        ("<br>".repeat(384), "<br>".repeat(385)),
        (nested(12), nested(13)),
        (sliders(12), sliders(13)),
        (tabs(8), tabs(9)),
    ] {
        assert!(Fragment::parse(&allowed).is_some(), "{:.40}", allowed);
        assert!(Fragment::parse(&over).is_none(), "{:.40}", over);
    }
}

#[test]
fn slider_ticks_retain_decimal_steps_and_large_offsets() {
    let model = Fragment::parse(concat!(
        "<input type=range name=x min=-1 step=0.1 max=1>",
        "<input type=range name=y min=999999999999 step=0.25 max=1000000000000>",
    ))
    .unwrap();
    let x = &model.sliders[0];
    let y = &model.sliders[1];
    assert_eq!(x.value(x.position(-0.5)), -0.5);
    assert_eq!(y.value(y.position(y.min) + 1.), 999999999999.25);
}
