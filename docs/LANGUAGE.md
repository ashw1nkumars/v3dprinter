# v3d language reference

This file is generated from the builtin table in `crates/v3d-lang/src/builtins.rs`. Do not edit it by hand: run `UPDATE_DOCS=1 cargo test -p v3d-lang` to regenerate it.

A part is described by a few lines of text. Names and units are explicit, the result is deterministic, and every error carries a line, a column and a hint.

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

## Constants

- `pi` = 3.141592653589793: the ratio of a circle's circumference to its diameter

## Primitives

### box

`box(w, d?, h?, r=0)`: A box centred on X and Y with its base on the build plate.

| argument | type | default | description |
|---|---|---|---|
| `w` | number | required | size along X |
| `d` | number | optional | size along Y (default: w) |
| `h` | number | optional | size along Z (default: w) |
| `r` | number | 0 | radius that rounds every edge and corner |

Returns a solid. Example:

```
box(60, 40, 5, r=2)
```

### sphere

`sphere(r?, d?)`: A sphere resting on the build plate.

| argument | type | default | description |
|---|---|---|---|
| `r` | number | optional | radius |
| `d` | number | optional | diameter (instead of r) |

Returns a solid. Example:

```
sphere(d=20)
```

### cylinder

`cylinder(r?, h, d?)`: An upright cylinder with its base on the build plate.

| argument | type | default | description |
|---|---|---|---|
| `r` | number | optional | radius |
| `h` | number | required | height |
| `d` | number | optional | diameter (instead of r) |

Returns a solid. Example:

```
cylinder(d=12, h=8)
```

### cone

`cone(r1?, r2?, h, d1?, d2?)`: A cone or frustum with its base on the build plate.

| argument | type | default | description |
|---|---|---|---|
| `r1` | number | optional | bottom radius |
| `r2` | number | optional | top radius (default 0, a point) |
| `h` | number | required | height |
| `d1` | number | optional | bottom diameter (instead of r1) |
| `d2` | number | optional | top diameter (instead of r2) |

Returns a solid. Example:

```
cone(r1=10, r2=4, h=15)
```

### torus

`torus(major, minor)`: A ring lying flat on the build plate.

| argument | type | default | description |
|---|---|---|---|
| `major` | number | required | distance from the centre to the middle of the tube |
| `minor` | number | required | radius of the tube |

Returns a solid. Example:

```
torus(major=12, minor=3)
```

### capsule

`capsule(r?, h, d?)`: An upright cylinder with hemispherical ends, standing on the build plate.

| argument | type | default | description |
|---|---|---|---|
| `r` | number | optional | radius |
| `h` | number | required | total height including both rounded ends |
| `d` | number | optional | diameter (instead of r) |

Returns a solid. Example:

```
capsule(r=4, h=24)
```

## 2D profiles

### rect

`rect(w, h?)`: A rectangle centred on the origin of the profile plane.

| argument | type | default | description |
|---|---|---|---|
| `w` | number | required | size along X |
| `h` | number | optional | size along Y (default: w) |

Returns a 2D profile. Example:

```
rect(20, 10) |> extrude(4)
```

### circle

`circle(r?, d?)`: A circle centred on the origin of the profile plane.

| argument | type | default | description |
|---|---|---|---|
| `r` | number | optional | radius |
| `d` | number | optional | diameter (instead of r) |

Returns a 2D profile. Example:

```
circle(d=16) |> extrude(2)
```

### rounded_rect

`rounded_rect(w, h, r)`: A rectangle with rounded corners.

| argument | type | default | description |
|---|---|---|---|
| `w` | number | required | size along X |
| `h` | number | required | size along Y |
| `r` | number | required | corner radius |

Returns a 2D profile. Example:

```
rounded_rect(30, 20, 4) |> extrude(3)
```

### polygon

`polygon(points)`: A closed polygon through the given points.

| argument | type | default | description |
|---|---|---|---|
| `points` | list of [x, y] points | required | corner points as [x, y] pairs, in order |

Returns a 2D profile. Example:

```
polygon([[0, 0], [20, 0], [0, 12]]) |> extrude(5)
```

### extrude

`extrude(profile, h)`: Push a profile up from the build plate. The profile keeps its own X and Y position.

| argument | type | default | description |
|---|---|---|---|
| `profile` | 2D profile | required | the 2D profile |
| `h` | number | required | height |

Returns a solid. Example:

```
rect(30, 10) |> extrude(6)
```

### revolve

`revolve(profile)`: Spin a profile around the Z axis.

| argument | type | default | description |
|---|---|---|---|
| `profile` | 2D profile | required | the 2D profile; its x is the distance from the Z axis and its y is the height |

Returns a solid. Example:

```
polygon([[4, 0], [10, 0], [10, 3], [6, 12], [4, 12]]) |> revolve()
```

## Booleans

### union

`union(a, b, ..., r=0)`: Join solids. `a + b` is the same without blending.

| argument | type | default | description |
|---|---|---|---|
| `a` | solid | required | first solid |
| `b` | solid | required | second solid |
| `r` | number | 0 | blend distance in mm; 0 keeps the edge sharp (by name only) |
| `...` | solid | optional | more of the same |

Returns a solid. Example:

```
union(box(20, 20, 4), cylinder(d=10, h=12), r=2)
```

### difference

`difference(a, b, ..., r=0)`: Cut every later solid out of the first. `a - b` is the same without blending.

| argument | type | default | description |
|---|---|---|---|
| `a` | solid | required | the solid to cut into |
| `b` | solid | required | the first cutter |
| `r` | number | 0 | blend distance in mm; 0 keeps the edge sharp (by name only) |
| `...` | solid | optional | more of the same |

