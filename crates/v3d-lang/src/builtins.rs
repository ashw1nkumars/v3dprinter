//! The builtin table: the single source of truth for the language. The evaluator binds
//! arguments from it, `docs/LANGUAGE.md` and the MCP reference are generated from it, and a
//! test compiles every example.

use crate::value::{Kind, Value};
use v3d_core::{vec3, Profile, Sdf, Vec3};

#[derive(Clone, Copy)]
pub enum Def {
    Required,
    Value(f64),
    /// May be left out; the builtin decides what that means.
    Optional,
}

#[derive(Clone, Copy)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub default: Def,
    /// Can only be given by name.
    pub named_only: bool,
    pub doc: &'static str,
}

pub struct Builtin {
    pub name: &'static str,
    pub group: &'static str,
    pub params: &'static [Param],
    /// Extra positional arguments of this kind are collected (union, difference, intersection).
    pub rest: Option<Kind>,
    pub returns: Kind,
    pub summary: &'static str,
    pub example: &'static str,
    pub build: fn(&Bound) -> Result<Value, Issue>,
}

/// A problem with the arguments, reported at the argument when `arg` is set.
pub struct Issue {
    pub arg: Option<&'static str>,
    pub message: String,
    pub hint: Option<String>,
}

impl Issue {
    fn arg(arg: &'static str, message: impl Into<String>) -> Issue {
        Issue {
            arg: Some(arg),
            message: message.into(),
            hint: None,
        }
    }
    fn call(message: impl Into<String>) -> Issue {
        Issue {
            arg: None,
            message: message.into(),
            hint: None,
        }
    }
}

/// Arguments matched to the parameters of one builtin.
pub struct Bound<'a> {
    pub builtin: &'a Builtin,
    pub vals: Vec<Option<Value>>,
    pub rest: Vec<Value>,
}

type R = Result<Value, Issue>;

impl Bound<'_> {
    fn val(&self, name: &str) -> Option<&Value> {
        let i = self
            .builtin
            .params
            .iter()
            .position(|p| p.name == name)
            .expect("parameter exists in the table");
        self.vals[i].as_ref()
    }
    fn num(&self, name: &str) -> Option<f64> {
        match self.val(name) {
            Some(Value::Num(v)) => Some(*v),
            _ => None,
        }
    }
    fn n(&self, name: &str) -> f64 {
        self.num(name).expect("required or defaulted number")
    }
    fn solid(&self, name: &str) -> Sdf {
        match self.val(name) {
            Some(Value::Solid(s)) => s.clone(),
            _ => unreachable!("solid parameter was type checked"),
        }
    }
    fn profile(&self, name: &str) -> Profile {
        match self.val(name) {
            Some(Value::Profile(p)) => p.clone(),
            _ => unreachable!("profile parameter was type checked"),
        }
    }
}

const fn req(name: &'static str, kind: Kind, doc: &'static str) -> Param {
    Param {
        name,
        kind,
        default: Def::Required,
        named_only: false,
        doc,
    }
}
const fn def(name: &'static str, default: f64, doc: &'static str) -> Param {
    Param {
        name,
        kind: Kind::Number,
        default: Def::Value(default),
        named_only: false,
        doc,
    }
}
const fn opt(name: &'static str, doc: &'static str) -> Param {
    Param {
        name,
        kind: Kind::Number,
        default: Def::Optional,
        named_only: false,
        doc,
    }
}
const fn named(name: &'static str, default: f64, doc: &'static str) -> Param {
    Param {
        name,
        kind: Kind::Number,
        default: Def::Value(default),
        named_only: true,
        doc,
    }
}
const fn solid_arg(doc: &'static str) -> Param {
    req("s", Kind::Solid, doc)
}

fn ok(s: Sdf) -> R {
    Ok(Value::Solid(s))
}

fn positive(b: &Bound, name: &'static str) -> Result<f64, Issue> {
    let v = b
        .num(name)
        .ok_or_else(|| Issue::arg(name, format!("`{name}` is missing")))?;
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(Issue::arg(
            name,
            format!("`{name}` must be greater than zero, got {v}"),
        ))
    }
}

