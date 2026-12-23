use v3d_core::{vec3, Sdf};
use v3d_lang::{builtins::BUILTINS, check, compile, Diagnostic};

const PLATE: &str = "# 60 x 40 mounting plate with four holes and a boss
let plate = box(60, 40, 5, r=2)
let hole  = cylinder(d=3.4, h=20)
let boss  = cylinder(d=12, h=12) |> at(0, 0, 0)

plate + boss
  - hole |> grid(nx=2, ny=2, dx=50, dy=30)
  - cylinder(d=6, h=30)
";

fn part(src: &str) -> Sdf {
    match compile(src) {
        Ok(p) => p.sdf,
        Err(e) => panic!(
            "{src}\n{}",
            e.iter()
                .map(|d| d.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        ),
    }
}

fn errors(src: &str) -> Vec<Diagnostic> {
    compile(src)
        .err()
        .unwrap_or_else(|| panic!("expected errors for {src:?}"))
}

fn inside(s: &Sdf, x: f64, y: f64, z: f64) -> bool {
    s.eval(vec3(x, y, z)) < 0.0
}

#[test]
fn the_mounting_plate_example_builds_the_right_part() {
    let s = part(PLATE);
    assert!(inside(&s, 20.0, 0.0, 2.5), "plate body");
    assert!(inside(&s, 4.5, 0.0, 8.0), "boss wall");
    assert!(!inside(&s, 0.0, 0.0, 2.5), "centre bore");
    for (x, y) in [(25.0, 15.0), (-25.0, 15.0), (25.0, -15.0), (-25.0, -15.0)] {
        assert!(!inside(&s, x, y, 2.5), "hole at {x},{y}");
        assert!(inside(&s, x + 3.0, y, 2.5), "material beside the hole");
    }
    assert!(
        !inside(&s, 20.0, 0.0, 6.0),
        "above the plate away from the boss"
    );
}

#[test]
fn primitives_sit_on_the_build_plate_and_are_centred() {
    for src in [
        "box(10, 20, 30)",
        "sphere(r=7)",
        "cylinder(d=10, h=5)",
        "cone(r1=6, r2=2, h=9)",
        "torus(major=10, minor=2)",
        "capsule(r=3, h=12)",
        "rect(10, 6) |> extrude(4)",
    ] {
        let b = part(src).bounds();
        assert!(b.min.z.abs() < 1e-9, "{src}: base at {}", b.min.z);
        assert!(
            (b.min.x + b.max.x).abs() < 1e-9 && (b.min.y + b.max.y).abs() < 1e-9,
            "{src}"
        );
    }
}

#[test]
fn units_math_and_constants() {
    let s = part("box(10mm, 2 * 5, 20 / 4 + 1, r=0.5)");
    let b = s.bounds();
    assert!((b.size().x - 10.0).abs() < 1e-9 && (b.size().z - 6.0).abs() < 1e-9);
    let s = part("sphere(r=1) |> at(x=10 * cos(60), y=10 * sin(30), z=-pi)");
    assert!((s.bounds().center().x - 5.0).abs() < 1e-9);
    assert!((s.bounds().center().y - 5.0).abs() < 1e-9);
    let s = part("rotate(box(10, 2, 2), z=90deg)");
    assert!(s.bounds().size().y > 9.9);
}

#[test]
fn pipes_apply_to_the_first_argument_and_precedence_holds() {
    let a = part("sphere(r=2) |> at(10)");
    let b = part("at(sphere(r=2), 10)");
    assert_eq!(a.bounds(), b.bounds());
    // `|>` binds tighter than `+`: only the second sphere moves
    let s = part("sphere(r=2) + sphere(r=2) |> at(10)");
    assert!(inside(&s, 0.0, 0.0, 2.0) && inside(&s, 10.0, 0.0, 2.0));
    let moved = part("(sphere(r=2) + sphere(r=2)) |> at(10)");
    assert!(!inside(&moved, 0.0, 0.0, 2.0));
    // `&` binds tighter than `+`
    let s = part("box(10) + box(10) |> at(5) & box(4)");
    assert!(inside(&s, 4.0, 0.0, 2.0));
}

#[test]
fn several_top_level_expressions_are_joined() {
    let s = part("sphere(r=2)\nsphere(r=2) |> at(10)");
    assert!(inside(&s, 0.0, 0.0, 2.0) && inside(&s, 10.0, 0.0, 2.0));
}

#[test]
fn booleans_modifiers_and_patterns_behave() {
    let s = part("cylinder(d=4, h=6) |> array(3, dx=10)");
    for x in [-10.0, 0.0, 10.0] {
        assert!(inside(&s, x, 0.0, 3.0));
    }
    let s = part("box(4, 4, 10) |> at(x=15) |> polar(4)");
    assert!(inside(&s, 0.0, 15.0, 5.0) && inside(&s, -15.0, 0.0, 5.0));
    let s = part("difference(box(30, 30, 6), cylinder(d=10, h=20), r=1)");
    assert!(!inside(&s, 0.0, 0.0, 3.0));
    let s = part("box(30, 30, 20) |> shell(2)");
    assert!(!inside(&s, 0.0, 0.0, 10.0) && inside(&s, 14.0, 0.0, 10.0));
    let s = part("cylinder(d=6, h=10) |> at(x=12) |> mirror(x)");
    assert!(inside(&s, -12.0, 0.0, 5.0) && inside(&s, 12.0, 0.0, 5.0));
    let s = part("polygon([[4, 0], [10, 0], [10, 3], [6, 12], [4, 12]]) |> revolve()");
    assert!(inside(&s, 7.0, 0.0, 1.0) && !inside(&s, 0.0, 0.0, 1.0));
}

#[test]
fn unknown_argument_names_the_alternatives() {
    let e = errors("cylinder(radius=4, h=10)");
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].message, "unknown argument `radius` for cylinder");
    assert_eq!(e[0].hint.as_deref(), Some("did you mean `r` or `d`?"));
    assert_eq!((e[0].span.line, e[0].span.col), (1, 10));
    assert_eq!(e[0].actual.as_deref(), Some("radius"));
    assert!(e[0].expected.as_deref().unwrap().contains("r, h, d"));
}

