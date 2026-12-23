//! `docs/LANGUAGE.md` and the MCP reference, generated from the builtin table.

use crate::builtins::{signature, Def, BUILTINS, CONSTANTS};
use std::fmt::Write;

const INTRO: &str = "A part is described by a few lines of text. Names and units are explicit, the result \
is deterministic, and every error carries a line, a column and a hint.

```
# 60 x 40 mounting plate with four holes and a boss
let plate = box(60, 40, 5, r=2)
let hole  = cylinder(d=3.4, h=20)
let boss  = cylinder(d=12, h=12) |> at(0, 0, 0)

plate + boss
  - hole |> grid(nx=2, ny=2, dx=50, dy=30)
  - cylinder(d=6, h=30)
```

## Syntax

- `# comment` runs to the end of the line.
- `let name = expression` gives a value a name. Names are used by writing them.
- Numbers are plain (`12`, `3.5`, `1e3`). `12mm` and `90deg` are accepted; lengths are always millimetres and angles are degrees.
- Arguments can be positional or named: `box(60, 40, 5, r=2)` or `box(w=60, d=40, h=5, r=2)`.
- Operators on solids: `a + b` union, `a - b` difference, `a & b` intersection.
- Operators on numbers: `+ - * /`, unary `-`, and parentheses.
- `x |> f(args)` calls `f` with `x` as its first argument, so `a |> at(5, 0, 0)` is `at(a, 5, 0, 0)`.
- Lists are written `[1, 2]`; a polygon takes a list of `[x, y]` points.
- A line that starts with `+`, `-`, `*`, `/`, `&` or `|>` continues the previous line. Line breaks inside brackets are ignored.
- Precedence, loosest first: `+ -`, then `&`, then `* /`, then `|>`. Use parentheses to change it: `(a + b) |> at(5)` moves both.
- The part is what the top-level expressions build; if there are several they are joined into one part. A file that only contains `let` lines has no part.

## Conventions

- Units are millimetres, Z is up, and the build plate is the plane z = 0.
- Primitives are centred on X and Y with their base at z = 0, so a part sits on the plate until it is moved.
- The finished part is cut off at z = 0: anything below the build plate is discarded, so blends and offsets cannot bulge under the plate. Move a part up if you want all of it.
- `array` and `grid` are centred on the origin; `polar` keeps the first copy in place and turns the rest around the Z axis.
- Surfaces thinner than the meshing cell (by default the longest side of the part divided by 160) may be lost or rounded; set a smaller cell size when exporting.
";

pub fn reference_markdown() -> String {
    let mut s = String::from(
        "# v3d language reference\n\nThis file is generated from the builtin table in `crates/v3d-lang/src/builtins.rs`. \
Do not edit it by hand: run `UPDATE_DOCS=1 cargo test -p v3d-lang` to regenerate it.\n\n",
    );
    s.push_str(INTRO);
    s.push_str("\n## Constants\n\n");
    for (name, value, doc) in CONSTANTS {
        let _ = writeln!(s, "- `{name}` = {value}: {doc}");
    }
    let mut groups: Vec<&str> = Vec::new();
    for b in BUILTINS {
        if !groups.contains(&b.group) {
            groups.push(b.group);
        }
    }
    for group in groups {
        let _ = writeln!(s, "\n## {group}");
        for b in BUILTINS.iter().filter(|b| b.group == group) {
            let _ = writeln!(s, "\n### {}\n\n`{}`: {}\n", b.name, signature(b), b.summary);
            s.push_str("| argument | type | default | description |\n|---|---|---|---|\n");
            for p in b.params {
                let default = match p.default {
                    Def::Required => "required".to_string(),
                    Def::Optional => "optional".to_string(),
                    Def::Value(v) => v.to_string(),
                };
                let by_name = if p.named_only { " (by name only)" } else { "" };
                let _ = writeln!(
                    s,
                    "| `{}` | {} | {} | {}{} |",
                    p.name,
                    p.kind.name(),
                    default,
                    p.doc,
                    by_name
                );
            }
            if let Some(kind) = b.rest {
                let _ = writeln!(
                    s,
                    "| `...` | {} | optional | more of the same |",
                    kind.name()
                );
            }
            let _ = writeln!(
                s,
                "\nReturns a {}. Example:\n\n```\n{}\n```",
                b.returns.name(),
                b.example
            );
        }
    }
    s
}