fn non_negative(b: &Bound, name: &'static str) -> Result<f64, Issue> {
    let v = b.n(name);
    if v.is_finite() && v >= 0.0 {
        Ok(v)
    } else {
        Err(Issue::arg(
            name,
            format!("`{name}` must not be negative, got {v}"),
        ))
    }
}

fn finite(b: &Bound, name: &'static str) -> Result<f64, Issue> {
    let v = b.n(name);
    if v.is_finite() {
        Ok(v)
    } else {
        Err(Issue::arg(
            name,
            format!("`{name}` must be a finite number"),
        ))
    }
}

/// A size given by `name` or defaulting to `fallback` when left out.
fn size_or(b: &Bound, name: &'static str, fallback: f64) -> Result<f64, Issue> {
    if b.num(name).is_some() {
        positive(b, name)
    } else {
        Ok(fallback)
    }
}

/// A radius given as `r` or as a diameter `d`; exactly one of them.
fn radius(b: &Bound, r: &'static str, d: &'static str) -> Result<f64, Issue> {
    match (b.num(r), b.num(d)) {
        (Some(_), Some(_)) => Err(Issue::arg(
            d,
            format!("give either `{r}` (radius) or `{d}` (diameter), not both"),
        )),
        (Some(_), None) => positive(b, r),
        (None, Some(_)) => Ok(positive(b, d)? / 2.0),
        (None, None) => Err(Issue::call(format!(
            "missing size: give `{r}` (radius) or `{d}` (diameter)"
        ))),
    }
}

/// Like `radius`, but both may be left out (then 0).
fn radius_or_zero(b: &Bound, r: &'static str, d: &'static str) -> Result<f64, Issue> {
    if b.num(r).is_none() && b.num(d).is_none() {
        return Ok(0.0);
    }
    match (b.num(r), b.num(d)) {
        (Some(_), Some(_)) => Err(Issue::arg(
            d,
            format!("give either `{r}` or `{d}`, not both"),
        )),
        (Some(v), None) => {
            if v >= 0.0 && v.is_finite() {
                Ok(v)
            } else {
                Err(Issue::arg(
                    r,
                    format!("`{r}` must not be negative, got {v}"),
                ))
            }
        }
        (None, Some(v)) => {
            if v >= 0.0 && v.is_finite() {
                Ok(v / 2.0)
            } else {
                Err(Issue::arg(
                    d,
                    format!("`{d}` must not be negative, got {v}"),
                ))
            }
        }
        (None, None) => Ok(0.0),
    }
}

fn count(b: &Bound, name: &'static str, max: usize) -> Result<usize, Issue> {
    let v = b.n(name);
    if v.fract() != 0.0 || v < 1.0 || v > max as f64 {
        return Err(Issue::arg(
            name,
            format!("`{name}` must be a whole number from 1 to {max}, got {v}"),
        ));
    }
    Ok(v as usize)
}

fn on_plate(s: Sdf, height: f64) -> Sdf {
    s.translate(vec3(0.0, 0.0, height / 2.0))
}

fn b_box(b: &Bound) -> R {
    let w = positive(b, "w")?;
    let d = size_or(b, "d", w)?;
    let h = size_or(b, "h", w)?;
    let r = non_negative(b, "r")?;
    let max = w.min(d).min(h) / 2.0;
    if r > max {
        return Err(Issue::arg(
            "r",
            format!("corner radius {r} is larger than half the smallest side ({max})"),
        ));
    }
    ok(on_plate(Sdf::cuboid(w, d, h, r), h))
}

fn b_sphere(b: &Bound) -> R {
    let r = radius(b, "r", "d")?;
    ok(Sdf::sphere(r).translate(vec3(0.0, 0.0, r)))
}

fn b_cylinder(b: &Bound) -> R {
    let r = radius(b, "r", "d")?;
    let h = positive(b, "h")?;
    ok(on_plate(Sdf::cylinder(r, h), h))
}

fn b_cone(b: &Bound) -> R {
    let r1 = radius(b, "r1", "d1")?;
    let r2 = radius_or_zero(b, "r2", "d2")?;
    let h = positive(b, "h")?;
    ok(on_plate(Sdf::cone(r1, r2, h), h))
}

fn b_torus(b: &Bound) -> R {
    let (major, minor) = (positive(b, "major")?, positive(b, "minor")?);
    if minor >= major {
        return Err(Issue::arg(
            "minor",
            format!("`minor` ({minor}) must be smaller than `major` ({major})"),
        ));
    }
    ok(Sdf::torus(major, minor).translate(vec3(0.0, 0.0, minor)))
}

