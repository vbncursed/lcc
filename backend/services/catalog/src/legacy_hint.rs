//! Recover a verified constant hint from the requested catalog version.

use serde_json::{Value, json};

fn field(schema: &Value) -> Option<&Value> {
    schema
        .get("fields")?
        .as_array()?
        .iter()
        .find(|f| f["id"] == "p75")
}

pub(crate) fn needs_recovery(schema: &Value) -> bool {
    field(schema).is_some()
}

pub(crate) fn recover(
    schema: &mut Value,
    row: Option<&Value>,
    template: Option<&export_model::ExportTemplate>,
) {
    let hint = row
        .and_then(|r| r.get("G"))
        .and_then(|g| g.get("f"))
        .and_then(Value::as_str)
        .and_then(|formula| {
            template.and_then(|t| export_model::p75_hint::literal(formula, &t.scrub))
        });
    let Some(field) = schema
        .get_mut("fields")
        .and_then(Value::as_array_mut)
        .and_then(|fields| fields.iter_mut().find(|f| f["id"] == "p75"))
    else {
        return;
    };
    field["hint"] = json!(hint.as_deref().unwrap_or(""));
    field["hint_static"] = json!(hint.is_some());
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORMULA: &str = "CONCATENATE(Нормативы!$G$136,\": \",VLOOKUP('2. Модель'!$C$55,'БД САРЕХ Сталь'!$F$143:$AP$143,Нормативы!$K$136,0),\". Безопасный остаток\")";

    #[test]
    fn recovers_only_verified_literal_from_version_row() {
        let template = export_model::ExportTemplate {
            parts: std::collections::BTreeMap::default(),
            manifest: export_model::Manifest::default(),
            scrub: export_model::ScrubRules::new(vec!["Данные".into()]),
        };
        let mut schema = json!({"fields":[{"id":"p75","hint":"старый кэш"}]});
        recover(
            &mut schema,
            Some(&json!({"G":{"f":FORMULA,"v":"закрытый кэш"}})),
            Some(&template),
        );
        assert_eq!(schema["fields"][0]["hint"], "Безопасный остаток");
        assert_eq!(schema["fields"][0]["hint_static"], true);
        assert!(needs_recovery(&schema));

        let mut unsafe_schema = json!({"fields":[{"id":"p75","hint":"старый кэш"}]});
        recover(
            &mut unsafe_schema,
            Some(&json!({"G":{"f":"CONCATENATE(\"http://secret.local\")"}})),
            Some(&template),
        );
        assert_eq!(unsafe_schema["fields"][0]["hint"], "");
        assert_eq!(unsafe_schema["fields"][0]["hint_static"], false);
        recover(&mut unsafe_schema, None, Some(&template));
        assert_eq!(unsafe_schema["fields"][0]["hint"], "");
        let hidden = FORMULA.replace("Безопасный остаток", "См. Данные");
        recover(
            &mut unsafe_schema,
            Some(&json!({"G":{"f":hidden}})),
            Some(&template),
        );
        assert_eq!(unsafe_schema["fields"][0]["hint"], "");
        recover(&mut schema, Some(&json!({"G":{"f":FORMULA}})), None);
        assert_eq!(schema["fields"][0]["hint"], "");
    }
}