Returns a solid. Example:

```
difference(box(30, 30, 6), cylinder(d=10, h=20), r=1)
```

### intersection

`intersection(a, b, ..., r=0)`: Keep only the volume all solids share. `a & b` is the same without blending.

| argument | type | default | description |
|---|---|---|---|
| `a` | solid | required | first solid |
| `b` | solid | required | second solid |
| `r` | number | 0 | blend distance in mm; 0 keeps the edge sharp (by name only) |
| `...` | solid | optional | more of the same |

Returns a solid. Example:

```
intersection(sphere(r=12), box(16, 16, 16) |> at(z=2))
```

## Modifiers

### shell

`shell(s, t)`: Hollow a solid. The inside becomes a closed cavity; cut an opening into the wall if you need one.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid to hollow |
| `t` | number | required | wall thickness, measured inwards from the outer surface |

Returns a solid. Example:

```
box(30, 30, 20) |> shell(2)
```

### offset

`offset(s, d)`: Grow or shrink the surface by a distance.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `d` | number | required | distance in mm; positive grows, negative shrinks |

Returns a solid. Example:

```
box(20, 20, 20) |> offset(-1)
```

### round

`round(s, r)`: Round every convex edge and corner. The part grows by r on every side, so start smaller.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `r` | number | required | rounding radius |

Returns a solid. Example:

```
box(16, 16, 16) |> round(2)
```

## Transforms

### at

`at(s, x=0, y=0, z=0)`: Move a solid.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `x` | number | 0 | distance along X in mm |
| `y` | number | 0 | distance along Y in mm |
| `z` | number | 0 | distance along Z in mm |

Returns a solid. Example:

```
sphere(r=5) |> at(10, 0, 0)
```

### rotate

`rotate(s, x=0, y=0, z=0)`: Rotate about the origin, first about X, then Y, then Z. Parts built on the plate swing through z = 0, so move them back up afterwards.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `x` | number | 0 | degrees about the X axis |
| `y` | number | 0 | degrees about the Y axis |
| `z` | number | 0 | degrees about the Z axis |

Returns a solid. Example:

```
cylinder(d=6, h=30) |> rotate(x=90) |> at(z=3)
```

### scale

`scale(s, f)`: Scale uniformly about the origin.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `f` | number | required | uniform scale factor |

Returns a solid. Example:

```
sphere(r=5) |> scale(2)
```

### mirror

`mirror(s, axis)`: Keep the solid and add its reflection across a plane through the origin.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `axis` | axis (x, y or z) | required | x, y or z: the plane through the origin that is the mirror |

Returns a solid. Example:

```
cylinder(d=6, h=10) |> at(x=12) |> mirror(x)
```

## Patterns

### array

`array(s, n, dx=0, dy=0, dz=0)`: A row of copies, centred on the origin.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `n` | number | required | number of copies, 1 to 1000 |
| `dx` | number | 0 | spacing along X |
| `dy` | number | 0 | spacing along Y |
| `dz` | number | 0 | spacing along Z |

Returns a solid. Example:

```
cylinder(d=4, h=6) |> array(5, dx=10)
```

### grid

`grid(s, nx=1, ny=1, nz=1, dx=0, dy=0, dz=0)`: A grid of copies, centred on the origin, at most 4096 copies.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `nx` | number | 1 | copies along X |
| `ny` | number | 1 | copies along Y |
| `nz` | number | 1 | copies along Z |
| `dx` | number | 0 | spacing along X |
| `dy` | number | 0 | spacing along Y |
| `dz` | number | 0 | spacing along Z |

Returns a solid. Example:

```
cylinder(d=3.4, h=20) |> grid(nx=2, ny=2, dx=50, dy=30)
```

### polar

`polar(s, n)`: Copies spread evenly around the Z axis, the first one in place.

| argument | type | default | description |
|---|---|---|---|
| `s` | solid | required | the solid |
| `n` | number | required | number of copies, 1 to 360 |

Returns a solid. Example:

```
box(4, 4, 10) |> at(x=15) |> polar(6)
```

## Math

### sin

`sin(x)`: Sine of an angle in degrees.

| argument | type | default | description |
|---|---|---|---|
| `x` | number | required | angle in degrees |

Returns a number. Example:

```
sphere(r=2) |> at(x=10 * cos(30), y=10 * sin(30))
```

### cos

`cos(x)`: Cosine of an angle in degrees.

| argument | type | default | description |
|---|---|---|---|
| `x` | number | required | angle in degrees |

Returns a number. Example:

```
sphere(r=2) |> at(x=10 * cos(30), y=10 * sin(30))
```

### sqrt

`sqrt(x)`: Square root.

| argument | type | default | description |
|---|---|---|---|
| `x` | number | required | a number, zero or more |

Returns a number. Example:

```
box(sqrt(400), 10, 5)
```

### abs

`abs(x)`: Absolute value.

| argument | type | default | description |
|---|---|---|---|
| `x` | number | required | a number |

Returns a number. Example:

```
box(abs(-20), 10, 5)
```

### min

`min(a, b)`: The smaller of two numbers.

| argument | type | default | description |
|---|---|---|---|
| `a` | number | required | first number |
| `b` | number | required | second number |

Returns a number. Example:

```
box(min(30, 20), 10, 5)
```

### max

`max(a, b)`: The larger of two numbers.

| argument | type | default | description |
|---|---|---|---|
| `a` | number | required | first number |
| `b` | number | required | second number |

Returns a number. Example:

```
box(max(30, 20), 10, 5)
```
