use super::*;
use image::{ImageDecoder, ImageReader, Rgba, RgbaImage};
use sha2::{Digest, Sha256};

fn decode(p: &Path) -> Result<RgbaImage> {
    let expected = image::ImageFormat::from_path(p)
        .map_err(|_| "Unsupported image extension / 不支持的图片扩展名")?;
    // Start without a format hint so unrecognized magic cannot fall back to the extension.
    let reader = ImageReader::new(BufReader::new(File::open(p)?)).with_guessed_format()?;
    if reader.format() != Some(expected) {
        return Err("Extension does not match content / 扩展名与内容不符".into());
    }
    let decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > 32_000_000 {
        return Err("Image exceeds 32 MP / 超过 3200 万像素".into());
    }
    Ok(image::DynamicImage::from_decoder(decoder)?.into_rgba8())
}

pub fn diff(a: &Args) -> Result<Value> {
    let mut reference = decode(&a.path)?;
    let candidate = decode(Path::new(&a.key))?;
    let (w, h) = reference.dimensions();
    if (w, h) != candidate.dimensions() {
        return Err(format!(
            "Image dimensions differ / 尺寸不一致 {:?} / {:?}",
            (w, h),
            candidate.dimensions()
        )
        .into());
    }
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    let mut count = 0u32;
    let mut peak = 0;
    for (x, y, p) in reference.enumerate_pixels_mut() {
        let q = candidate.get_pixel(x, y);
        let delta =
            p.0.iter()
                .zip(q.0)
                .map(|(&v, u)| v.abs_diff(u))
                .max()
                .unwrap();
        peak = peak.max(delta);
        if delta > a.tolerance {
            count += 1;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            *p = Rgba([255, 0, 64, 255]);
        } else {
            let gray = 168 + p[1] / 4;
            *p = Rgba([gray, gray, gray, 255]);
        }
    }
    if let Some(out) = &a.out {
        if ext(out) != "png" {
            return Err("Expected a new PNG path / 仅支持新建 PNG".into());
        }
        let mut file = File::create_new(out)?;
        reference.write_to(&mut file, image::ImageFormat::Png)?;
    }
    let bbox = (count > 0).then(|| [x0, y0, x1 - x0 + 1, y1 - y0 + 1]);
    Ok(
        json!({"size":[w,h],"identical":peak==0,"max_delta":peak,"tolerance":a.tolerance,
    "changed_pixels":count,"changed_percent":100.0*f64::from(count)/f64::from(w*h),"bbox_xywh":bbox,"out":a.out}),
    )
}

fn package(path: &Path, main: &str) -> Result<Value> {
    let mut zip = zip::ZipArchive::new(File::open(path)?)?;
    if zip.is_empty() || zip.len() > 20000 {
        return Err("Empty archive or more than 20000 entries / 压缩包为空或超过 20000 项".into());
    }
    if !main.is_empty() {
        zip.by_name("[Content_Types].xml")?;
        let mut part = zip.by_name(main)?;
        if part.size() == 0 || part.size() > 32 * 1024 * 1024 {
            return Err("Main XML empty or too large / 主 XML 为空或过大".into());
        }
        let mut xml = Vec::new();
        (&mut part)
            .take(32 * 1024 * 1024 + 1)
            .read_to_end(&mut xml)?;
        let mut r = quick_xml::Reader::from_reader(&xml[..]);
        use quick_xml::events::Event;
        let mut depth = 0u32;
        let mut roots = 0;
        loop {
            let e = r.read_event()?;
            if depth == 0 && matches!(e, Event::Start(_) | Event::Empty(_)) {
                roots += 1;
            }
            match e {
                Event::Start(_) => depth += 1,
                Event::End(_) => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or("Invalid XML nesting / XML 层级错误")?
                }
                Event::Eof => break,
                _ => (),
            }
        }
        if roots != 1 || depth != 0 {
            return Err("Invalid main XML / 主 XML 结构错误".into());
        }
    }
    let mut remaining = 512 * 1024 * 1024u64;
    for i in 0..zip.len() {
        let mut member = zip.by_index(i)?;
        if member.enclosed_name().is_none() {
            return Err("Unsafe archive path / 不安全的压缩包路径".into());
        }
        let n = io::copy(&mut (&mut member).take(remaining + 1), &mut io::sink())?;
        if n != member.size() || n > remaining {
            return Err(
                "Unpacked size incorrect or exceeds 512 MiB / 解压大小异常或超过 512 MiB".into(),
            );
        }
        remaining -= n;
    }
    Ok(json!({"entries":zip.len(),"main":main}))
}

