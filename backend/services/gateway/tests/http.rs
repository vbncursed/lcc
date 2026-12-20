//! HTTP behaviour against in-process fake gRPC upstreams.
#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting, clippy::too_many_arguments)] // why: test code

mod support;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde_json::{Value, json};
use support::{Harness, USER, now, public_pem, signing_key, token_with};
use tonic::Code;

async fn get_with(h: &Harness, token: &str) -> support::Reply {
    h.send("GET", "/api/v1/assessments", Some(token), &[], None)
        .await
}

fn assert_unauthenticated(r: &support::Reply) {
    assert_eq!(r.status, 401, "{:?}", r.body);
    assert_eq!(r.body["code"], "unauthenticated");
}

#[tokio::test]
async fn expired_jwt_is_401() {
    let h = Harness::new().await;
    let t = token_with(&h.key, USER, now() - 5);
    assert_unauthenticated(&get_with(&h, &t).await);
}

#[tokio::test]
async fn token_signed_by_other_key_is_401() {
    let h = Harness::new().await;
    let t = token_with(&signing_key(9), USER, now() + 600);
    assert_unauthenticated(&get_with(&h, &t).await);
}

#[tokio::test]
async fn alg_none_token_is_401() {
    let h = Harness::new().await;
    let enc = |v: Value| URL_SAFE_NO_PAD.encode(v.to_string());
    let t = format!(
        "{}.{}.",
        enc(json!({"alg": "none", "typ": "JWT"})),
        enc(json!({"sub": USER, "exp": now() + 600}))
    );
    assert_unauthenticated(&get_with(&h, &t).await);
}

#[tokio::test]
async fn hs256_confusion_token_is_401() {
    let h = Harness::new().await;
    let pem = public_pem(&h.key);
    let t = jsonwebtoken::encode(
        &Header::new(Algorithm::HS256),
        &json!({"sub": USER, "exp": now() + 600}),
        &EncodingKey::from_secret(pem.as_bytes()).unwrap(),
    )
    .unwrap();
    assert_unauthenticated(&get_with(&h, &t).await);
}

#[tokio::test]
async fn non_uuid_sub_is_401() {
    let h = Harness::new().await;
    let t = token_with(&h.key, "not-a-uuid", now() + 600);
    assert_unauthenticated(&get_with(&h, &t).await);
}

#[tokio::test]
async fn jwt_before_public_key_is_503() {
    let h = Harness::with_keys(false).await;
    let r = get_with(&h, &h.token()).await;
    assert_eq!(r.status, 503);
    assert_eq!(r.body["code"], "unavailable");
}

#[tokio::test]
async fn not_ready_until_public_key_loaded() {
    let h = Harness::with_keys(false).await;
    assert_eq!(h.send("GET", "/health", None, &[], None).await.status, 200);
    assert_eq!(h.send("GET", "/ready", None, &[], None).await.status, 503);
    h.keys
        .set(jsonwebtoken::DecodingKey::from_ed_pem(public_pem(&h.key).as_bytes()).unwrap());
    assert_eq!(h.send("GET", "/ready", None, &[], None).await.status, 200);
}

#[tokio::test]
async fn protected_routes_require_bearer() {
    let h = Harness::new().await;
    let spec = h.send("GET", "/openapi.json", None, &[], None).await.body;
    let mut checked = 0;
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            let concrete = path.replace("{id}", USER);
            let r = h
                .send(&method.to_uppercase(), &concrete, None, &[], Some("{}"))
                .await;
            if path == "/api/v1/auth/logout" {
                assert!(op.get("security").is_some(), "logout needs a token");
                assert_eq!(r.status, 401);
            } else if path.starts_with("/api/v1/auth/") {
                assert!(op.get("security").is_none(), "{path} must be public");
                // refresh answers 401 itself when the cookie is missing.
                if path != "/api/v1/auth/refresh" {
                    assert_ne!(r.status, 401, "{method} {path}");
                }
            } else {
                assert!(
                    op.get("security").is_some(),
                    "{method} {path} lacks security"
                );
                assert_eq!(r.status, 401, "{method} {path}");
                assert_eq!(r.body["code"], "unauthenticated");
            }
            checked += 1;
        }
    }
    assert!(checked >= 11, "only {checked} operations in spec");
}

