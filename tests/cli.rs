mod wpilog;

use std::collections::BTreeSet;
use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

use serde_json::{Value, json};
use wpilog::{Writer, lp, save};

const INNER: &str = "double x;double y";
const OUTER: &str = "Inner pos; enum {OFF=0, ON=1} int8 mode; uint8 a:3; uint8 b:5; bool c:1; int16 s:4; char tag[4]; float vals[2]";
const S: u64 = 1_000_000;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wpilog2json")).args(args).output().unwrap()
}

fn stdout(args: &[&str]) -> String {
    let out = run(args);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stderr.is_empty());
    String::from_utf8(out.stdout).unwrap()
}

fn lines(args: &[&str]) -> Vec<Value> {
    stdout(args).lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn read(args: &[&str]) -> Vec<Value> {
    lines(&[&["read"], args].concat())
}

fn values(log: &str, name: &str) -> Vec<Value> {
    read(&[log, "-e", name]).into_iter().map(|r| r["value"].clone()).collect()
}

fn info(log: &str) -> Value {
    serde_json::from_str(&stdout(&["info", log])).unwrap()
}

fn names(records: &[Value]) -> BTreeSet<&str> {
    records.iter().map(|r| r["name"].as_str().unwrap()).collect()
}

fn f64s(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn f32s(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn main_log() -> &'static str {
    static LOG: OnceLock<String> = OnceLock::new();
    LOG.get_or_init(|| {
        let mut w = Writer::new("extra");
        let mut start = |name: &str, ty: &str| w.start(name, ty, &format!(r#"{{"src":"{name}"}}"#));
        let ids: Vec<u32> = [
            ("/.schema/struct:Inner", "structschema"),
            ("/.schema/struct:Outer", "structschema"),
            ("/.schema/struct:Broken", "structschema"),
            ("/bool", "boolean"),
            ("/int", "int64"),
            ("/float", "float"),
            ("/double", "double"),
            ("/string", "string"),
            ("/bools", "boolean[]"),
            ("/ints", "int64[]"),
            ("/floats", "float[]"),
            ("/doubles", "double[]"),
            ("/strings", "string[]"),
            ("/json", "json"),
            ("/outer", "struct:Outer"),
            ("/inners", "struct:Inner[]"),
            ("/early", "struct:Inner"),
            ("/missing", "struct:Missing"),
            ("/broken", "struct:Broken"),
            ("/raw", "raw"),
        ]
        .iter()
        .map(|(name, ty)| start(name, ty))
        .collect();
        let [inner, outer, broken, b, i, f, d, s, bs, is, fs, ds, ss, j, o, inners, early, missing, brk, raw] = ids[..] else { unreachable!() };
        w.append(early, S, &f64s(&[7.0, 8.0]));
        w.append(inner, 2, INNER.as_bytes());
        w.append(outer, 2, OUTER.as_bytes());
        w.append(broken, 2, b"Missing m;double x");
        for (t, v) in [(1, 1.0), (2, 2.0), (3, 3.0), (4, f64::NAN), (5, f64::INFINITY)] {
            w.append(d, t * S, &v.to_le_bytes());
        }
        w.append(b, S, &[1]);
        w.append(i, S, &(-42i64).to_le_bytes());
        w.append(f, S, &0.25f32.to_le_bytes());
        w.append(s, S, "héllo".as_bytes());
        w.append(bs, S, &[1, 0]);
        w.append(is, S, &[1i64.to_le_bytes(), (-2i64).to_le_bytes()].concat());
        w.append(fs, S, &f32s(&[0.5, f32::NAN]));
        w.append(ds, S, &f64s(&[1.5, f64::NEG_INFINITY]));
        w.append(ss, S, &[&2u32.to_le_bytes()[..], &lp(b"a"), &lp(b"b")].concat());
        w.append(j, S, br#"{"k": [1, 2]}"#);
        let outer_bytes = [
            &f64s(&[1.5, -2.0])[..],
            &[1, 5 | 17 << 3, 1],
            &13i16.to_le_bytes(),
            b"ab\0\0",
            &f32s(&[0.5, 2.5]),
        ]
        .concat();
        w.append(o, S, &outer_bytes);
        w.append(inners, S, &f64s(&[1.0, 2.0, 3.0, 4.0]));
        w.append(missing, S, &[1, 2]);
        w.append(brk, S, &[3, 4]);
        w.append(raw, S, &[0xde, 0xad]);
        save("main.wpilog", &w.buf)
    })
}

#[test]
fn every_value_type() {
    let cases = [
        ("/bool", json!([true])),
        ("/int", json!([-42])),
        ("/float", json!([0.25])),
        ("/double", json!([1.0, 2.0, 3.0, null, null])),
        ("/string", json!(["héllo"])),
        ("/bools", json!([[true, false]])),
        ("/ints", json!([[1, -2]])),
        ("/floats", json!([[0.5, null]])),
        ("/doubles", json!([[1.5, null]])),
        ("/strings", json!([["a", "b"]])),
        ("/json", json!([{"k": [1, 2]}])),
        ("/raw", json!(["dead"])),
    ];
    for (name, expected) in cases {
        assert_eq!(Value::from(values(main_log(), name)), expected, "{name}");
    }
}

#[test]
fn structs() {
    let outer = json!({"pos": {"x": 1.5, "y": -2.0}, "mode": "ON", "a": 5, "b": 17, "c": true, "s": -3, "tag": "ab", "vals": [0.5, 2.5]});
    assert_eq!(values(main_log(), "/outer"), [outer]);
    assert_eq!(values(main_log(), "/inners"), [json!([{"x": 1.0, "y": 2.0}, {"x": 3.0, "y": 4.0}])]);
}

#[test]
fn data_before_schema() {
    assert_eq!(values(main_log(), "/early"), [json!({"x": 7.0, "y": 8.0})]);
}

#[test]
fn missing_schemas_print_hex() {
    assert_eq!(values(main_log(), "/missing"), ["0102"]);
    assert_eq!(values(main_log(), "/broken"), ["0304"]);
}

#[test]
fn info_lists_entries() {
    let info = info(main_log());
    assert_eq!(info["file"], main_log());
    assert_eq!(info["extraHeader"], "extra");
    assert_eq!((info["start"].as_f64(), info["end"].as_f64()), (Some(1.0), Some(5.0)));
    let entries = info["entries"].as_array().unwrap();
    assert!(entries.iter().all(|e| !e["name"].as_str().unwrap().starts_with("/.schema")));
    let double = entries.iter().find(|e| e["name"] == "/double").unwrap();
    assert_eq!(double, &json!({"name": "/double", "type": "double", "metadata": {"src": "/double"}, "count": 5, "first": 1.0, "last": 5.0}));
}

#[test]
fn info_metadata() {
    let mut w = Writer::new("");
    let cases = [
        (r#"{"unit":"Volt"}"#, json!({"unit": "Volt"})),
        ("", json!("")),
        ("plain text", json!("plain text")),
        ("42", json!("42")),
        ("[1]", json!("[1]")),
    ];
    for (n, (meta, _)) in cases.iter().enumerate() {
        let id = w.start(&format!("/{n}"), "double", meta);
        w.append(id, S, &1.0f64.to_le_bytes());
    }
    let id = w.start("/set", "double", "old");
    w.set_metadata(id, r#"{"unit":"m"}"#);
    w.append(id, S, &1.0f64.to_le_bytes());
    w.set_metadata(id, "ignored after data");
    let info = info(&save("metadata.wpilog", &w.buf));
    let metadata: Vec<&Value> = info["entries"].as_array().unwrap().iter().map(|e| &e["metadata"]).collect();
    let expected: Vec<Value> = cases.into_iter().map(|(_, v)| v).chain([json!({"unit": "m"})]).collect();
    assert_eq!(metadata, expected.iter().collect::<Vec<_>>());
}

#[test]
fn filters() {
    let window = read(&[main_log(), "-e", "/doub*", "--start", "2", "--end", "4"]);
    assert_eq!(window.iter().map(|r| r["t"].as_f64().unwrap()).collect::<Vec<_>>(), [2.0, 3.0, 4.0]);
    assert_eq!(names(&read(&[main_log(), "-e", "/bool*", "-e", "/int"])), BTreeSet::from(["/bool", "/bools", "/int"]));
    assert_eq!(read(&[main_log(), "--limit", "3"]).len(), 3);
    assert_eq!(names(&read(&[main_log(), "-e", "/bool*", "-x", "/bools"])), BTreeSet::from(["/bool"]));
}

#[test]
fn every() {
    let times: Vec<f64> = read(&[main_log(), "-e", "/d*", "--every", "1.5"]).iter().map(|r| r["t"].as_f64().unwrap()).collect();
    assert_eq!(times, [1.0, 3.0, 5.0, 1.0]);
}

#[test]
fn info_filters() {
    let info: Value = serde_json::from_str(&stdout(&["info", main_log(), "-e", "/d*", "-x", "/doubles"])).unwrap();
    assert_eq!(info["entries"].as_array().unwrap().iter().map(|e| &e["name"]).collect::<Vec<_>>(), ["/double"]);
}

#[test]
fn snapshot() {
    let at = |t: &str| lines(&["snapshot", main_log(), "--at", t, "-e", "/d*"]);
    assert_eq!(at("3.5"), [json!({"t": 3.0, "name": "/double", "value": 3.0}), json!({"t": 1.0, "name": "/doubles", "value": [1.5, null]})]);
    assert_eq!(at("0.5"), Vec::<Value>::new());
}

#[test]
fn stats() {
    let stats = |args: &[&str]| lines(&[&["stats", main_log()], args].concat());
    assert_eq!(stats(&["-e", "/double"]), [json!({"name": "/double", "count": 3, "min": 1.0, "max": 3.0, "mean": 2.0})]);
    assert_eq!(stats(&["-e", "/double", "--start", "2"]), [json!({"name": "/double", "count": 2, "min": 2.0, "max": 3.0, "mean": 2.5})]);
    assert_eq!(names(&stats(&[])), BTreeSet::from(["/double", "/float", "/int"]));
}

#[test]
fn prefixed_schemas() {
    let mut w = Writer::new("");
    let ids: Vec<u32> = [
        ("/.schema/struct:Inner", "structschema"),
        ("/.schema/struct:Only", "structschema"),
        ("NT:/.schema/struct:Inner", "structschema"),
        ("NT:/.schema/struct:Pair", "structschema"),
        ("/inner", "struct:Inner"),
        ("NT:/inner", "struct:Inner"),
        ("NT:/pair", "struct:Pair"),
    ]
    .iter()
    .map(|(name, ty)| w.start(name, ty, ""))
    .collect();
    w.append(ids[0], 1, INNER.as_bytes());
    w.append(ids[1], 1, b"int8 v");
    w.append(ids[2], 1, b"float x;float y");
    w.append(ids[3], 1, b"Inner a;Only b");
    w.append(ids[4], S, &f64s(&[1.0, 2.0]));
    w.append(ids[5], S, &f32s(&[3.0, 4.0]));
    w.append(ids[6], S, &[&f32s(&[5.0, 6.0])[..], &[-7i8 as u8]].concat());
    let log = save("prefixed.wpilog", &w.buf);
    assert_eq!(values(&log, "/inner"), [json!({"x": 1.0, "y": 2.0})]);
    assert_eq!(values(&log, "NT:/inner"), [json!({"x": 3.0, "y": 4.0})]);
    assert_eq!(values(&log, "NT:/pair"), [json!({"a": {"x": 5.0, "y": 6.0}, "b": {"v": -7}})]);
    assert_eq!(names(&read(&[&log])), BTreeSet::from(["/inner", "NT:/inner", "NT:/pair"]));
    let entries: Vec<Value> = info(&log)["entries"].as_array().unwrap().iter().map(|e| e["name"].clone()).collect();
    assert_eq!(entries, ["/inner", "NT:/inner", "NT:/pair"]);
}

#[test]
fn finished_entries_are_skipped() {
    let mut w = Writer::new("");
    let id = w.start("/d", "double", "");
    w.append(id, S, &1.0f64.to_le_bytes());
    w.finish(id);
    w.append(id, 2 * S, &2.0f64.to_le_bytes());
    let log = save("finished.wpilog", &w.buf);
    assert_eq!(values(&log, "/d"), [1.0]);
    assert_eq!(info(&log)["entries"][0]["count"], 1);
}

#[test]
fn truncated_log_stops_at_last_full_record() {
    let mut w = Writer::new("");
    let id = w.start("/d", "double", "");
    for t in 1..=3 {
        w.append(id, t * S, &(t as f64).to_le_bytes());
    }
    let log = save("truncated.wpilog", &w.buf[..w.buf.len() - 3]);
    let times: Vec<f64> = read(&[&log]).iter().map(|r| r["t"].as_f64().unwrap()).collect();
    assert_eq!(times, [1.0, 2.0]);
}

#[test]
fn help() {
    let cases: [(&[&str], &str); 8] = [
        (&["--help"], "Read WPILib"),
        (&["-h"], "Read WPILib"),
        (&["info", "--help"], "List entries"),
        (&["read", "-h"], "Print records"),
        (&["read", "x.wpilog", "--help"], "Print records"),
        (&["snapshot", "-h"], "Print each entry's latest"),
        (&["stats", "-h"], "Print count"),
        (&["update", "--help"], "Replace this executable"),
    ];
    for (args, first) in cases {
        assert!(stdout(args).starts_with(first), "{args:?}");
    }
}

#[test]
fn version() {
    let expected = concat!("wpilog2json ", env!("CARGO_PKG_VERSION"), "\n");
    assert_eq!(stdout(&["--version"]), expected);
    assert_eq!(stdout(&["-V"]), expected);
}

#[test]
fn usage_errors() {
    let log = main_log();
    let cases: [&[&str]; 15] = [
        &[],
        &["bogus"],
        &["read"],
        &["read", log, "--frob"],
        &["read", log, "--limit", "-1"],
        &["read", log, "--start", "abc"],
        &["read", log, "-e"],
        &["read", log, "--at", "1"],
        &["info", log, "extra"],
        &["info", log, "--start", "1"],
        &["snapshot", log],
        &["snapshot", log, "--at", "1", "--start", "0"],
        &["stats", log, "--every", "1"],
        &["update", "foo"],
        &["update", "-e", "x"],
    ];
    for args in cases {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).starts_with("error: "), "{args:?}");
    }
}

#[test]
fn file_errors() {
    let not_wpilog = save("not.wpilog", b"hello");
    for (args, message) in [
        (["info", "nope.wpilog"], "error: nope.wpilog not found\n".to_string()),
        (["read", not_wpilog.as_str()], format!("error: {not_wpilog} is not a valid wpilog file\n")),
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert_eq!(String::from_utf8_lossy(&out.stderr), message);
    }
}

#[test]
fn hoot_errors() {
    let mut old = [0; 71];
    old[70] = 5;
    for (bytes, message) in [(&old[..], "before Phoenix 2024"), (b"short", "is not a valid hoot file")] {
        let out = run(&["info", &save(&format!("{}.HOOT", bytes.len()), bytes)]);
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&out.stderr).contains(message));
    }
}

#[test]
fn broken_pipe_exits_quietly() {
    let mut w = Writer::new("");
    let id = w.start("/d", "double", "");
    for t in 0..200_000 {
        w.append(id, t, &0.5f64.to_le_bytes());
    }
    let log = save("big.wpilog", &w.buf);
    let mut child = Command::new(env!("CARGO_BIN_EXE_wpilog2json"))
        .args(["read", &log])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdout.take().unwrap().read_exact(&mut [0; 16]).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
}