fn inspect(p: &Path) -> Result<Value> {
    if !p.is_file() || p.metadata()?.len() == 0 {
        return Err("Missing or empty file / 文件缺失或为空".into());
    }
    let details = match ext(p).as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" => json!({"dimensions":decode(p)?.dimensions()}),
        "docx" => package(p, "word/document.xml")?,
        "pptx" => package(p, "ppt/presentation.xml")?,
        "xlsx" => package(p, "xl/workbook.xml")?,
        "zip" => package(p, "")?,
        "pdf" => {
            let code = "import sys,pymupdf as m\nd=m.open(sys.argv[1])\nif not d.is_pdf or d.needs_pass or d.is_repaired or not len(d): sys.exit(1)\nfor page in d: page.get_displaylist()\nprint(len(d))";
            let o = media::tool("python")?
                .args(["-I", "-c", code])
                .arg(p)
                .output()?;
            if !o.status.success() {
                return Err("PDF open or parse failed / PDF 无法正常打开或解析".into());
            }
            json!({"pages":String::from_utf8(o.stdout)?.trim().parse::<usize>()?})
        }
        kind @ ("mp4" | "mkv" | "mov" | "webm" | "wav" | "mp3" | "flac" | "m4a") => {
            let info = media::probe(p)?;
            let stream = if matches!(kind, "mp4" | "mkv" | "mov" | "webm") {
                "video"
            } else {
                "audio"
            };
            if info[stream].is_null() {
                return Err("Expected stream missing / 缺少预期音视频流".into());
            }
            json!({"stream":stream,"seconds":info["seconds"]})
        }
        "json" => {
            if p.metadata()?.len() > 32 * 1024 * 1024 {
                return Err("JSON exceeds 32 MiB / JSON 超过 32 MiB".into());
            }
            serde_json::from_reader::<_, Value>(BufReader::new(File::open(p)?))?;
            json!("json")
        }
        _ => json!("bytes_only"),
    };
    let mut digest = Sha256::new();
    let bytes = io::copy(&mut File::open(p)?, &mut digest)?;
    Ok(json!({"bytes":bytes,"sha256":format!("{:x}",digest.finalize()),"check":details}))
}
pub fn verify(a: &Args) -> Result<Value> {
    let root = a.path.canonicalize()?;
    if !root.is_dir() || a.filters.is_empty() || a.filters.len() > 100 {
        return Err("Expected directory and 1 to 100 relative paths / 指定目录及 1 至 100 个 --require 相对路径".into());
    }
    if a.expected_sha256.is_some() && a.filters.len() != 1 {
        return Err("Digest requires exactly one file / --sha256 仅适用于单个 --require".into());
    }
    let mut rows = vec![];
    let mut failed = 0;
    for name in &a.filters {
        if name.contains(':')
            || !Path::new(name)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Expected relative path inside root / 清单只允许目录内相对路径".into());
        }
        let check = root
            .join(name)
            .canonicalize()
            .map_err(Into::into)
            .and_then(|p| {
                if !p.starts_with(&root) {
                    return Err("Path escapes root / 路径越界".into());
                }
                inspect(&p)
            });
        let mut row = check.unwrap_or_else(|e| {
            failed += 1;
            json!({"error":clip(&e.to_string(),200)})
        });
        if let (Some(expected), Some(actual)) = (&a.expected_sha256, row["sha256"].as_str())
            && actual != expected
        {
            failed += 1;
            row["error"] = json!("SHA-256 不匹配");
        }
        row["path"] = json!(name);
        rows.push(row);
    }
    Ok(json!({"ok":failed==0,"failed":failed,"items":rows}))
}

pub fn atlas(a: &Args) -> Result<Value> {
    let (cols, rows) = a
        .key
        .split_once('x')
        .ok_or("Expected COLSxROWS / 网格格式应为 列x行")?;
    let (cols, rows) = (cols.parse::<u32>()?, rows.parse::<u32>()?);
    if !(1..=32).contains(&cols) || !(1..=32).contains(&rows) {
        return Err("Expected 1 to 32 cells per axis / 每轴支持 1..32 格".into());
    }
    let im = decode(&a.path)?;
    let (w, h) = im.dimensions();
    if cols > w || rows > h {
        return Err("More cells than pixels / 格数大于像素数".into());
    }
    let mut boxes = Vec::new();
    let mut edge = Vec::new();
    let mut empty = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let (l, t, r, b) = (
                col * w / cols,
                row * h / rows,
                (col + 1) * w / cols,
                (row + 1) * h / rows,
            );
            let (mut x0, mut y0, mut x1, mut y1) = (r, b, l, t);
            for y in t..b {
                for x in l..r {
                    if im.get_pixel(x, y)[3] > a.tolerance {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x + 1);
                        y1 = y1.max(y + 1);
                    }
                }
            }
            if x0 >= x1 {
                empty.push(boxes.len());
                boxes.push(Value::Null);
            } else {
                if x0 == l || y0 == t || x1 == r || y1 == b {
                    edge.push(boxes.len())
                }
                boxes.push(json!([x0, y0, x1 - x0, y1 - y0]));
            }
        }
    }
    Ok(json!({"w":w,"h":h,"cols":cols,"rows":rows,"boxes":boxes,"edge":edge,"empty":empty}))
}
