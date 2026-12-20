//! Effective values returned for saved parameters.

use serde_json::Value;

pub(super) fn normalize_saved_params(params: &mut Value) {
    if let Some(value @ Value::String(_)) = params.get_mut("p88") {
        *value = Value::String("Без учета ДТ".to_owned());
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::normalize_saved_params;

    #[test]
    fn saved_p88_is_reported_as_the_value_used_by_calc() {
        let mut params = json!({"p88": "С учетом ДТ", "p1": "x"});
        normalize_saved_params(&mut params);
        assert_eq!(params, json!({"p88": "Без учета ДТ", "p1": "x"}));
        let mut without_p88 = json!({"p1": "x"});
        normalize_saved_params(&mut without_p88);
        assert_eq!(without_p88, json!({"p1": "x"}));
    }
}