#[tokio::test]
async fn calc_with_unknown_field_is_400_with_field_name() {
    let h = Harness::new().await;
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":{"zzz":"1"}}"#))
        .await;
    assert_eq!(r.status, 400);
    assert_eq!(r.body["code"], "invalid_argument");
    assert_eq!(r.body["details"]["field"], "zzz");
    assert!(h.fakes.calc.lock().unwrap().is_none());
}

#[tokio::test]
async fn calc_with_string_for_number_is_400() {
    let h = Harness::new().await;
    for bad in [r#""abc""#, "true", "[1]", r#""""#] {
        let body = format!(r#"{{"params":{{"n1":{bad}}}}}"#);
        let r = h.auth("POST", "/api/v1/calc", Some(&body)).await;
        assert_eq!(r.status, 400, "{bad}");
        assert_eq!(r.body["details"]["field"], "n1");
    }
}

#[tokio::test]
async fn calc_with_bad_select_is_400_and_free_select_accepts_anything() {
    let h = Harness::new().await;
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":{"sel":"zzz"}}"#))
        .await;
    assert_eq!(
        (r.status, &r.body["details"]["field"]),
        (400, &json!("sel"))
    );
    let r = h
        .auth(
            "POST",
            "/api/v1/calc",
            Some(r#"{"params":{"sel":"a","free":5,"txt":"x"}}"#),
        )
        .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":{"txt":5}}"#))
        .await;
    assert_eq!(r.status, 400);
}

#[tokio::test]
async fn calc_with_empty_body_is_400() {
    let h = Harness::new().await;
    for body in [
        None,
        Some(""),
        Some("{}"),
        Some(r#"{"params":[]}"#),
        Some("not json"),
    ] {
        let r = h.auth("POST", "/api/v1/calc", body).await;
        assert_eq!(r.status, 400, "{body:?}");
        assert_eq!(r.body["code"], "invalid_argument");
    }
}

#[tokio::test]
async fn legacy_p88_is_normalized_on_calc_and_export() {
    use prost_types::value::Kind;
    let h = Harness::new().await;
    let body = r#"{"params":{"p88":"С учетом ДТ"}}"#;
    assert_eq!(h.auth("POST", "/api/v1/calc", Some(body)).await.status, 200);
    let expected = Some(Kind::StringValue("Без учета ДТ".into()));
    assert_eq!(
        h.fakes
            .calc
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .msg
            .params
            .as_ref()
            .unwrap()
            .fields["p88"]
            .kind,
        expected
    );
    assert_eq!(
        h.auth("POST", "/api/v1/export", Some(body)).await.status,
        200
    );
    assert_eq!(
        h.fakes
            .export
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .msg
            .params
            .as_ref()
            .unwrap()
            .fields["p88"]
            .kind,
        expected
    );
    let recorded = h.fakes.downloads.recorded.lock().unwrap();
    let journal: Value = serde_json::from_str(&recorded[0].msg.params_json).unwrap();
    assert_eq!(journal["p88"], "Без учета ДТ");
    drop(recorded);
}

#[tokio::test]
async fn legacy_p88_is_normalized_on_assessment_writes() {
    use prost_types::value::Kind;
    let h = Harness::new().await;
    let expected = Some(Kind::StringValue("Без учета ДТ".into()));
    let create = r#"{"title":"t","params":{"p88":"С учетом ДТ"}}"#;
    assert_eq!(
        h.auth("POST", "/api/v1/assessments", Some(create))
            .await
            .status,
        200
    );
    assert_eq!(
        h.fakes
            .create
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .msg
            .params
            .as_ref()
            .unwrap()
            .fields["p88"]
            .kind,
        expected
    );
    let update = r#"{"title":"t","params":{"p88":"С учетом ДТ"},"status":"draft"}"#;
    assert_eq!(
        h.auth("PUT", &format!("/api/v1/assessments/{USER}"), Some(update))
            .await
            .status,
        200
    );
    assert_eq!(
        h.fakes
            .update
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .msg
            .params
            .as_ref()
            .unwrap()
            .fields["p88"]
            .kind,
        expected
    );
}

#[tokio::test]
async fn p88_normalization_does_not_accept_invalid_inputs() {
    let h = Harness::new().await;
    for bad in [
        r#"{"params":{"p88":[]}}"#,
        r#"{"params":{"p88":{}}}"#,
        r#"{"params":{"unknown":"x"}}"#,
    ] {
        assert_eq!(h.auth("POST", "/api/v1/calc", Some(bad)).await.status, 400);
    }
}

#[tokio::test]
async fn numeric_params_are_forwarded_as_decimal_strings() {
    let h = Harness::new().await;
    let r = h
        .auth(
            "POST",
            "/api/v1/calc",
            Some(r#"{"params":{"n1":12.50},"catalog_version":2}"#),
        )
        .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(r.body["gpat"]["lcc"], "42.5");
    let seen = h.fakes.calc.lock().unwrap().clone().unwrap();
    assert_eq!(seen.msg.catalog_version, Some(2));
    let n1 = &seen.msg.params.unwrap().fields["n1"];
    assert_eq!(
        n1.kind,
        Some(prost_types::value::Kind::StringValue("12.5".into()))
    );
    assert_eq!(
        h.fakes.schema_versions.lock().unwrap().as_slice(),
        [Some(2)]
    );

    let body = r#"{"params":{"n1":" 7 "}}"#;
    h.auth("POST", "/api/v1/calc", Some(body)).await;
    let seen = h.fakes.calc.lock().unwrap().clone().unwrap();
    assert_eq!(
        seen.msg.params.unwrap().fields["n1"].kind,
        Some(prost_types::value::Kind::StringValue("7".into()))
    );
}

#[tokio::test]
async fn grpc_not_found_maps_to_404() {
    let h = Harness::new().await;
    let r = h
        .auth(
            "POST",
            "/api/v1/calc",
            Some(r#"{"params":{},"catalog_version":404}"#),
        )
        .await;
    assert_eq!(r.status, 404);
    assert_eq!(r.body["code"], "not_found");
    *h.fakes.get_error.lock().unwrap() = Some(Code::NotFound);
    let r = h
        .auth("GET", &format!("/api/v1/assessments/{USER}"), None)
        .await;
    assert_eq!(r.status, 404);
}

#[tokio::test]
async fn grpc_unimplemented_maps_to_501() {
    let h = Harness::new().await;
    *h.fakes.calc_error.lock().unwrap() = Some(Code::Unimplemented);
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":{}}"#))
        .await;
    assert_eq!(r.status, 501);
    assert_eq!(r.body["code"], "unimplemented");
}

#[tokio::test]
async fn grpc_status_mapping_and_no_leak_on_500() {
    let h = Harness::new().await;
    let cases = [
        (Code::InvalidArgument, 400),
        (Code::AlreadyExists, 409),
        (Code::Aborted, 409),
        (Code::FailedPrecondition, 422),
        (Code::Unavailable, 503),
        (Code::DeadlineExceeded, 503),
        (Code::Cancelled, 503),
        (Code::ResourceExhausted, 429),
        (Code::OutOfRange, 503),
        (Code::Unknown, 503),
        (Code::DataLoss, 500),
        (Code::Internal, 500),
    ];
    for (code, status) in cases {
        *h.fakes.calc_error.lock().unwrap() = Some(code);
        let r = h
            .auth("POST", "/api/v1/calc", Some(r#"{"params":{}}"#))
            .await;
        assert_eq!(r.status, status, "{code:?}");
        if status >= 500 {
            assert!(
                !r.body.to_string().contains("secret upstream"),
                "{:?}",
                r.body
            );
        }
    }
}

#[tokio::test]
async fn request_id_is_forwarded_in_grpc_metadata() {
    let h = Harness::new().await;
    let t = h.token();
    let r = h
        .send(
            "POST",
            "/api/v1/calc",
            Some(&t),
            &[("x-request-id", "req-abc-123")],
            Some(r#"{"params":{}}"#),
        )
        .await;
    assert_eq!(r.status, 200);
    let seen = h.fakes.calc.lock().unwrap().clone().unwrap();
    assert_eq!(seen.request_id.as_deref(), Some("req-abc-123"));
}

#[tokio::test]
async fn request_id_is_echoed_and_generated_when_missing() {
    let h = Harness::new().await;
    let r = h
        .send("GET", "/health", None, &[("x-request-id", "mine-1")], None)
        .await;
    assert_eq!(r.headers["x-request-id"], "mine-1");

    let r = h.send("GET", "/health", None, &[], None).await;
    let generated = r.headers["x-request-id"].to_str().unwrap().to_owned();
    assert!(uuid_like(&generated), "{generated}");

    let long = "x".repeat(129);
    for bad in [long.as_str(), "has space"] {
        let r = h
            .send("GET", "/health", None, &[("x-request-id", bad)], None)
            .await;
        assert_ne!(r.headers["x-request-id"], bad);
    }
    // Errors carry it too.
    let r = h.send("GET", "/api/v1/assessments", None, &[], None).await;
    assert!(r.headers.contains_key("x-request-id"));
}

fn uuid_like(s: &str) -> bool {
    s.len() == 36 && s.matches('-').count() == 4
}

#[tokio::test]
async fn user_id_from_jwt_is_forwarded() {
    let h = Harness::new().await;
    let r = h.auth("GET", "/api/v1/assessments", None).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let seen = h.fakes.list.lock().unwrap().clone().unwrap();
    assert_eq!(seen.user_id.as_deref(), Some(USER));
    assert_eq!(r.body[0]["id"], "a1");
}

#[tokio::test]
async fn client_supplied_x_user_id_is_ignored() {
    let h = Harness::new().await;
    let t = h.token();
    let evil = "99999999-9999-4999-8999-999999999999";
    let r = h
        .send(
            "GET",
            "/api/v1/assessments",
            Some(&t),
            &[("x-user-id", evil)],
            None,
        )
        .await;
    assert_eq!(r.status, 200);
    let seen = h.fakes.list.lock().unwrap().clone().unwrap();
    assert_eq!(seen.user_id.as_deref(), Some(USER));
}

#[tokio::test]
async fn update_validates_against_pinned_catalog_version() {
    let h = Harness::new().await;
    let path = format!("/api/v1/assessments/{USER}");
    let bad = r#"{"title":"t","params":{"nope":1},"status":"draft"}"#;
    let r = h.auth("PUT", &path, Some(bad)).await;
    assert_eq!(r.status, 400);
    let ok = r#"{"title":"t","params":{"n1":"3.0"},"status":"draft"}"#;
    let r = h.auth("PUT", &path, Some(ok)).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    // The fake assessment is pinned to catalog version 3; its rules are fetched once.
    assert_eq!(
        h.fakes.schema_versions.lock().unwrap().as_slice(),
        [Some(3)]
    );
    let seen = h.fakes.update.lock().unwrap().clone().unwrap();
    assert_eq!(seen.msg.expected_catalog_version, Some(3));
    assert_eq!(seen.user_id.as_deref(), Some(USER));
    assert_eq!(
        seen.msg.params.unwrap().fields["n1"].kind,
        Some(prost_types::value::Kind::StringValue("3".into()))
    );
}

#[tokio::test]
async fn list_forwards_the_page_and_rejects_a_malformed_query() {
    let h = Harness::new().await;
    let r = h
        .auth("GET", "/api/v1/assessments?limit=20&offset=40", None)
        .await;
    assert_eq!(r.status, 200);
    let seen = h.fakes.list.lock().unwrap().clone().unwrap();
    assert_eq!((seen.msg.limit, seen.msg.offset), (20, 40));
    let r = h.auth("GET", "/api/v1/assessments?limit=many", None).await;
    assert_eq!(r.status, 400);
}

#[tokio::test]
async fn catalog_and_auth_routes_work() {
    let h = Harness::new().await;
    let r = h.auth("GET", "/api/v1/catalog/versions", None).await;
    assert_eq!((r.status, &r.body[0]["id"]), (200, &json!(2)));
    let r = h
        .auth("GET", "/api/v1/catalog/form-schema?version=2", None)
        .await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body["version"], 2);
    assert!(r.body["schema"]["fields"].is_array());
    let r = h
        .auth("GET", "/api/v1/catalog/form-schema?version=x", None)
        .await;
    assert_eq!(r.status, 400);

    let r = h
        .send(
            "POST",
            "/api/v1/auth/login",
            None,
            &[],
            Some(r#"{"email":"a@b.c","password":"pw"}"#),
        )
        .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(r.body["access_token"], "acc");
    let r = h
        .send(
            "POST",
            "/api/v1/auth/login",
            None,
            &[],
            Some(r#"{"email":"a@b.c","password":"wrong"}"#),
        )
        .await;
    assert_eq!(r.status, 401);
}

#[tokio::test]
async fn throttled_login_is_429_with_retry_after() {
    let h = Harness::new().await;
    let r = h
        .send(
            "POST",
            "/api/v1/auth/login",
            None,
            &[],
            Some(r#"{"email":"a@b.c","password":"throttled"}"#),
        )
        .await;
    assert_eq!(r.status, 429);
    assert_eq!(r.headers["retry-after"], "120");
    assert_eq!(r.body["code"], "rate_limited");
}

#[tokio::test]
async fn docs_serves_scalar_html() {
    let h = Harness::new().await;
    let r = h.send("GET", "/docs", None, &[], None).await;
    assert_eq!(r.status, 200);
    assert!(
        r.headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    let html = r.body.as_str().unwrap();
    assert!(html.to_lowercase().contains("scalar"));
}

#[tokio::test]
async fn oversized_body_is_413() {
    let h = Harness::new().await;
    let big = format!(
        r#"{{"params":{{}},"pad":"{}"}}"#,
        "x".repeat(1024 * 1024 + 1)
    );
    let r = h.auth("POST", "/api/v1/calc", Some(&big)).await;
    assert_eq!(r.status, 413);
    assert_eq!(r.body["code"], "payload_too_large");
}

fn n1_of(h: &Harness) -> String {
    let seen = h.fakes.calc.lock().unwrap().clone().unwrap();
    match seen.msg.params.unwrap().fields["n1"].kind.clone() {
        Some(prost_types::value::Kind::StringValue(s)) => s,
        other => panic!("not a string: {other:?}"),
    }
}

#[tokio::test]
async fn big_json_number_keeps_all_digits() {
    let h = Harness::new().await;
    let r = h
        .auth(
            "POST",
            "/api/v1/calc",
            Some(r#"{"params":{"n1":12345678901234567.891}}"#),
        )
        .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(n1_of(&h), "12345678901234567.891");

    // Passport numbers are stringified exactly too; none is stored as f64.
    let body =
        r#"{"title":"t","params":{},"passport":{"a":1234567890123456789.5,"b":[0.10],"c":"x"}}"#;
    let r = h.auth("POST", "/api/v1/assessments", Some(body)).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let seen = h.fakes.create.lock().unwrap().clone().unwrap();
    let json =
        serde_json::to_string(&gateway::convert::from_struct(&seen.msg.passport.unwrap()).unwrap())
            .unwrap();
    assert_eq!(json, r#"{"a":"1234567890123456789.5","b":["0.1"],"c":"x"}"#);
}

#[tokio::test]
async fn numeric_string_with_underscore_is_400() {
    let h = Harness::new().await;
    for bad in ["1_000", "+5", ".5", "1e3", "5.", "--1", "0x10", "1 2"] {
        let body = format!(r#"{{"params":{{"n1":"{bad}"}}}}"#);
        let r = h.auth("POST", "/api/v1/calc", Some(&body)).await;
        assert_eq!(r.status, 400, "{bad}");
        assert_eq!(r.body["details"]["field"], "n1", "{bad}");
    }
    // Exponent notation as a JSON number is rejected as well, never rounded.
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":{"n1":1e3}}"#))
        .await;
    assert_eq!(r.status, 400);
}

#[tokio::test]
async fn too_many_digits_is_400() {
    let h = Harness::new().await;
    for bad in [
        "1.12345678901234567890123456789",
        "123456789012345678901234567890",
    ] {
        let body = format!(r#"{{"params":{{"n1":{bad}}}}}"#);
        let r = h.auth("POST", "/api/v1/calc", Some(&body)).await;
        assert_eq!(r.status, 400, "{bad}");
        assert_eq!(r.body["details"]["field"], "n1");
        let body = format!(r#"{{"params":{{"n1":"{bad}"}}}}"#);
        assert_eq!(
            h.auth("POST", "/api/v1/calc", Some(&body)).await.status,
            400
        );
    }
    let body = r#"{"title":"t","params":{},"passport":{"a":1.12345678901234567890123456789}}"#;
    assert_eq!(
        h.auth("POST", "/api/v1/assessments", Some(body))
            .await
            .status,
        400
    );
}

#[tokio::test]
async fn negative_and_zero_decimals_are_accepted() {
    let h = Harness::new().await;
    for (input, want) in [
        ("-5.50", "-5.5"),
        ("0", "0"),
        ("0.0", "0"),
        ("-0", "0"),
        (r#""-12.340""#, "-12.34"),
        ("100", "100"),
    ] {
        let body = format!(r#"{{"params":{{"n1":{input}}}}}"#);
        let r = h.auth("POST", "/api/v1/calc", Some(&body)).await;
        assert_eq!(r.status, 200, "{input}: {:?}", r.body);
        assert_eq!(n1_of(&h), want, "{input}");
    }
}

#[tokio::test]
async fn put_does_not_trigger_calculation() {
    let h = Harness::new().await;
    *h.fakes.calc_error.lock().unwrap() = Some(Code::FailedPrecondition);
    let path = format!("/api/v1/assessments/{USER}");
    let ok = r#"{"title":"t","params":{"n1":"3"},"status":"draft"}"#;
    let r = h.auth("PUT", &path, Some(ok)).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(h.fakes.get_skip.lock().unwrap().as_slice(), [true]);
    assert!(h.fakes.calc.lock().unwrap().is_none());

    // Plain GET keeps computing the result.
    h.auth("GET", &path, None).await;
    assert_eq!(h.fakes.get_skip.lock().unwrap().as_slice(), [true, false]);
}

#[tokio::test]
async fn calc_response_includes_fields() {
    let h = Harness::new().await;
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":{}}"#))
        .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(
        r.body["fields"]["p37"],
        serde_json::json!({"default": "20", "effective": "5"})
    );
    assert_eq!(
        r.body["fields"]["p25"],
        serde_json::json!({"default": null, "effective": "10"})
    );
}

#[tokio::test]
async fn calc_response_series_effective_is_array() {
    let h = Harness::new().await;
    *h.fakes.calc_fields.lock().unwrap() = Some(support::fields_struct(&[(
        "p50",
        support::field_state(&[("effective", support::plist(&["1", "2.5", "3"]))]),
    )]));
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":{}}"#))
        .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(
        r.body["fields"]["p50"]["effective"],
        serde_json::json!(["1", "2.5", "3"])
    );
}

#[tokio::test]
async fn calc_response_includes_hint_when_supplied() {
    let h = Harness::new().await;
    *h.fakes.calc_fields.lock().unwrap() = Some(support::fields_struct(&[(
        "p75",
        support::field_state(&[("hint", support::pstr("Актуальное описание"))]),
    )]));
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":{}}"#))
        .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(r.body["fields"]["p75"]["hint"], "Актуальное описание");
}

#[tokio::test]
async fn malformed_calc_fields_is_500() {
    use support::{field_state, fields_struct, plist, pstr};
    let h = Harness::new().await;
    let bad = [
        // not an object
        fields_struct(&[("p1", pstr("x"))]),
        // effective of the wrong type
        fields_struct(&[("p1", field_state(&[("effective", field_state(&[]))]))]),
        // list with a non-string item
        fields_struct(&[(
            "p1",
            field_state(&[(
                "effective",
                prost_types::Value {
                    kind: Some(prost_types::value::Kind::ListValue(
                        prost_types::ListValue {
                            values: vec![pstr("1"), field_state(&[])],
                        },
                    )),
                },
            )]),
        )]),
        // default as a list
        fields_struct(&[("p1", field_state(&[("default", plist(&["1"]))]))]),
        // unknown key
        fields_struct(&[("p1", field_state(&[("extra", pstr("1"))]))]),
        // one good field must not leak through next to a bad one
        fields_struct(&[
            ("p0", field_state(&[("effective", pstr("1"))])),
            ("p1", pstr("x")),
        ]),
    ];
    for fields in bad {
        *h.fakes.calc_fields.lock().unwrap() = Some(fields.clone());
        let r = h
            .auth("POST", "/api/v1/calc", Some(r#"{"params":{}}"#))
            .await;
        assert_eq!(r.status, 500, "{fields:?}");
        assert_eq!(r.body["code"], "internal");
        assert!(r.body.get("fields").is_none(), "no partial result");
    }
}

fn not_calculable() -> proto::assessments::v1::ResultError {
    proto::assessments::v1::ResultError {
        code: "not_calculable".to_owned(),
        message: "the result cannot be calculated for the saved inputs".to_owned(),
    }
}

#[tokio::test]
async fn get_assessment_returns_result_error() {
    let h = Harness::new().await;
    *h.fakes.get_result_error.lock().unwrap() = Some(not_calculable());
    let r = h
        .auth("GET", &format!("/api/v1/assessments/{USER}"), None)
        .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(r.body["result_error"]["code"], "not_calculable");
    assert_eq!(
        r.body["result_error"]["message"],
        "the result cannot be calculated for the saved inputs"
    );
    assert!(r.body["result"].is_null());
}

#[tokio::test]
async fn list_assessments_unaffected() {
    let h = Harness::new().await;
    *h.fakes.get_result_error.lock().unwrap() = Some(not_calculable());
    let r = h.auth("GET", "/api/v1/assessments", None).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert!(r.body[0]["result"].is_null());
    assert!(r.body[0]["result_error"].is_null());
}
