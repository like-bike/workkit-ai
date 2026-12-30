use super::*;
pub fn tool(name: &str) -> Result<Command> {
    let paths = env::var_os("PATH").ok_or("Missing PATH / 缺少 PATH")?;
    let suffix = env::consts::EXE_SUFFIX;
    for dir in env::split_paths(&paths).filter(|p| p.is_absolute()) {
        let mut candidates = vec![name];
        if name == "python" && cfg!(unix) {
            candidates.push("python3");
        }
        for candidate in candidates {
            let exe = dir.join(format!("{candidate}{suffix}"));
            if exe.is_file() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if exe.metadata()?.permissions().mode() & 0o111 == 0 {
                        continue;
                    }
                }
                return Ok(Command::new(exe));
            }
        }
    }
    Err(format!("Cannot find {name} on PATH").into())
}
pub fn doctor() -> Result<Value> {
    let mut v = json!({"version":env!("CARGO_PKG_VERSION"),"native":["scan","grep","find","dupes","images","docx","text","cad","metrics","trials","atlas","diff-image","verify"]});
    for (name, args) in [
        ("ffmpeg", vec!["-version"]),
        ("ffprobe", vec!["-version"]),
        (
            "python",
            vec!["-I", "-c", "import pymupdf;print(pymupdf.VersionBind)"],
        ),
    ] {
        let result = tool(name).and_then(|mut cmd| Ok(cmd.args(args).output()?));
        v[if name == "python" { "pymupdf" } else { name }] = match result {
            Ok(o) if o.status.success() => json!(clip(
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .next()
                    .unwrap_or_default(),
                80
            )),
            _ => Value::Null,
        };
    }
    Ok(v)
}
pub fn probe(path: &Path) -> Result<Value> {
    let o=tool("ffprobe")?.args(["-v","error","-protocol_whitelist","file","-show_entries","format=duration,size:stream=codec_type,codec_name,width,height,avg_frame_rate,sample_rate,channels","-of","json"]).arg(path.canonicalize()?).output()?;
    if !o.status.success() {
        return Err(clip(&String::from_utf8_lossy(&o.stderr), 200).into());
    }
    let v: Value = serde_json::from_slice(&o.stdout)?;
    let streams = v["streams"]
        .as_array()
        .ok_or("No media streams / 没有媒体流")?;
    let mut info = json!({"seconds":v["format"]["duration"].as_str().and_then(|s|s.parse::<f64>().ok()),"bytes":path.metadata()?.len(),"streams":streams.len()});
    for kind in ["video", "audio"] {
        if let Some(x) = streams.iter().find(|x| x["codec_type"] == kind) {
            let mut val = x.clone();
            val.as_object_mut().unwrap().remove("codec_type");
            info[kind] = val;
        }
    }
    Ok(info)
}
pub fn sheet(a: &Args) -> Result<Value> {
    let out = a
        .out
        .as_ref()
        .ok_or("Specify --out NEW.jpg / 请用 --out 指定新的 JPG 文件")?;
    if !matches!(ext(out).as_str(), "jpg" | "jpeg") || out.try_exists()? {
        return Err("Expected a new JPEG path / 只允许新建 JPG，目标已存在或扩展名错误".into());
    }
    let info = probe(&a.path)?;
    let sec = info["seconds"]
        .as_f64()
        .filter(|d| *d > 0.0 && d.is_finite())
        .ok_or("Duration unavailable / 无法取得时长")?;
    if info["video"].is_null() {
        return Err("Missing video stream / 缺少视频流".into());
    }
    thumbnails(&[a.path.as_path(); 9], out, Some(sec))?;
    Ok(json!({"output":out,"size":"960x540","frames":9,"seconds":sec}))
}
pub fn thumbnails(paths: &[&Path], out: &Path, duration: Option<f64>) -> Result<()> {
    if !matches!(ext(out).as_str(), "jpg" | "jpeg") || out.try_exists()? {
        return Err("Expected a new JPEG path / 只允许新建 JPG，目标已存在或扩展名错误".into());
    }
    if paths.is_empty() {
        return Err("No usable images / 没有可用图片".into());
    }
    let mut cmd = tool("ffmpeg")?;
    cmd.args(["-v", "error", "-nostdin", "-filter_complex_threads", "2"]);
    let mut filter = String::new();
    for (i, path) in paths.iter().enumerate() {
        cmd.args(["-threads", "1", "-protocol_whitelist", "file"]);
        if let Some(sec) = duration {
            let t = (i as f64 + 0.5) * sec / 9.;
            cmd.args(["-ss", &format!("{t:.6}")]);
        } else {
            cmd.args(["-pattern_type", "none", "-f", "image2"]);
        }
        cmd.arg("-i").arg(path.canonicalize()?);
        filter.push_str(&format!("[{i}:v:0]trim=end_frame=1,setpts=PTS-STARTPTS,scale=318:178:force_original_aspect_ratio=decrease,pad=320:180:(ow-iw)/2:(oh-ih)/2,setsar=1[v{i}];"));
    }
    for i in 0..paths.len() {
        filter.push_str(&format!("[v{i}]"))
    }
    if paths.len() == 1 {
        filter.push_str("null")
    } else {
        let layout = (0..paths.len())
            .map(|i| format!("{}_{}", i % 3 * 320, i / 3 * 180))
            .collect::<Vec<_>>()
            .join("|");
        filter.push_str(&format!(
            "xstack=inputs={}:layout={layout}:fill=black",
            paths.len()
        ));
    }
    let o = cmd
        .args([
            "-filter_complex",
            &filter,
            "-frames:v",
            "1",
            "-an",
            "-q:v",
            "3",
            "-c:v",
            "mjpeg",
            "-f",
            "image2pipe",
            "pipe:1",
        ])
        .output()?;
    if !o.status.success() || !o.stdout.starts_with(&[255, 216]) || !o.stdout.ends_with(&[255, 217])
    {
        return Err(format!(
            "Preview failed, check format and duration / 生成预览失败，请检查输入格式和时长。{}",
            clip(&String::from_utf8_lossy(&o.stderr), 200)
        )
        .into());
    }
    File::create_new(out)?.write_all(&o.stdout)?;
    Ok(())
}
