use crate::{color, NxValue};

#[test]
fn standard_color_reference_corpus() {
    let corpus: serde_json::Value = serde_json::from_str(include_str!("color-cases.json")).unwrap();
    for (index, case) in corpus["cases"].as_array().unwrap().iter().enumerate() {
        let name = case["op"].as_str().unwrap();
        let op = color::NAMES
            .iter()
            .position(|entry| *entry == name)
            .unwrap() as u32;
        let args: Vec<NxValue> = case["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(
                |value| match value.get("color").and_then(serde_json::Value::as_str) {
                    Some(text) => color::parse(text).unwrap(),
                    None => serde_json::from_value(value.clone()).unwrap(),
                },
            )
            .collect();
        let result = color::evaluate(op, &args);
        if let Some(code) = case["error"].as_str() {
            assert_eq!(result.unwrap_err().code, code, "case {index}: {name}");
            continue;
        }
        let actual = result.unwrap_or_else(|error| panic!("case {index}: {name}: {error:?}"));
        let expected = &case["expected"];
        let space = case["space"].as_str().unwrap_or("srgb");
        if expected.is_array() {
            assert_eq!(
                color::read(&actual).unwrap().space.case(),
                space,
                "case {index}: {name}"
            );
        }
        if case["exact"] == true {
            let channels = color::read(&actual).unwrap().c;
            for (channel, expected) in channels.iter().zip(expected.as_array().unwrap()) {
                assert_eq!(
                    (*channel as f32).to_bits(),
                    (expected.as_f64().unwrap() as f32).to_bits(),
                    "case {index}: {name}"
                );
            }
            continue;
        }
        let actual = if expected.is_array() {
            serde_json::json!(color::read(&actual).unwrap().c)
        } else {
            serde_json::to_value(actual).unwrap()
        };
        fn compare(actual: &serde_json::Value, expected: &serde_json::Value, context: &str) {
            match expected {
                serde_json::Value::Number(number) => assert!(
                    (actual.as_f64().unwrap() - number.as_f64().unwrap()).abs() <= 2e-6,
                    "{context}: {actual} vs {expected}"
                ),
                serde_json::Value::Array(items) => {
                    for (i, item) in items.iter().enumerate() {
                        compare(&actual[i], item, context);
                    }
                }
                serde_json::Value::Object(fields) => {
                    for (key, value) in fields {
                        compare(&actual[key], value, context);
                    }
                }
                _ => assert_eq!(actual, expected, "{context}"),
            }
        }
        compare(&actual, expected, &format!("case {index}: {name}"));
    }
}

/// The screen channels a host draws, which both runtimes must agree on bit for bit: Rust's
/// `srgb_channels` here and TypeScript's `colorToSrgb` in `runtime/typescript/test/color.test.mjs`.
#[test]
fn srgb_channel_reference_cases() {
    let corpus: serde_json::Value =
        serde_json::from_str(include_str!("srgb-channel-cases.json")).unwrap();
    for case in corpus["cases"].as_array().unwrap() {
        let text = case["color"].as_str().unwrap();
        let channels = color::srgb_channels(&color::parse(text).unwrap()).unwrap();
        let expected = case["expected"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            channels.map(f64::to_bits).to_vec(),
            expected.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            "{text}: {channels:?} vs {expected:?}"
        );
    }
}

#[test]
#[ignore = "prints the expected channels for srgb-channel-cases.json"]
fn print_srgb_channel_cases() {
    for text in [
        "#336699cc",
        "#ff000000",
        "color(display-p3 1 0 0)",
        "color(display-p3 0.2 0.6 0.3)",
        "oklch(0.7 0.4 150 / 0.25)",
        "oklch(0.5 0.25 30)",
        "oklab(0.5 0.1 -0.1)",
        "oklch(0 0.2 30)",
        "oklch(1 0.1 30)",
    ] {
        let channels = color::srgb_channels(&color::parse(text).unwrap()).unwrap();
        println!(
            "{}",
            serde_json::json!({ "color": text, "expected": channels.to_vec() })
        );
    }
}
