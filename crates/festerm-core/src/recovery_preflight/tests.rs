use super::*;
use crate::{Dimensions, Terminal};
use serde_json::{json, Value};

fn bytes(t: &Terminal) -> Vec<u8> {
    serde_json::to_vec(&t.recovery_clone()).unwrap()
}
fn check(input: &[u8], limits: Limits) -> Result<Budget, serde_json::Error> {
    let mut d = serde_json::Deserializer::from_slice(input);
    let budget = preflight(&mut d, limits)?;
    d.end()?;
    Ok(budget)
}
fn fixture() -> Value {
    serde_json::from_slice(&bytes(
        &Terminal::new(Dimensions::new(8, 3).unwrap()).unwrap(),
    ))
    .unwrap()
}
fn refuse(v: &Value, limits: Limits) {
    let input = serde_json::to_vec(v).unwrap();
    let mut model_called = false;
    let result = (|| {
        check(&input, limits)?;
        model_called = true;
        serde_json::from_slice::<Terminal>(&input).map(drop)
    })();
    assert!(result.is_err());
    assert!(
        !model_called,
        "preflight must precede allocating Terminal decode"
    );
}
#[test]
fn recovery_preflight_valid_maximum_both_screens_and_partial_states() {
    for (c, r) in [(8, 3), (292, 64), (384, 90), (512, 128)] {
        let mut t = Terminal::new(Dimensions::new(c, r).unwrap()).unwrap();
        t.ingest(b"plain\x1b[31m styled\x1b[0m\x1b]8;;https://example.org/\x1b\\link\x1b]8;;\x1b\\\x1b[?1049hALT");
        let input = bytes(&t);
        let budget = check(&input, SPIKE).unwrap();
        assert!(budget.storage > c * r * size_of::<Cell>());
        let restored: Terminal = serde_json::from_slice(&input).unwrap();
        restored.validate_recovery_snapshot().unwrap();
        assert_eq!(restored, t.recovery_clone());
    }
    for partial in [
        b"\x1b]0;pending title".as_slice(),
        b"\x1bP$qpending selector",
        b"\x1b[31;",
        b"\xf0\x9f",
    ] {
        let mut t = Terminal::new(Dimensions::new(8, 3).unwrap()).unwrap();
        t.ingest(partial);
        let input = bytes(&t);
        check(&input, SPIKE).unwrap();
        let restored: Terminal = serde_json::from_slice(&input).unwrap();
        restored.validate_recovery_snapshot().unwrap();
        assert_eq!(restored, t.recovery_clone());
    }
}
#[test]
fn recovery_preflight_completed_parser_actions_are_drained_at_every_ingest_boundary() {
    let streams = [
        b"\x1b]0;title\x07".as_slice(),
        b"\x1b]2;title\x1b\\",
        b"\x1b]8;;https://example.org\x1b\\L\x1b]8;;\x1b\\",
        b"\x1b]4;0;?;1;?\x07",
        b"\x1b]10;?\x07",
        b"\x1bP$qm\x1b\\",
        b"\x1bP$q r\x1b\\",
    ];
    for stream in streams {
        let mut t = Terminal::new(Dimensions::new(8, 3).unwrap()).unwrap();
        for byte in stream {
            t.ingest(&[*byte]);
            let v: Value = serde_json::from_slice(&bytes(&t)).unwrap();
            assert!(v["parser"]["osc_action"].is_null());
            assert!(v["parser"]["dcs_action"].is_null());
            check(&serde_json::to_vec(&v).unwrap(), SPIKE).unwrap();
        }
    }
}
#[test]
fn recovery_preflight_completed_actions_preserve_deserialize_and_unfinished_state() {
    let mut terminal = Terminal::new(Dimensions::new(8, 3).unwrap()).unwrap();
    terminal.ingest(b"\x1b]0;unfinished");
    let original: Value = serde_json::from_slice(&bytes(&terminal)).unwrap();
    for (field, action) in [
        ("osc_action", json!({"SetTitle":"🙂".repeat(256)})),
        ("osc_action", json!({"SetHyperlink":null})),
        ("osc_action", json!({"SetHyperlink":"x".repeat(SPIKE.link)})),
        (
            "osc_action",
            json!({"ReportColors":{"queries":["Foreground",{"Palette":255}],"terminator":"Bell","unknown":[[null]]}}),
        ),
        (
            "osc_action",
            json!({"ReportColors":[["Foreground"],"Bell"]}),
        ),
        // Runtime caps query count at64; the allocating projection does not
        // silently turn that runtime policy into a new synthetic invariant.
        (
            "osc_action",
            json!({"ReportColors":{"queries":vec!["Foreground"; 65],"terminator":"String"}}),
        ),
        (
            "dcs_action",
            json!({"RequestStatusString":vec![1; crate::MAX_STRING_BYTES]}),
        ),
    ] {
        let mut value = original.clone();
        value["parser"][field] = action;
        let input = serde_json::to_vec(&value).unwrap();
        check(&input, SPIKE).unwrap();
        let decoded: Terminal = serde_json::from_slice(&input).unwrap();
        decoded.validate_recovery_snapshot().unwrap();
        let observed = serde_json::to_value(&decoded).unwrap();
        assert_eq!(observed["parser"]["state"], original["parser"]["state"]);
        assert_eq!(
            observed["parser"]["string_payload"],
            original["parser"]["string_payload"]
        );
        // Unknown struct fields follow normal serde ignore behavior.
        let decoded_again: Terminal = serde_json::from_value(observed).unwrap();
        assert_eq!(decoded, decoded_again);
    }
}

