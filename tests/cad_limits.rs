use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

fn cad(contents: &str, extension: &str, args: &[&str], expected: i32) -> Value {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "workkit-cad-{}-{}.{extension}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    File::create_new(&path)
        .unwrap()
        .write_all(contents.as_bytes())
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_workkit"))
        .arg("cad")
        .arg(&path)
        .args(args)
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(output.status.code(), Some(expected), "{output:?}");
    serde_json::from_slice(if expected == 0 {
        &output.stdout
    } else {
        &output.stderr
    })
    .unwrap()
}

const EMPTY: &str = "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n";

#[test]
fn only_real_entities_sections_count() {
    let blocks = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nENTITIES\n0\nENDBLK\n0\nENDSEC\n";
    let valid = format!("\u{feff}{blocks}{EMPTY}0\nEOF\n").replace('\n', "\r\n");
    assert_eq!(cad(&valid, "dxf", &[], 0)["entities"], 0);
    for bad in [
        "2\nENTITIES\n0\nENDSEC\n",
        "0\nSECTION\n1\nnoise\n2\nENTITIES\n0\nENDSEC\n",
        "0\nSECTION\n2\nENTITIES\n0\nSECTION\n2\nHEADER\n0\nENDSEC\n",
        "0\nSECTION\n2\nENTITIES\n0\nEOF\n0\nENDSEC\n",
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n",
        blocks,
        &format!("{EMPTY}{EMPTY}"),
    ] {
        assert!(cad(bad, "dxf", &[], 1)["error"].is_string());
    }
}

#[test]
fn dxf_size_and_line_limits() {
    let exact = EMPTY.len().to_string();
    let short = (EMPTY.len() - 1).to_string();
    assert_eq!(
        cad(EMPTY, "dxf", &["--max-bytes", &exact], 0)["entities"],
        0
    );
    for size in [&short[..], "0", "-1", "18446744073709551616"] {
        assert!(cad(EMPTY, "dxf", &["--max-bytes", size], 1)["error"].is_string());
    }
    let long = "x".repeat(512 * 1024);
    let fits = format!("999\n{}\n{EMPTY}", &long[1..]);
    assert_eq!(cad(&fits, "dxf", &[], 0)["entities"], 0);
    for oversized in [
        format!("999\n{long}\n{EMPTY}"),
        format!("{long}\n0\n{EMPTY}"),
    ] {
        assert!(
            cad(&oversized, "dxf", &[], 1)["error"]
                .as_str()
                .unwrap()
                .contains("512 KiB")
        );
    }
    assert_eq!(cad("AC1032", "dwg", &[], 0)["scope"], "header_only");
}

#[test]
fn samples_keep_the_smallest_distinct_radii_without_losing_geometry() {
    let mut drawing = String::from("0\nSECTION\n2\nENTITIES\n");
    for r in (1..=1000).rev().chain([3, 2, 1, 1, 0]) {
        drawing.push_str(&format!("0\nCIRCLE\n10\n0\n20\n0\n40\n{r}\n"));
    }
    drawing.push_str("0\nENDSEC\n0\nEOF\n");
    let v = cad(&drawing, "dxf", &["--limit", "3"], 0);
    assert_eq!(v["sample_radii"], json!([1.0, 2.0, 3.0]));
    assert_eq!(
        v["line_circle_bounds_xy"],
        json!([-1000.0, -1000.0, 1000.0, 1000.0])
    );
    assert_eq!(v["entities"], 1005);
    assert_eq!(v["invalid_line_circle"], 1);
}