fn b_capsule(b: &Bound) -> R {
    let r = radius(b, "r", "d")?;
    let h = positive(b, "h")?;
    if h < 2.0 * r {
        return Err(Issue::arg(
            "h",
            format!("`h` ({h}) must be at least the diameter ({})", 2.0 * r),
        ));
    }
    ok(on_plate(Sdf::capsule(r, h), h))
}

fn b_rect(b: &Bound) -> R {
    let w = positive(b, "w")?;
    Ok(Value::Profile(Profile::rect(w, size_or(b, "h", w)?)))
}

fn b_circle(b: &Bound) -> R {
    Ok(Value::Profile(Profile::circle(radius(b, "r", "d")?)))
}

fn b_rounded_rect(b: &Bound) -> R {
    let (w, h) = (positive(b, "w")?, positive(b, "h")?);
    let r = non_negative(b, "r")?;
    if r > w.min(h) / 2.0 {
        return Err(Issue::arg(
            "r",
            format!("corner radius {r} is larger than half the smallest side"),
        ));
    }
    Ok(Value::Profile(Profile::rounded_rect(w, h, r)))
}

fn b_polygon(b: &Bound) -> R {
    let Some(Value::List(items)) = b.val("points") else {
        unreachable!("points were type checked")
    };
    let pts = items
        .iter()
        .map(|p| match p {
            Value::List(xy) => match (&xy[0], &xy[1]) {
                (Value::Num(x), Value::Num(y)) => [*x, *y],
                _ => unreachable!(),
            },
            _ => unreachable!(),
        })
        .collect();
    Profile::polygon(pts)
        .map(Value::Profile)
        .map_err(|e| Issue::arg("points", e))
}

fn b_extrude(b: &Bound) -> R {
    let h = positive(b, "h")?;
    ok(on_plate(Sdf::extrude(b.profile("profile"), h), h))
}

fn b_revolve(b: &Bound) -> R {
    let p = b.profile("profile");
    if p.bounds()[2] <= 0.0 {
        return Err(Issue::arg(
            "profile",
            "the profile must reach x > 0 (x is the distance from the axis)",
        ));
    }
    ok(Sdf::revolve(p))
}

fn blend(b: &Bound) -> Result<f64, Issue> {
    non_negative(b, "r")
}

fn solids(b: &Bound) -> Vec<Sdf> {
    let mut all = vec![b.solid("a"), b.solid("b")];
    all.extend(b.rest.iter().map(|v| match v {
        Value::Solid(s) => s.clone(),
        _ => unreachable!(),
    }));
    all
}

fn b_union(b: &Bound) -> R {
    let k = blend(b)?;
    let all = solids(b);
    ok(all[1..]
        .iter()
        .fold(all[0].clone(), |acc, s| acc.smooth_union(s, k)))
}

fn b_difference(b: &Bound) -> R {
    let k = blend(b)?;
    let all = solids(b);
    ok(all[1..]
        .iter()
        .fold(all[0].clone(), |acc, s| acc.smooth_difference(s, k)))
}

fn b_intersection(b: &Bound) -> R {
    let k = blend(b)?;
    let all = solids(b);
    ok(all[1..]
        .iter()
        .fold(all[0].clone(), |acc, s| acc.smooth_intersection(s, k)))
}

fn b_shell(b: &Bound) -> R {
    ok(b.solid("s").shell(positive(b, "t")?))
}

fn b_offset(b: &Bound) -> R {
    ok(b.solid("s").offset(finite(b, "d")?))
}

fn b_round(b: &Bound) -> R {
    ok(b.solid("s").round(non_negative(b, "r")?))
}

fn xyz(b: &Bound) -> Result<Vec3, Issue> {
    Ok(vec3(finite(b, "x")?, finite(b, "y")?, finite(b, "z")?))
}

fn b_at(b: &Bound) -> R {
    ok(b.solid("s").translate(xyz(b)?))
}

fn b_rotate(b: &Bound) -> R {
    let a = xyz(b)?;
    ok(b.solid("s").rotate_deg(a.x, a.y, a.z))
}