#[test]
fn unknown_names_suggest_the_closest_builtin() {
    let e = errors("cylindr(d=4, h=10)");
    assert!(e[0].message.contains("unknown function `cylindr`"));
    assert_eq!(e[0].hint.as_deref(), Some("did you mean `cylinder`?"));
    let e = errors("let plate = box(10)\nplte + box(5)");
    assert!(e[0].message.contains("unknown name `plte`"));
    assert!(e[0].hint.as_deref().unwrap().contains("plate"));
    assert_eq!(e[0].span.line, 2);
}

#[test]
fn argument_problems_are_specific() {
    let e = errors("cylinder(d=4)");
    assert!(e[0].message.contains("missing argument `h` for cylinder"));
    assert!(e[0].hint.as_deref().unwrap().contains("example:"));
    let e = errors("cylinder(r=2, d=4, h=5)");
    assert!(e[0]
        .message
        .contains("either `r` (radius) or `d` (diameter)"));
    let e = errors("cylinder(r=-2, h=5)");
    assert!(e[0].message.contains("`r` must be greater than zero"));
    assert_eq!((e[0].span.line, e[0].span.col), (1, 12));
    let e = errors("box(10, 10, 10, r=9)");
    assert!(e[0].message.contains("larger than half the smallest side"));
    let e = errors("box(1, 2, 3, 4, 5)");
    assert!(e[0].message.contains("too many arguments for `box`"));
    let e = errors("box(w=10, w=3)");
    assert!(e[0].message.contains("given twice"));
    let e = errors("sphere()");
    assert!(e[0].message.contains("give `r` (radius) or `d` (diameter)"));
    let e = errors("box(10) |> array(2000, dx=1)");
    assert!(e[0].message.contains("1 to 1000"));
}

