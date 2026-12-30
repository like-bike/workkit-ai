use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
struct Sample(PathBuf);
#[test]
fn inventory_is_explicit_and_complete() {
    let s = Sample::new("inventory");
    assert_eq!(s.json(&["scan", ".", "--inventory", "all"])["files"], 0);
    fs::create_dir(s.0.join("a")).unwrap();
    s.add("a/图.pdf", "abc");
    s.add("b.PDF", "1234");
    s.add("other.txt", "x");
    let v = s.json(&[
        "scan",
        ".",
        "--inventory",
        "all",
        "--ext",
        "pdf",
        "--limit",
        "1",
    ]);
    assert_eq!(
        v["items"],
        serde_json::json!([{"file":PathBuf::from("a").join("图.pdf"),"bytes":3},{"file":"b.PDF","bytes":4}])
    );
    assert_eq!(v["bytes"], 7);
    assert_eq!(
        s.json(&["scan", ".", "--limit", "1"])["largest"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(
        !s.run(&["scan", ".", "--inventory", "some"])
            .status
            .success()
    );
    assert!(
        !s.run(&["scan", "other.txt", "--inventory", "all"])
            .status
            .success()
    );
}
impl Sample {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("workkit 测试-{}-{name}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_workkit"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let o = self.run(args);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn add(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap()
    }
}
impl Drop for Sample {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("workkit 测试-{}-", std::process::id()))
        {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
}
#[test]
fn numeric_log_summary() {
    let s = Sample::new("metrics");
    s.add("test.log", "group=a ok t=30\ngroup=a ok t=6\ngroup=b ok t=95\ngroup=a ok xt=7\ngroup=a ok t=NaN\ngroup=a fail t=5\n");
    let v = s.json(&[
        "metrics", "test.log", "t", "--query", "group=a", "--query", "ok", "--limit", "1",
    ]);
    assert_eq!(
        v,
        serde_json::json!({"count":2,"skipped":2,"median":18.0,"p90":30.0,"max":30.0,"tail":[6.0]})
    );
    assert_eq!(s.json(&["metrics", "test.log", "absent"])["count"], 0);
    assert!(!s.run(&["metrics", "test.log", "x="]).status.success());
    assert!(!s.run(&["metrics", "missing", "t"]).status.success());
}
#[test]
fn duplicates_content_not_size() {
    let s = Sample::new("dupes");
    for (name, body) in [
        ("甲.txt", "abc"),
        ("乙.txt", "abc"),
        ("丙.txt", "abd"),
        ("丁.txt", "a"),
    ] {
        s.add(name, body)
    }
    let j = s.json(&["dupes", "."]);
    assert_eq!(j["groups"], 1);
    assert_eq!(j["hashed"], 3);
    assert_eq!(j["repeated_bytes"], 3);
    assert_eq!(s.json(&["scan", "."])["files"], 4);
}
#[test]
fn filters_limits_and_utf8() {
    let s = Sample::new("filter");
    s.add("中文.rs", "one\n测试 ABC\n测试 abc");
    for dir in ["target", ".agent", "nested"] {
        fs::create_dir(s.0.join(dir)).unwrap();
        s.add(&format!("{dir}/abc.rs"), "abc")
    }
    assert_eq!(s.json(&["scan", ".", "--depth", "0"])["files"], 1);
    assert_eq!(s.json(&["find", ".", "abc"])["matches"], 1);
    let j = s.json(&["grep", "中文.rs", "abc", "--limit", "1"]);
    assert_eq!(j["hits"][0]["line"], 2);
    assert_eq!(j["hits"].as_array().unwrap().len(), 1);
    assert_eq!(s.json(&["doc", "中文.rs", "--query", "测试"])["matches"], 2);
    assert!(!s.run(&["scan", ".", "--limit", "0"]).status.success());
}
#[test]
fn dxf_scope_and_precision() {
    let s = Sample::new("cad");
    s.add("图纸.dxf","0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n轮廓\n10\n0\n20\n0\n11\n3\n21\n4\n0\nCIRCLE\n10\n1\n20\n1\n40\n2\n0\nLINE\n10\n0\n20\n0\n11\n0\n21\n0\n0\nENDSEC\n0\nEOF\n");
    let j = s.json(&["cad", "图纸.dxf"]);
    assert_eq!(j["entities"], 3);
    assert_eq!(j["line_length_xy"], 5.);
    assert_eq!(j["zero_xy_lines"], 1);
    assert_eq!(
        j["line_circle_bounds_xy"],
        serde_json::json!([-1., -1., 3., 4.])
    );
    s.add("bad.dxf", "0\nSECTION\n2\nENTITIES\n");
    assert!(!s.run(&["cad", "bad.dxf"]).status.success());
}
#[test]
fn refuses_overwrite() {
    let s = Sample::new("safe");
    s.add("原件.jpg", "untouched");
    let o = s.run(&["sheet", "a.mp4", "--out", "原件.jpg"]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("已存在"));
    assert_eq!(
        fs::read_to_string(s.0.join("原件.jpg")).unwrap(),
        "untouched"
    )
}
#[test]
fn bad_inputs_are_visible() {
    let s = Sample::new("bad");
    s.add("broken.png", "bad");
    s.add("broken.docx", "bad");
    let j = s.json(&["images", "."]);
    assert_eq!(j["errors"], 1);
    assert_eq!(j["images"], 0);
    assert!(!s.run(&["doc", "broken.docx"]).status.success());
    assert!(!s.run(&["scan", "missing"]).status.success());
}

#[test]
fn pixel_diff() {
    let s = Sample::new("diff-img");
    let mut im = image::RgbaImage::new(8, 7);
    im.save(s.0.join("a.png")).unwrap();
    im.put_pixel(5, 2, image::Rgba([0, 0, 0, 9]));
    im.save(s.0.join("b.png")).unwrap();
    let args = ["diff-image", "a.png", "b.png", "--out", "图.png"];
    let v = s.json(&args);
    assert_eq!(v["changed_pixels"], 1);
    assert_eq!(v["bbox_xywh"], serde_json::json!([5, 2, 1, 1]));
    assert!(!s.run(&args).status.success());
    assert_eq!(
        image::open(s.0.join("图.png"))
            .unwrap()
            .to_rgba8()
            .get_pixel(5, 2)
            .0,
        [255, 0, 64, 255]
    );
    assert_eq!(
        s.json(&["diff-image", "a.png", "b.png", "--tolerance", "9"])["changed_pixels"],
        0
    );
    image::RgbaImage::new(2, 3).save(s.0.join("c.png")).unwrap();
    assert!(!s.run(&["diff-image", "a.png", "c.png"]).status.success());
}
#[test]
fn pinned_delivery() {
    let s = Sample::new("pin");
    let hash = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
    let args = ["verify", ".", "--require", "a.txt", "--sha256", hash];
    assert_eq!(s.run(&args).status.code(), Some(2));
    s.add("a.txt", "abc");
    assert_eq!(s.json(&args)["ok"], true);
    s.add("a.txt", "abd");
    let out = s.run(&args);
    assert_eq!(out.status.code(), Some(2));
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["failed"], 1);
    assert_eq!(value["items"][0]["error"], "SHA-256 不匹配");
    for extra in [["--require", "b.txt"], ["--sha256", hash]] {
        assert_eq!(s.run(&[&args[..], &extra].concat()).status.code(), Some(1));
    }
    assert_eq!(
        s.run(&["verify", ".", "--require", "a.txt", "--sha256", "abc"])
            .status
            .code(),
        Some(1)
    );
}

#[test]
fn delivery_manifest() {
    let s = Sample::new("deliver");
    s.add("ok.json", "{}");
    s.add("bad.zip", "broken");
    s.add("空.txt", "");
    let v = s.json(&["verify", ".", "--require", "ok.json"]);
    assert_eq!(v["ok"], true);
    assert_eq!(v["items"][0]["sha256"].as_str().unwrap().len(), 64);
    let o = s.run(&[
        "verify",
        ".",
        "--require",
        "空.txt",
        "--require",
        "bad.zip",
        "--require",
        "missing.png",
        "--require",
        "ok.json",
    ]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(
        serde_json::from_slice::<Value>(&o.stdout).unwrap()["failed"],
        3
    );
    assert!(
        !s.run(&["verify", ".", "--require", "../ok.json"])
            .status
            .success()
    );
    assert!(!s.run(&["verify", "."]).status.success());
}
#[test]
fn atlas_grid() {
    let s = Sample::new("atlas");
    let mut im = image::RgbaImage::new(9, 7);
    im.put_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    im.put_pixel(4, 2, image::Rgba([0, 0, 0, 125]));
    im.put_pixel(8, 6, image::Rgba([0, 0, 0, 255]));
    im.save(s.0.join("a.png")).unwrap();
    let v = s.json(&["atlas", "a.png", "2x2", "--tolerance", "125"]);
    assert_eq!(
        v["boxes"],
        serde_json::json!([[1, 1, 1, 1], null, null, [8, 6, 1, 1]])
    );
    assert_eq!(v["edge"], serde_json::json!([3]));
    assert_eq!(v["empty"], serde_json::json!([1, 2]));
    assert_eq!(
        s.json(&["atlas", "a.png", "2x2"])["boxes"][1],
        serde_json::json!([4, 2, 1, 1])
    );
    for grid in ["0x2", "-1x4", "2x8", "2x", "bad", "32x33"] {
        assert!(!s.run(&["atlas", "a.png", grid]).status.success());
    }
    assert!(
        !s.run(&["atlas", "a.png", "1x1", "--tolerance", "256"])
            .status
            .success()
    );
    assert!(!s.run(&["atlas", "missing.png", "1x1"]).status.success());
}

#[test]
fn paired_trials() {
    let s = Sample::new("pairs");
    let args = ["trials", "set.json"];
    let run = |rows: &str| {
        s.add(
            "set.json",
            &format!(r#"{{"trials":2,"cases":["a","b"],"results":[{rows}]}}"#),
        );
        s.run(&args)
    };
    let good = r#"["a",1,false,true],["a",2,false,true],["b",1,true,true],["b",2,true,true]"#;
    let out = run(good);
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["improved"], 1);
    assert_eq!(v["baseline_pass"], 2);
    assert_eq!(v["candidate_pass"], 4);
    for rows in [
        good.replace("false", "true"),
        good.replacen("false", "true", 1),
        good.replace("true,true", "true,false"),
        good.replace("true,true", "false,false"),
    ] {
        assert_eq!(run(&rows).status.code(), Some(2));
    }
    for rows in [
        String::new(),
        good.replace(",2,", ",1,"),
        good.replace(",2,", ",3,"),
        good.replace("false", "null"),
        good.replace("\"b\"", "\"c\""),
    ] {
        assert_eq!(run(&rows).status.code(), Some(1));
    }
}

#[test]
fn help_and_version() {
    let s = Sample::new("help");
    for (flag, phrase) in [
        ("--help", "Usage: workkit"),
        ("--help-zh", "文件分析"),
        ("-V", "workkit"),
    ] {
        let out = s.run(&[flag]);
        let help = String::from_utf8(out.stdout).unwrap();
        assert!(out.status.success() && help.contains(phrase));
        assert!(help.contains(env!("CARGO_PKG_VERSION")));
    }
    let out = s.run(&["scan", ".", "--limit", "999"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(serde_json::from_slice::<Value>(&out.stderr).unwrap()["error"].is_string());
}

#[test]
fn bundled_examples() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let s = Sample::new("example");
    let path = root.to_str().unwrap();
    let grep = s.json(&["grep", path, "failed", "--limit", "1"]);
    assert_eq!(grep["hits"][0]["file"], "notes.txt");
    assert_eq!(grep["hits"][0]["line"], 2);
    assert_eq!(
        s.json(&["verify", path, "--require", "trials.json"])["ok"],
        true
    );
    assert_eq!(
        s.json(&["trials", root.join("trials.json").to_str().unwrap()])["improved"],
        1
    );
    assert_eq!(
        s.json(&[
            "metrics",
            root.join("timings.txt").to_str().unwrap(),
            "ms",
            "--query",
            "step=export"
        ])["median"],
        18.0
    );
}

#[test]
fn missing_helpers_leave_native_commands_usable() {
    let s = Sample::new("helpers");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_workkit"))
            .current_dir(&s.0)
            .env("PATH", "")
            .env_remove("WORKKIT_PYTHON")
            .args(args)
            .output()
            .unwrap()
    };
    let d = run(&["doctor"]);
    assert!(d.status.success());
    let info: Value = serde_json::from_slice(&d.stdout).unwrap();
    for key in ["ffmpeg", "ffprobe", "pymupdf"] {
        assert_eq!(info.get(key), Some(&Value::Null));
    }
    s.add("a.txt", "local");
    assert!(run(&["doc", "a.txt"]).status.success());
    s.add("a.pdf", "broken");
    assert_eq!(run(&["doc", "a.pdf"]).status.code(), Some(1));
}

#[test]
fn docx_body_and_validation() {
    use std::io::Write;
    let s = Sample::new("docx");
    let file = fs::File::create(s.0.join("example.docx")).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opt = zip::write::SimpleFileOptions::default();
    zip.start_file("[Content_Types].xml", opt).unwrap();
    zip.write_all(b"<Types/>").unwrap();
    zip.start_file("word/document.xml", opt).unwrap();
    zip.write_all(b"<document><p><t>One</t></p><p><t>Two &amp; three</t></p></document>")
        .unwrap();
    drop(zip.finish().unwrap());
    assert_eq!(
        s.json(&["doc", "example.docx", "--query", "two"])["items"][0],
        serde_json::json!({"line":2,"text":"Two & three"})
    );
    assert_eq!(
        s.json(&["verify", ".", "--require", "example.docx"])["ok"],
        true
    );
}

#[cfg(unix)]
#[test]
fn skip_symlinks_and_reject_escaping_manifest_links() {
    use std::os::unix::fs::symlink;
    let s = Sample::new("links");
    s.add("outside.txt", "private");
    fs::create_dir(s.0.join("inside")).unwrap();
    symlink("../outside.txt", s.0.join("inside/link.txt")).unwrap();
    symlink(".", s.0.join("inside/loop")).unwrap();
    let v = s.json(&["scan", "inside"]);
    assert_eq!(v["files"], 0);
    assert_eq!(v["skipped"], 2);
    assert_eq!(
        s.run(&["verify", "inside", "--require", "link.txt"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn incompatible_options_and_empty_extensions_are_rejected() {
    let s = Sample::new("options");
    s.add("a.txt", "abc");
    s.add("a.dwg", "AC1027");
    for args in [
        &["doctor", "--limit", "1"][..],
        &["doctor", "--ext", "txt"],
        &["doctor", "--depth", "2"],
        &["verify", ".", "--require", "a.txt", "--limit", "1"],
        &["cad", "a.dwg", "--depth", "0"],
        &["cad", "a.dwg", "--max-bytes", "100"],
        &["doc", "a.txt", "--ext", "txt"],
        &["doc", "a.txt", "--no-ignore"],
        &["scan", ".", "--ext", ""],
        &["scan", ".", "--ext", "--no-ignore"],
        &["scan", ".", "--exclude", "--no-ignore"],
        &["scan", ".", "--ext", "rs, ,txt"],
        &["scan", ".", "--ext", "."],
        &["scan", ".", "--ext", "rs,"],
        &["scan", ".", "--exclude", ""],
    ] {
        let out = s.run(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(serde_json::from_slice::<Value>(&out.stderr).unwrap()["error"].is_string());
    }
    assert_eq!(s.json(&["scan", ".", "--ext", " .TXT ,rs"])["files"], 1);
}

#[test]
fn subcommand_help_never_opens_inputs() {
    let s = Sample::new("subhelp");
    for command in [
        "scan",
        "find",
        "grep",
        "dupes",
        "doc",
        "cad",
        "images",
        "media",
        "sheet",
        "atlas",
        "diff-image",
        "metrics",
        "trials",
        "verify",
        "doctor",
    ] {
        for args in [
            vec![command, "--help"],
            vec![command, "--help-zh"],
            vec!["help", command],
        ] {
            let out = s.run(&args);
            let msg = String::from_utf8(out.stdout).unwrap();
            assert!(out.status.success() && msg.contains(command), "{args:?}");
            assert_eq!(
                msg.contains("--depth"),
                matches!(
                    command,
                    "scan" | "find" | "grep" | "dupes" | "images" | "media"
                )
            );
        }
    }
    assert!(!s.run(&["nonesuch", "--help"]).status.success());
    assert!(s.run(&["scan", "missing", "--help-zh"]).status.success());
    s.add("flags.txt", "Search for --help");
    assert_eq!(s.json(&["grep", ".", "--help"])["hits"][0]["line"], 1);
    assert_eq!(
        s.json(&["doc", "flags.txt", "--query", "--help"])["matches"],
        1
    );
}

#[test]
fn scoped_ignore_and_overrides() {
    let s = Sample::new("ignores");
    s.add(".gitignore", "*.txt\n!keep.txt\n/only.rs\nblocked/\n");
    for dir in ["build", "out", "vendor", "nested", "blocked", ".git"] {
        fs::create_dir(s.0.join(dir)).unwrap();
        s.add(&format!("{dir}/only.rs"), "a");
    }
    s.add("only.rs", "a");
    s.add("skip.txt", "a");
    s.add("keep.txt", "a");
    s.add("nested/.gitignore", "!child.txt\n");
    s.add("nested/child.txt", "a");
    let query = ["scan", ".", "--ext", "rs,txt"];
    assert_eq!(s.json(&query)["files"], 3);
    assert_eq!(s.json(&[&query[..], &["--no-ignore"]].concat())["files"], 6);
    assert_eq!(
        s.json(&[&query[..], &["--no-default-excludes"]].concat())["files"],
        6
    );
    assert_eq!(
        s.json(&[&query[..], &["--exclude", "nested/", "--exclude", "keep*"]].concat())["files"],
        0
    );
    assert_eq!(s.json(&["scan", "nested", "--ext", "txt"])["files"], 1);
    assert_eq!(s.json(&["scan", "build"])["files"], 1);
    assert_eq!(
        s.json(&["grep", ".", "a", "--ext", "rs,txt"])["searched"],
        3
    );
}

#[test]
fn office_diagnostics_and_image_magic() {
    let s = Sample::new("formats");
    for name in ["sample.PPTX", "sample.xlsx"] {
        fs::write(s.0.join(name), [0xff, 0xee]).unwrap();
        let out = s.run(&["doc", name]);
        assert_eq!(out.status.code(), Some(1));
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.contains("verify") && !err.contains("valid UTF-8"));
    }
    image::RgbaImage::new(2, 2).save(s.0.join("a.png")).unwrap();
    fs::copy(s.0.join("a.png"), s.0.join("a.jpg")).unwrap();
    assert!(!s.run(&["atlas", "a.jpg", "1x1"]).status.success());
    fs::write(s.0.join("b.png"), b"not an image, wrong header").unwrap();
    assert!(!s.run(&["atlas", "b.png", "1x1"]).status.success());
    assert_eq!(s.json(&["atlas", "a.png", "1x1"])["w"], 2);
}
