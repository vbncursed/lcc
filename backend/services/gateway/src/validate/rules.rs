//! Typed field rules derived from the typed form schema v2 ([`FormSchemaBody`]),
//! the one parser of the catalog schema.

use std::collections::HashMap;

pub use crate::dto::{FieldKind as Kind, FieldMode as Mode};
use crate::dto::{FormSchemaBody, Initial};

use super::SchemaError;

/// `options_by`: allowed values depend on the value of another field.
#[derive(Debug)]
pub struct DependsOn {
    pub parent: String,
    pub map: HashMap<String, Vec<String>>,
}

#[derive(Debug)]
pub struct Field {
    pub mode: Mode,
    pub kind: Kind,
    /// Allowed values of a select; empty means unrestricted.
    pub options: Vec<String>,
    pub by: Option<DependsOn>,
    /// Default scalar value (used as a parent value when absent); `None` for
    /// derived fields and series, which carry no scalar sample value.
    pub initial: Option<String>,
}

pub fn parse(body: &FormSchemaBody) -> Result<HashMap<String, Field>, SchemaError> {
    let mut rules = HashMap::new();
    for f in &body.fields {
        let field = Field {
            mode: f.mode,
            kind: f.kind,
            options: f.options.clone(),
            by: f.options_by.as_ref().map(|b| DependsOn {
                parent: b.depends_on.clone(),
                map: b.map.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            }),
            initial: match &f.initial {
                Some(Initial::One(s)) => Some(s.clone()),
                _ => None,
            },
        };
        if rules.insert(f.id.clone(), field).is_some() {
            return Err(SchemaError::Malformed(format!(
                "duplicate field id {}",
                f.id
            )));
        }
    }
    for (id, field) in &rules {
        if let Some(by) = &field.by
            && !rules.contains_key(&by.parent)
        {
            return Err(SchemaError::Malformed(format!(
                "field {id}: unknown parent {}",
                by.parent
            )));
        }
    }
    Ok(rules)
}
