//! Minimal command line parsing: positional arguments, `--flag value` and boolean flags.

use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct Parsed {
    pub positional: Vec<String>,
    values: HashMap<String, String>,
    flags: Vec<String>,
}

impl Parsed {
    pub fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }

    pub fn number(&self, name: &str) -> Result<Option<f64>, String> {
        match self.value(name) {
            None => Ok(None),
            Some(v) => v
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n > 0.0)
                .map(Some)
                .ok_or_else(|| format!("--{name} needs a positive number, got `{v}`")),
        }
    }
}

/// `value_flags` take an argument (`--size 800`), `bool_flags` do not. `-o` is the short form
/// of `--out`.
pub fn parse(args: &[String], value_flags: &[&str], bool_flags: &[&str]) -> Result<Parsed, String> {
    let mut p = Parsed::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let name = if a == "-o" {
            Some("out")
        } else {
            a.strip_prefix("--")
        };
        match name {
            Some(n) if value_flags.contains(&n) => {
                let v = it.next().ok_or_else(|| format!("--{n} needs a value"))?;
                p.values.insert(n.to_string(), v.clone());
            }
            Some(n) if bool_flags.contains(&n) => p.flags.push(n.to_string()),
            Some(n) => {
                return Err(format!(
                    "unknown option `{a}` (`--{n}` is not accepted here)"
                ))
            }
            None => p.positional.push(a.clone()),
        }
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parses_values_flags_and_positionals() {
        let p = parse(
            &s(&["part.v3d", "-o", "a.stl", "--resolution", "0.2", "--json"]),
            &["out", "resolution"],
            &["json"],
        )
        .unwrap();
        assert_eq!(p.positional, vec!["part.v3d"]);
        assert_eq!(p.value("out"), Some("a.stl"));
        assert_eq!(p.number("resolution").unwrap(), Some(0.2));
        assert!(p.flag("json") && !p.flag("ascii"));
    }

    #[test]
    fn rejects_unknown_options_and_bad_numbers() {
        assert!(parse(&s(&["--nope"]), &[], &[])
            .unwrap_err()
            .contains("unknown option"));
        assert!(parse(&s(&["--out"]), &["out"], &[])
            .unwrap_err()
            .contains("needs a value"));
        let p = parse(&s(&["--resolution", "-1"]), &["resolution"], &[]).unwrap();
        assert!(p.number("resolution").is_err());
    }
}