#[test]
fn type_mismatches_say_what_was_expected() {
    let e = errors("sphere(r=\"a\")");
    assert!(e[0].message.contains("unexpected character"));
    let e = errors("box(sphere(r=2))");
    assert_eq!(e[0].expected.as_deref(), Some("number"));
    assert_eq!(e[0].actual.as_deref(), Some("a solid"));
    let e = errors("rect(10) |> at(5)");
    assert!(e[0].hint.as_deref().unwrap().contains("extrude"));
    let e = errors("box(10) + 5");
    assert!(e[0]
        .message
        .contains("cannot use `+` between a solid and a number"));
    let e = errors("circle(r=3)");
    assert!(
        e[0].message.contains("not a solid") && e[0].hint.as_deref().unwrap().contains("extrude")
    );
    let e = errors("let a = 5\na(3)");
    assert!(e[0].message.contains("`a` is a number, not a function"));
    let e = errors("box");
    assert!(e[0].message.contains("is a function and needs arguments"));
    let e = errors("box(10) |> mirror(q)");
    assert!(e[0].hint.as_deref().unwrap().contains("x, y or z"));
    let e = errors("polygon([[0, 0], [1, 1]]) |> extrude(2)");
    assert!(e[0].message.contains("at least 3 points"));
    let e = errors("box(10 / 0)");
    assert!(e[0].message.contains("division by zero"));
}

#[test]
fn programs_without_a_part_explain_why() {
    let e = errors("let a = box(10)");
    assert!(e[0].message.contains("does not produce a part"));
    let e = errors("# only a comment\n");
    assert!(e[0].message.contains("does not produce a part"));
}

#[test]
fn one_mistake_is_reported_once_and_independent_mistakes_all_show() {
    let e = errors("let a = cylindr(d=1, h=1)\na + box(5)\nlet b = sphere(r=-1)\nbox(3, 3, 3)");
    assert_eq!(e.len(), 2, "{e:?}");
    assert_eq!((e[0].span.line, e[1].span.line), (1, 3));
}

#[test]
fn parse_errors_have_positions() {
    let e = errors("box(10, 20\nsphere(3)");
    assert!(e[0].message.contains("expected `,` or `)`"));
    assert_eq!(e[0].span.line, 2);
}

#[test]
fn check_returns_diagnostics_or_nothing() {
    assert!(check("box(10)").is_empty());
    assert_eq!(check("box(").len(), 1);
}

#[test]
fn every_builtin_example_compiles() {
    for b in BUILTINS {
        let src = b.example;
        match compile(src) {
            Ok(p) => assert!(p.sdf.bounds().size().max_elem() > 0.0, "{}", b.name),
            Err(e) => panic!("example for {} does not compile: {src}\n{:?}", b.name, e),
        }
    }
}

#[test]
fn builtin_names_are_unique_and_documented() {
    let mut names: Vec<_> = BUILTINS.iter().map(|b| b.name).collect();
    names.sort();
    let n = names.len();
    names.dedup();
    assert_eq!(n, names.len());
    for b in BUILTINS {
        assert!(!b.summary.is_empty() && !b.example.is_empty() && !b.params.is_empty());
        assert!(b.params.iter().all(|p| !p.doc.is_empty()), "{}", b.name);
    }
}

#[test]
fn deep_expressions_do_not_overflow_the_stack() {
    let src = (0..5000).map(|_| "box(1)").collect::<Vec<_>>().join(" + ");
    let e = errors(&src);
    assert!(e[0].message.contains("too long"));
}

#[test]
fn nothing_ends_up_below_the_build_plate() {
    let s = part("sphere(r=5) |> at(z=-3)");
    assert!(s.bounds().min.z >= 0.0);
    assert!(!inside(&s, 0.0, 0.0, -1.0) && inside(&s, 0.0, 0.0, 1.0));
    // a part that is already on the plate is left alone
    assert_eq!(part("box(10)").bounds().min.z, 0.0);
}

#[test]
fn smooth_blend_of_flush_bottoms_does_not_seal_a_hole_drilled_from_below() {
    let knob = "union(cylinder(d=30, h=14), cylinder(d=18, h=20), r=2) - box(2, 2, 16) |> at(x=15) |> polar(24) - cylinder(d=6, h=12)";
    let s = part(knob);
    assert!(s.bounds().min.z >= 0.0);
    let m = v3d_core::mesh_sdf(&s, &v3d_core::MeshOptions::default()).unwrap();
    let v = m.validate();
    assert!(v.is_valid(), "{:?}", v.problems());
    assert_eq!((v.shells, v.sealed_cavities), (1, 0));
    assert!(
        m.bounds().unwrap().min.z >= -0.05,
        "z min {} (within a fraction of a cell of the plate)",
        m.bounds().unwrap().min.z
    );
    assert!(!inside(&s, 0.0, 0.0, 1.0), "the bore is open from below");
}