#[test]
fn recovery_preflight_completed_action_allocations_are_charged_and_bounded() {
    let original = fixture();
    let baseline = check(&serde_json::to_vec(&original).unwrap(), SPIKE)
        .unwrap()
        .storage;
    let mut value = original.clone();
    value["parser"]["osc_action"] = json!({"SetTitle":"abcd"});
    let title = check(&serde_json::to_vec(&value).unwrap(), SPIKE)
        .unwrap()
        .storage;
    assert_eq!(title - baseline, 8);
    value["parser"]["dcs_action"] = json!({"RequestStatusString":[1,2,3]});
    let combined = check(&serde_json::to_vec(&value).unwrap(), SPIKE)
        .unwrap()
        .storage;
    assert_eq!(combined - title, 3 * 2 * size_of::<usize>());
    value["parser"]["osc_action"] = json!({"SetHyperlink":"abcd"});
    let linked = check(&serde_json::to_vec(&value).unwrap(), SPIKE)
        .unwrap()
        .storage;
    assert_eq!(linked - combined, 2 * size_of::<usize>());
    value["parser"]["osc_action"] =
        json!({"ReportColors":{"queries":["Foreground","Background"],"terminator":"String"}});
    let colors = check(&serde_json::to_vec(&value).unwrap(), SPIKE)
        .unwrap()
        .storage;
    assert_eq!(colors - baseline, 5 * 2 * size_of::<usize>());
    assert_eq!(
        check(&serde_json::to_vec(&value).unwrap(), SPIKE)
            .unwrap()
            .logical_history,
        0
    );
}

