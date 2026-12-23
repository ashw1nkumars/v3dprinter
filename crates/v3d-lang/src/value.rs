use v3d_core::{Profile, Sdf};

#[derive(Clone, Debug)]
pub enum Value {
    Num(f64),
    Solid(Sdf),
    Profile(Profile),
    List(Vec<Value>),
    Axis(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    Solid,
    Profile,
    Points,
    Axis,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Number => "number",
            Kind::Solid => "solid",
            Kind::Profile => "2D profile",
            Kind::Points => "list of [x, y] points",
            Kind::Axis => "axis (x, y or z)",
        }
    }
}

impl Value {
    pub fn describe(&self) -> &'static str {
        match self {
            Value::Num(_) => "a number",
            Value::Solid(_) => "a solid",
            Value::Profile(_) => "a 2D profile",
            Value::List(_) => "a list",
            Value::Axis(_) => "an axis",
        }
    }

    pub fn fits(&self, kind: Kind) -> bool {
        match (self, kind) {
            (Value::Num(_), Kind::Number)
            | (Value::Solid(_), Kind::Solid)
            | (Value::Profile(_), Kind::Profile)
            | (Value::Axis(_), Kind::Axis) => true,
            (Value::List(items), Kind::Points) => items.iter().all(|p| {
                matches!(p, Value::List(xy) if xy.len() == 2 && xy.iter().all(|v| matches!(v, Value::Num(_))))
            }),
            _ => false,
        }
    }
}