fn b_scale(b: &Bound) -> R {
    ok(b.solid("s").scale(positive(b, "f")?))
}

fn b_mirror(b: &Bound) -> R {
    match b.val("axis") {
        Some(Value::Axis(a)) => ok(b.solid("s").mirror(*a)),
        _ => unreachable!("axis was type checked"),
    }
}

/// `n` copies spaced by `step`, centred on the origin.
fn centred_array(s: &Sdf, n: usize, step: Vec3) -> Sdf {
    s.linear_array(n, step)
        .translate(step * (-((n - 1) as f64) / 2.0))
}

fn b_array(b: &Bound) -> R {
    let n = count(b, "n", 1000)?;
    let step = vec3(finite(b, "dx")?, finite(b, "dy")?, finite(b, "dz")?);
    if n > 1 && step == Vec3::ZERO {
        return Err(Issue::call("give a spacing: `dx`, `dy` or `dz`"));
    }
    ok(centred_array(&b.solid("s"), n, step))
}

fn b_grid(b: &Bound) -> R {
    let (nx, ny, nz) = (
        count(b, "nx", 1000)?,
        count(b, "ny", 1000)?,
        count(b, "nz", 1000)?,
    );
    if nx * ny * nz > 4096 {
        return Err(Issue::call(format!(
            "a grid may have at most 4096 copies, this one has {}",
            nx * ny * nz
        )));
    }
    let (dx, dy, dz) = (finite(b, "dx")?, finite(b, "dy")?, finite(b, "dz")?);
    for (n, d, name) in [(nx, dx, "dx"), (ny, dy, "dy"), (nz, dz, "dz")] {
        if n > 1 && d == 0.0 {
            return Err(Issue::arg(
                name,
                format!("`{name}` must not be zero when there is more than one copy"),
            ));
        }
    }
    let s = centred_array(&b.solid("s"), nx, vec3(dx, 0.0, 0.0));
    let s = centred_array(&s, ny, vec3(0.0, dy, 0.0));
    ok(centred_array(&s, nz, vec3(0.0, 0.0, dz)))
}

fn b_polar(b: &Bound) -> R {
    ok(b.solid("s").polar_array(count(b, "n", 360)?))
}

fn b_sin(b: &Bound) -> R {
    Ok(Value::Num(finite(b, "x")?.to_radians().sin()))
}

fn b_cos(b: &Bound) -> R {
    Ok(Value::Num(finite(b, "x")?.to_radians().cos()))
}

fn b_sqrt(b: &Bound) -> R {
    Ok(Value::Num(non_negative(b, "x")?.sqrt()))
}

fn b_abs(b: &Bound) -> R {
    Ok(Value::Num(finite(b, "x")?.abs()))
}

fn b_min(b: &Bound) -> R {
    Ok(Value::Num(finite(b, "a")?.min(finite(b, "b")?)))
}

fn b_max(b: &Bound) -> R {
    Ok(Value::Num(finite(b, "a")?.max(finite(b, "b")?)))
}

pub const CONSTANTS: &[(&str, f64, &str)] = &[(
    "pi",
    std::f64::consts::PI,
    "the ratio of a circle's circumference to its diameter",
)];

const XYZ: [Param; 3] = [
    def("x", 0.0, "distance along X in mm"),
    def("y", 0.0, "distance along Y in mm"),
    def("z", 0.0, "distance along Z in mm"),
];