#[test]
fn recovery_preflight_completed_actions_leave_scalar_semantics_to_model() {
    for action in [
        json!({"ReportColors":{"queries":[{"Palette":256}],"terminator":"String"}}),
        json!({"ReportColors":{"queries":["FutureColor"],"terminator":"String"}}),
        json!({"ReportColors":{"queries":[],"terminator":"FutureTerminator"}}),
        json!({"ReportColors":{"queries":[]}}),
    ] {
        let mut value = fixture();
        value["parser"]["osc_action"] = action;
        let input = serde_json::to_vec(&value).unwrap();
        check(&input, SPIKE).unwrap();
        assert!(serde_json::from_slice::<Terminal>(&input).is_err());
    }
    let mut value = fixture();
    value["parser"]["dcs_action"] = json!({"RequestStatusString":[256]});
    let input = serde_json::to_vec(&value).unwrap();
    check(&input, SPIKE).unwrap();
    assert!(serde_json::from_slice::<Terminal>(&input).is_err());
    for (field, action) in [
        ("osc_action", json!({"RequestStatusString":[]})),
        ("dcs_action", json!({"SetTitle":"wrong family"})),
        ("osc_action", json!({"SetTitle":[]})),
        ("osc_action", json!({"SetHyperlink":[]})),
        (
            "osc_action",
            json!({"ReportColors":{"queries":"wrong shape"}}),
        ),
        ("dcs_action", json!({"RequestStatusString":"wrong shape"})),
    ] {
        let mut value = fixture();
        value["parser"][field] = action;
        let input = serde_json::to_vec(&value).unwrap();
        assert!(serde_json::from_slice::<Terminal>(&input).is_err());
        refuse(&value, SPIKE);
    }
    let mut value = fixture();
    value["parser"]["osc_action"] = json!({"ReportColors":{"queries":[],"terminator":"String"}});
    let input = serde_json::to_string(&value).unwrap();
    assert!(input.contains("\"queries\":[]"));
    let duplicate = input.replacen("\"queries\":[]", "\"queries\":[],\"quer\\u0069es\":[]", 1);
    assert!(check(duplicate.as_bytes(), SPIKE).is_err());
    assert!(serde_json::from_str::<Terminal>(&duplicate).is_err());
}
#[test]
fn recovery_preflight_allocation_vectors_refuse_before_model_decode() {
    let original = fixture();
    for (path, element, count) in [
        (
            "/primary/screen/cells",
            original["primary"]["screen"]["cells"][0].clone(),
            25,
        ),
        ("/primary/screen/occupied_cells", json!(false), 25),
        ("/primary/screen/dirty_rows", json!(false), 4),
        ("/primary/screen/soft_wrapped_rows", json!(false), 4),
        ("/primary/screen/occupied_columns", json!(0), 4),
        ("/tab_stops", json!(false), 9),
        ("/input_queue", json!(1), 1),
        ("/reply_queue", json!(1), 1),
        (
            "/parser/string_payload",
            json!(0),
            crate::MAX_STRING_BYTES + 1,
        ),
        ("/scrollback/line_row_starts", json!(0), 1),
    ] {
        let mut v = original.clone();
        *v.pointer_mut(path).unwrap() = Value::Array(vec![element; count]);
        refuse(
            &v,
            Limits {
                columns: 8,
                rows: 3,
                ..SPIKE
            },
        );
    }
}
#[test]
fn recovery_preflight_capacity_text_link_and_nested_actions_refuse() {
    let original = fixture();
    for (path, value) in [
        ("/primary/screen/dimensions/columns", json!(513)),
        ("/primary/screen/dimensions/rows", json!(129)),
        ("/primary/screen/dimensions/cell_count", json!(usize::MAX)),
        (
            "/primary/screen/cells/0/text",
            json!("a".repeat(crate::unicode::MAX_GRAPHEME_BYTES + 1)),
        ),
        (
            "/primary/screen/cells/0/text_capacity_bytes",
            json!(usize::MAX),
        ),
        (
            "/primary/screen/cells/0/hyperlink",
            json!("x".repeat(SPIKE.link + 1)),
        ),
        ("/current_hyperlink", json!("x".repeat(SPIKE.link + 1))),
        ("/title", json!("x".repeat(TITLE_ALLOCATION_BYTES + 1))),
        (
            "/parser/osc_action",
            json!({"SetTitle":"x".repeat(TITLE_ALLOCATION_BYTES + 1)}),
        ),
        (
            "/parser/osc_action",
            json!({"SetHyperlink":"x".repeat(SPIKE.link + 1)}),
        ),
        (
            "/parser/osc_action",
            json!({"ReportColors":{"queries":vec!["Foreground"; crate::MAX_STRING_BYTES + 1]}}),
        ),
        (
            "/parser/dcs_action",
            json!({"RequestStatusString":vec![1; crate::MAX_STRING_BYTES + 1]}),
        ),
    ] {
        let mut v = original.clone();
        *v.pointer_mut(path).unwrap() = value;
        refuse(&v, SPIKE);
    }
}
fn history_fixture() -> Value {
    let mut t =
        Terminal::with_scrollback_limit(Dimensions::new(8, 3).unwrap(), SPIKE.history).unwrap();
    for _ in 0..12 {
        t.ingest(b"history\r\n");
    }
    let v: Value = serde_json::from_slice(&bytes(&t)).unwrap();
    assert!(!v["scrollback"]["lines"].as_array().unwrap().is_empty());
    v
}
#[test]
fn recovery_preflight_history_counts_empty_headers_and_requested_capacity() {
    let original = history_fixture();
    check(&serde_json::to_vec(&original).unwrap(), SPIKE).unwrap();
    for (field, value) in [
        ("cell_capacity", json!(usize::MAX)),
        ("row_end_capacity", json!(usize::MAX)),
        ("physical_rows", json!(usize::MAX)),
        ("charged_bytes", json!(usize::MAX)),
        ("cell_owned_bytes", json!(usize::MAX)),
        ("row_ends", json!(vec![0; 65])),
    ] {
        let mut v = original.clone();
        v["scrollback"]["lines"][0][field] = value;
        refuse(
            &v,
            Limits {
                history: 512,
                ..SPIKE
            },
        );
    }
    let mut v = fixture();
    let mut line = original["scrollback"]["lines"][0].clone();
    line["cells"] = json!([]);
    line["row_ends"] = json!([]);
    line["cell_capacity"] = json!(0);
    line["row_end_capacity"] = json!(0);
    v["scrollback"]["lines"] = json!(vec![line; 9]);
    refuse(
        &v,
        Limits {
            history: size_of::<LogicalLine>() * 8,
            ..SPIKE
        },
    );
    let mut v = original;
    v["scrollback"]["lines"][0]["cells"] =
        json!(vec![fixture()["primary"]["screen"]["cells"][0].clone(); 9]);
    refuse(
        &v,
        Limits {
            history: HISTORY_CELL_CHARGE * 8,
            ..SPIKE
        },
    );
}
#[test]
fn recovery_preflight_order_duplicates_escaped_keys_unknown_and_trailing() {
    let v = fixture();
    let input = serde_json::to_string(&v).unwrap();
    // serde_json::Map orders dimensions before cells; reverse EVERY object order
    // without a second production schema, then compare both decoders.
    fn reversed(v: &Value) -> String {
        match v {
            Value::Object(m) => format!(
                "{{{}}}",
                m.iter()
                    .rev()
                    .map(|(k, v)| format!("{}:{}", serde_json::to_string(k).unwrap(), reversed(v)))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Value::Array(a) => {
                format!("[{}]", a.iter().map(reversed).collect::<Vec<_>>().join(","))
            }
            _ => v.to_string(),
        }
    }
    let reverse = reversed(&v);
    check(reverse.as_bytes(), SPIKE).unwrap();
    assert_eq!(
        serde_json::from_str::<Terminal>(&input).unwrap(),
        serde_json::from_str::<Terminal>(&reverse).unwrap()
    );
    let escaped = input.replace("\"cells\"", "\"ce\\u006cls\"");
    check(escaped.as_bytes(), SPIKE).unwrap();
    let dup = input.replacen("\"tab_stops\":", "\"tab_stops\":[],\"tab_stops\":", 1);
    assert!(check(dup.as_bytes(), SPIKE).is_err());
    assert!(serde_json::from_str::<Terminal>(&dup).is_err());
    let dup = input.replacen("\"tab_stops\":", "\"tab_\\u0073tops\":[],\"tab_stops\":", 1);
    assert!(check(dup.as_bytes(), SPIKE).is_err());
    assert!(serde_json::from_str::<Terminal>(&dup).is_err());
    let mut unknown = v.clone();
    unknown["ignored"] = json!({"safe":[1,true,"text"]});
    check(&serde_json::to_vec(&unknown).unwrap(), SPIKE).unwrap();
    assert!(serde_json::from_value::<Terminal>(unknown.clone()).is_ok());
    let mut deep = json!(null);
    for _ in 0..40 {
        deep = json!([deep]);
    }
    unknown["ignored"] = deep;
    check(&serde_json::to_vec(&unknown).unwrap(), SPIKE).unwrap();
    assert!(serde_json::from_value::<Terminal>(unknown.clone()).is_ok());
    unknown["ignored"] = json!("x".repeat(4097));
    check(&serde_json::to_vec(&unknown).unwrap(), SPIKE).unwrap();
    assert!(serde_json::from_value::<Terminal>(unknown).is_ok());
    assert!(check(format!("{input} null").as_bytes(), SPIKE).is_err());
    let mut malformed = v;
    malformed["primary"]["screen"]["cells"] = json!({});
    refuse(&malformed, SPIKE);
}
#[test]
fn recovery_preflight_checked_charge_matches_existing_history_accounting() {
    for (cells, rows, owned) in [(0, 0, 0), (1, 1, 24), (512, 128, 8192)] {
        assert_eq!(
            checked_compact_line_charge(cells, rows, owned),
            Some(
                size_of::<LogicalLine>()
                    + cells * HISTORY_CELL_CHARGE
                    + rows * size_of::<usize>()
                    + owned
            )
        );
    }
    assert!(checked_compact_line_charge(usize::MAX, 0, 0).is_none());
    let input = bytes(&Terminal::new(Dimensions::new(8, 3).unwrap()).unwrap());
    assert!(check(
        &input,
        Limits {
            columns: usize::MAX,
            rows: 2,
            ..SPIKE
        }
    )
    .is_err());
}
#[test]
fn recovery_preflight_repeated_link_targets_and_history_are_charged_per_owner() {
    let mut base = history_fixture();
    let plain = check(&serde_json::to_vec(&base).unwrap(), SPIKE).unwrap();
    let link = "https://example.org/".to_owned() + &"x".repeat(3000);
    let mut owners = 0;
    for line in base["scrollback"]["lines"].as_array_mut().unwrap() {
        for cell in line["cells"].as_array_mut().unwrap() {
            cell["hyperlink"] = json!(link);
            owners += 1;
        }
    }
    let linked = check(&serde_json::to_vec(&base).unwrap(), SPIKE).unwrap();
    assert!(linked.storage >= plain.storage + owners * (link.len() * 2 + 2 * size_of::<usize>()));
    assert_eq!(
        linked.logical_history,
        plain.logical_history + owners * link.len()
    );
    refuse(
        &base,
        Limits {
            history: plain.logical_history + link.len(),
            ..SPIKE
        },
    );
    let mut t = Terminal::new(Dimensions::new(8, 3).unwrap()).unwrap();
    let grapheme = "a".to_owned() + &"\u{0301}".repeat(100);
    t.ingest(grapheme.as_bytes());
    let input = bytes(&t);
    check(&input, SPIKE).unwrap();
    let restored: Terminal = serde_json::from_slice(&input).unwrap();
    restored.validate_recovery_snapshot().unwrap();
}
#[test]
fn recovery_preflight_does_not_duplicate_scalar_semantic_validation() {
    let mut v = fixture();
    v["primary"]["cursor"]["row"] = json!(usize::MAX);
    let input = serde_json::to_vec(&v).unwrap();
    check(&input, SPIKE).unwrap();
    let invalid: Terminal = serde_json::from_slice(&input).unwrap();
    assert!(invalid.validate_recovery_snapshot().is_err());
    // Unknown shallow fields remain ignored by both readers, including skipped kitty.
    v = fixture();
    v["kitty"] = json!({"ignored":[1,2,3]});
    let input = serde_json::to_vec(&v).unwrap();
    check(&input, SPIKE).unwrap();
    serde_json::from_slice::<Terminal>(&input)
        .unwrap()
        .validate_recovery_snapshot()
        .unwrap();
}
#[test]
fn recovery_preflight_runtime_title_utf8_and_parser_boundary() {
    let mut t = Terminal::new(Dimensions::new(8, 3).unwrap()).unwrap();
    let data = "\u{1f642}".repeat(256);
    t.ingest(format!("\x1b]0;{data}\x07").as_bytes());
    let v: Value = serde_json::from_slice(&bytes(&t)).unwrap();
    assert_eq!(v["title"].as_str().unwrap().len(), 1024);
    // Runtime admission and semantic validation both retain256 Unicode scalars;
    // the allocation projection must independently admit their1024UTF8bytes.
    t.recovery_clone().validate_recovery_snapshot().unwrap();
    check(&bytes(&t), SPIKE).unwrap();
    t.ingest(b"\x1b]0;\xff\xff\x07");
    let after: Value = serde_json::from_slice(&bytes(&t)).unwrap();
    assert_eq!(
        after["title"], v["title"],
        "current parse_osc uses from_utf8, not lossy expansion"
    );
    // Exact4096 payload returns parser to Ground without dispatch;4095
    // is the largest completed title payload (including the two command bytes).
    let ascii = "a".repeat(crate::MAX_STRING_BYTES - 3);
    t.ingest(format!("\x1b]0;{ascii}\x07").as_bytes());
    let v: Value = serde_json::from_slice(&bytes(&t)).unwrap();
    assert_eq!(v["title"].as_str().unwrap().len(), 256);
    check(&bytes(&t), SPIKE).unwrap();
    t.recovery_clone().validate_recovery_snapshot().unwrap();
}
#[test]
fn recovery_preflight_runtime_url_normalization_boundary() {
    let prefix = "https://example.org/";
    let raw = prefix.to_owned() + &"\"".repeat(2048 - prefix.len());
    let normalized = crate::normalize_terminal_hyperlink(&raw).unwrap();
    assert!(
        normalized.len() > 4096,
        "percent encoding expands accepted ASCII URI"
    );
    let mut t = Terminal::new(Dimensions::new(8, 3).unwrap()).unwrap();
    t.ingest(format!("\x1b]8;;{raw}\x07LINK").as_bytes());
    assert_eq!(t.cell(0, 0).unwrap().hyperlink(), Some(normalized.as_str()));
    t.recovery_clone().validate_recovery_snapshot().unwrap();
    check(&bytes(&t), SPIKE).unwrap();
    let over = raw + "a";
    assert!(crate::normalize_terminal_hyperlink(&over).is_none());
    t.ingest(format!("\x1b]8;;{over}\x07").as_bytes());
    let v: Value = serde_json::from_slice(&bytes(&t)).unwrap();
    assert!(v["current_hyperlink"].is_null());
    check(&bytes(&t), SPIKE).unwrap();
    let file = "file:///tmp/".to_owned() + &"a".repeat(2048 - 12);
    assert_eq!(file.len(), 2048);
    assert!(crate::normalize_terminal_hyperlink(&file).is_some());
    t.ingest(format!("\x1b]8;;{file}\x07F").as_bytes());
    check(&bytes(&t), SPIKE).unwrap();
    t.ingest(b"\x1b]8;;https://example.org/\xff\x07");
    let v: Value = serde_json::from_slice(&bytes(&t)).unwrap();
    assert!(v["current_hyperlink"].is_null());
    check(&bytes(&t), SPIKE).unwrap();
}

#[test]
fn recovery_preflight_unknown_data_matches_locked_json_ignore_contract() {
    let input = serde_json::to_string(&fixture()).unwrap();
    let prefix = &input[..input.len() - 1];
    for depth in [31, 32, 33, 127, 128, 129, 1024] {
        let raw = format!(
            "{prefix},\"unknown\":{}null{}}}",
            "[".repeat(depth),
            "]".repeat(depth)
        );
        check(raw.as_bytes(), SPIKE).unwrap();
        serde_json::from_str::<Terminal>(&raw)
            .unwrap()
            .validate_recovery_snapshot()
            .unwrap();
    }
    for (key, value) in [
        ("x".repeat(4097), "\"plain\"".to_owned()),
        ("\\u0061".repeat(4097), "\"\\u0061\"".to_owned()),
        (
            "unknown".to_owned(),
            format!("\"{}\"", "\\u0061".repeat(4097)),
        ),
        (
            "unknown".to_owned(),
            "1e999999999999999999999999999999999999".to_owned(),
        ),
    ] {
        let raw = format!("{prefix},\"{key}\":{value}}}");
        check(raw.as_bytes(), SPIKE).unwrap();
        serde_json::from_str::<Terminal>(&raw)
            .unwrap()
            .validate_recovery_snapshot()
            .unwrap();
    }
    let raw = format!("{prefix},\"unknown\":[[null]}}");
    assert!(check(raw.as_bytes(), SPIKE).is_err());
    assert!(serde_json::from_str::<Terminal>(&raw).is_err());
    let mut decoder = serde_json::Deserializer::from_str(&input);
    let charges = preflight_recovery_snapshot_allocations(
        &mut decoder,
        RecoveryAllocationLimits::measurement_candidate(),
    )
    .unwrap();
    decoder.end().unwrap();
    assert!(charges.estimated_storage_bytes() > 0);
    assert_eq!(charges.logical_history_charge_bytes(), 0);
}

#[test]
fn recovery_preflight_host_compact_storage_cap_is_cumulative_and_not_history_quota() {
    let mut budget = Budget::default();
    let limits = Limits::host_compact();
    budget
        .charge::<serde_json::Error>(64 * 1024 * 1024, false, limits)
        .unwrap();
    assert_eq!(budget.observed_history_storage_bytes(), 0);
    assert!(budget
        .charge::<serde_json::Error>(1, false, limits)
        .is_err());
    let mut history = Budget::default();
    history
        .charge::<serde_json::Error>(32 * 1024 * 1024, true, limits)
        .unwrap();
    assert!(history
        .charge::<serde_json::Error>(1, true, limits)
        .is_err());
}

#[test]
fn recovery_preflight_storage_limit_rejects_an_otherwise_valid_shape_before_model() {
    let input = bytes(&Terminal::new(Dimensions::new(32, 8).unwrap()).unwrap());
    let limit = Limits::host_compact();
    let accepted = check(&input, limit).unwrap().estimated_storage_bytes();
    assert!(accepted > 0);
    let mut model_called = false;
    let result = (|| {
        check(
            &input,
            Limits {
                storage: accepted - 1,
                ..limit
            },
        )?;
        model_called = true;
        serde_json::from_slice::<Terminal>(&input).map(drop)
    })();
    assert!(result.is_err());
    assert!(!model_called);
    assert!(serde_json::from_slice::<Terminal>(&input).is_ok());
}