pub static BUILTINS: &[Builtin] = &[
    Builtin {
        name: "box",
        group: "Primitives",
        params: &[
            req("w", Kind::Number, "size along X"),
            opt("d", "size along Y (default: w)"),
            opt("h", "size along Z (default: w)"),
            def("r", 0.0, "radius that rounds every edge and corner"),
        ],
        rest: None,
        returns: Kind::Solid,
        summary: "A box centred on X and Y with its base on the build plate.",
        example: "box(60, 40, 5, r=2)",
        build: b_box,
    },
    Builtin {
        name: "sphere",
        group: "Primitives",
        params: &[opt("r", "radius"), opt("d", "diameter (instead of r)")],
        rest: None,
        returns: Kind::Solid,
        summary: "A sphere resting on the build plate.",
        example: "sphere(d=20)",
        build: b_sphere,
    },
    Builtin {
        name: "cylinder",
        group: "Primitives",
        params: &[opt("r", "radius"), req("h", Kind::Number, "height"), opt("d", "diameter (instead of r)")],
        rest: None,
        returns: Kind::Solid,
        summary: "An upright cylinder with its base on the build plate.",
        example: "cylinder(d=12, h=8)",
        build: b_cylinder,
    },
    Builtin {
        name: "cone",
        group: "Primitives",
        params: &[
            opt("r1", "bottom radius"),
            opt("r2", "top radius (default 0, a point)"),
            req("h", Kind::Number, "height"),
            opt("d1", "bottom diameter (instead of r1)"),
            opt("d2", "top diameter (instead of r2)"),
        ],
        rest: None,
        returns: Kind::Solid,
        summary: "A cone or frustum with its base on the build plate.",
        example: "cone(r1=10, r2=4, h=15)",
        build: b_cone,
    },
    Builtin {
        name: "torus",
        group: "Primitives",
        params: &[
            req("major", Kind::Number, "distance from the centre to the middle of the tube"),
            req("minor", Kind::Number, "radius of the tube"),
        ],
        rest: None,
        returns: Kind::Solid,
        summary: "A ring lying flat on the build plate.",
        example: "torus(major=12, minor=3)",
        build: b_torus,
    },
    Builtin {
        name: "capsule",
        group: "Primitives",
        params: &[opt("r", "radius"), req("h", Kind::Number, "total height including both rounded ends"), opt("d", "diameter (instead of r)")],
        rest: None,
        returns: Kind::Solid,
        summary: "An upright cylinder with hemispherical ends, standing on the build plate.",
        example: "capsule(r=4, h=24)",
        build: b_capsule,
    },
    Builtin {
        name: "rect",
        group: "2D profiles",
        params: &[req("w", Kind::Number, "size along X"), opt("h", "size along Y (default: w)")],
        rest: None,
        returns: Kind::Profile,
        summary: "A rectangle centred on the origin of the profile plane.",
        example: "rect(20, 10) |> extrude(4)",
        build: b_rect,
    },
    Builtin {
        name: "circle",
        group: "2D profiles",
        params: &[opt("r", "radius"), opt("d", "diameter (instead of r)")],
        rest: None,
        returns: Kind::Profile,
        summary: "A circle centred on the origin of the profile plane.",
        example: "circle(d=16) |> extrude(2)",
        build: b_circle,
    },
    Builtin {
        name: "rounded_rect",
        group: "2D profiles",
        params: &[req("w", Kind::Number, "size along X"), req("h", Kind::Number, "size along Y"), req("r", Kind::Number, "corner radius")],
        rest: None,
        returns: Kind::Profile,
        summary: "A rectangle with rounded corners.",
        example: "rounded_rect(30, 20, 4) |> extrude(3)",
        build: b_rounded_rect,
    },
    Builtin {
        name: "polygon",
        group: "2D profiles",
        params: &[req("points", Kind::Points, "corner points as [x, y] pairs, in order")],
        rest: None,
        returns: Kind::Profile,
        summary: "A closed polygon through the given points.",
        example: "polygon([[0, 0], [20, 0], [0, 12]]) |> extrude(5)",
        build: b_polygon,
    },
    Builtin {
        name: "extrude",
        group: "2D profiles",
        params: &[req("profile", Kind::Profile, "the 2D profile"), req("h", Kind::Number, "height")],
        rest: None,
        returns: Kind::Solid,
        summary: "Push a profile up from the build plate. The profile keeps its own X and Y position.",
        example: "rect(30, 10) |> extrude(6)",
        build: b_extrude,
    },
    Builtin {
        name: "revolve",
        group: "2D profiles",
        params: &[req("profile", Kind::Profile, "the 2D profile; its x is the distance from the Z axis and its y is the height")],
        rest: None,
        returns: Kind::Solid,
        summary: "Spin a profile around the Z axis.",
        example: "polygon([[4, 0], [10, 0], [10, 3], [6, 12], [4, 12]]) |> revolve()",
        build: b_revolve,
    },
    Builtin {
        name: "union",
        group: "Booleans",
        params: &[
            req("a", Kind::Solid, "first solid"),
            req("b", Kind::Solid, "second solid"),
            named("r", 0.0, "blend distance in mm; 0 keeps the edge sharp"),
        ],
        rest: Some(Kind::Solid),
        returns: Kind::Solid,
        summary: "Join solids. `a + b` is the same without blending.",
        example: "union(box(20, 20, 4), cylinder(d=10, h=12), r=2)",
        build: b_union,
    },
    Builtin {
        name: "difference",
        group: "Booleans",
        params: &[
            req("a", Kind::Solid, "the solid to cut into"),
            req("b", Kind::Solid, "the first cutter"),
            named("r", 0.0, "blend distance in mm; 0 keeps the edge sharp"),
        ],
        rest: Some(Kind::Solid),
        returns: Kind::Solid,
        summary: "Cut every later solid out of the first. `a - b` is the same without blending.",
        example: "difference(box(30, 30, 6), cylinder(d=10, h=20), r=1)",
        build: b_difference,
    },
    Builtin {
        name: "intersection",
        group: "Booleans",
        params: &[
            req("a", Kind::Solid, "first solid"),
            req("b", Kind::Solid, "second solid"),
            named("r", 0.0, "blend distance in mm; 0 keeps the edge sharp"),
        ],
        rest: Some(Kind::Solid),
        returns: Kind::Solid,
        summary: "Keep only the volume all solids share. `a & b` is the same without blending.",
        example: "intersection(sphere(r=12), box(16, 16, 16) |> at(z=2))",
        build: b_intersection,
    },
    Builtin {
        name: "shell",
        group: "Modifiers",
        params: &[solid_arg("the solid to hollow"), req("t", Kind::Number, "wall thickness, measured inwards from the outer surface")],
        rest: None,
        returns: Kind::Solid,
        summary: "Hollow a solid. The inside becomes a closed cavity; cut an opening into the wall if you need one.",
        example: "box(30, 30, 20) |> shell(2)",
        build: b_shell,
    },
    Builtin {
        name: "offset",
        group: "Modifiers",
        params: &[solid_arg("the solid"), req("d", Kind::Number, "distance in mm; positive grows, negative shrinks")],
        rest: None,
        returns: Kind::Solid,
        summary: "Grow or shrink the surface by a distance.",
        example: "box(20, 20, 20) |> offset(-1)",
        build: b_offset,
    },
    Builtin {
        name: "round",
        group: "Modifiers",
        params: &[solid_arg("the solid"), req("r", Kind::Number, "rounding radius")],
        rest: None,
        returns: Kind::Solid,
        summary: "Round every convex edge and corner. The part grows by r on every side, so start smaller.",
        example: "box(16, 16, 16) |> round(2)",
        build: b_round,
    },
    Builtin {
        name: "at",
        group: "Transforms",
        params: &[solid_arg("the solid"), XYZ[0], XYZ[1], XYZ[2]],
        rest: None,
        returns: Kind::Solid,
        summary: "Move a solid.",
        example: "sphere(r=5) |> at(10, 0, 0)",
        build: b_at,
    },
    Builtin {
        name: "rotate",
        group: "Transforms",
        params: &[
            solid_arg("the solid"),
            def("x", 0.0, "degrees about the X axis"),
            def("y", 0.0, "degrees about the Y axis"),
            def("z", 0.0, "degrees about the Z axis"),
        ],
        rest: None,
        returns: Kind::Solid,
        summary: "Rotate about the origin, first about X, then Y, then Z. Parts built on the plate swing through z = 0, so move them back up afterwards.",
        example: "cylinder(d=6, h=30) |> rotate(x=90) |> at(z=3)",
        build: b_rotate,
    },
    Builtin {
        name: "scale",
        group: "Transforms",
        params: &[solid_arg("the solid"), req("f", Kind::Number, "uniform scale factor")],
        rest: None,
        returns: Kind::Solid,
        summary: "Scale uniformly about the origin.",
        example: "sphere(r=5) |> scale(2)",
        build: b_scale,
    },
    Builtin {
        name: "mirror",
        group: "Transforms",
        params: &[solid_arg("the solid"), req("axis", Kind::Axis, "x, y or z: the plane through the origin that is the mirror")],
        rest: None,
        returns: Kind::Solid,
        summary: "Keep the solid and add its reflection across a plane through the origin.",
        example: "cylinder(d=6, h=10) |> at(x=12) |> mirror(x)",
        build: b_mirror,
    },
    Builtin {
        name: "array",
        group: "Patterns",
        params: &[
            solid_arg("the solid"),
            req("n", Kind::Number, "number of copies, 1 to 1000"),
            def("dx", 0.0, "spacing along X"),
            def("dy", 0.0, "spacing along Y"),
            def("dz", 0.0, "spacing along Z"),
        ],
        rest: None,
        returns: Kind::Solid,
        summary: "A row of copies, centred on the origin.",
        example: "cylinder(d=4, h=6) |> array(5, dx=10)",
        build: b_array,
    },
    Builtin {
        name: "grid",
        group: "Patterns",
        params: &[
            solid_arg("the solid"),
            def("nx", 1.0, "copies along X"),
            def("ny", 1.0, "copies along Y"),
            def("nz", 1.0, "copies along Z"),
            def("dx", 0.0, "spacing along X"),
            def("dy", 0.0, "spacing along Y"),
            def("dz", 0.0, "spacing along Z"),
        ],
        rest: None,
        returns: Kind::Solid,
        summary: "A grid of copies, centred on the origin, at most 4096 copies.",
        example: "cylinder(d=3.4, h=20) |> grid(nx=2, ny=2, dx=50, dy=30)",
        build: b_grid,
    },
    Builtin {
        name: "polar",
        group: "Patterns",
        params: &[solid_arg("the solid"), req("n", Kind::Number, "number of copies, 1 to 360")],
        rest: None,
        returns: Kind::Solid,
        summary: "Copies spread evenly around the Z axis, the first one in place.",
        example: "box(4, 4, 10) |> at(x=15) |> polar(6)",
        build: b_polar,
    },
    Builtin {
        name: "sin",
        group: "Math",
        params: &[req("x", Kind::Number, "angle in degrees")],
        rest: None,
        returns: Kind::Number,
        summary: "Sine of an angle in degrees.",
        example: "sphere(r=2) |> at(x=10 * cos(30), y=10 * sin(30))",
        build: b_sin,
    },
    Builtin {
        name: "cos",
        group: "Math",
        params: &[req("x", Kind::Number, "angle in degrees")],
        rest: None,
        returns: Kind::Number,
        summary: "Cosine of an angle in degrees.",
        example: "sphere(r=2) |> at(x=10 * cos(30), y=10 * sin(30))",
        build: b_cos,
    },
    Builtin {
        name: "sqrt",
        group: "Math",
        params: &[req("x", Kind::Number, "a number, zero or more")],
        rest: None,
        returns: Kind::Number,
        summary: "Square root.",
        example: "box(sqrt(400), 10, 5)",
        build: b_sqrt,
    },
    Builtin {
        name: "abs",
        group: "Math",
        params: &[req("x", Kind::Number, "a number")],
        rest: None,
        returns: Kind::Number,
        summary: "Absolute value.",
        example: "box(abs(-20), 10, 5)",
        build: b_abs,
    },
    Builtin {
        name: "min",
        group: "Math",
        params: &[req("a", Kind::Number, "first number"), req("b", Kind::Number, "second number")],
        rest: None,
        returns: Kind::Number,
        summary: "The smaller of two numbers.",
        example: "box(min(30, 20), 10, 5)",
        build: b_min,
    },
    Builtin {
        name: "max",
        group: "Math",
        params: &[req("a", Kind::Number, "first number"), req("b", Kind::Number, "second number")],
        rest: None,
        returns: Kind::Number,
        summary: "The larger of two numbers.",
        example: "box(max(30, 20), 10, 5)",
        build: b_max,
    },
];

pub fn find(name: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.name == name)
}

/// `cylinder(r?, h, d?)`: required names plain, optional ones with `?`, defaults as `name=value`.
pub fn signature(b: &Builtin) -> String {
    let mut parts: Vec<String> = b
        .params
        .iter()
        .map(|p| match p.default {
            Def::Required => p.name.to_string(),
            Def::Optional => format!("{}?", p.name),
            Def::Value(v) => format!("{}={}", p.name, v),
        })
        .collect();
    if b.rest.is_some() {
        let at = b
            .params
            .iter()
            .position(|p| p.named_only)
            .unwrap_or(parts.len());
        parts.insert(at, "...".to_string());
    }
    format!("{}({})", b.name, parts.join(", "))
}
