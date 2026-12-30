use super::*;
use quick_xml::{Reader, events::Event};

const PDF: &str = r#"
import sys,json,pymupdf
sys.stdout.reconfigure(encoding='utf-8')
path,page,q,n=sys.argv[1:5]
page=int(page);n=int(n)
with pymupdf.open(path) as d:
 if not d.is_pdf or d.needs_pass: raise ValueError('Expected an unencrypted PDF')
 if page>len(d): raise ValueError('Page outside document')
 rows=[];used=0;seen=0
 for i in ([page-1] if page else range(len(d))):
  text=' '.join(d[i].get_text().split());seen+=1
  if not text: continue
  k=text.lower().find(q)
  if k<0: continue
  start=max(k-min(100,n//4),0)
  snippet=text[start:start+n-used]
  rows.append(dict(page=i+1,text=snippet));used+=len(snippet)
  if used>=n or len(rows)>=int(sys.argv[5]):break
 print(json.dumps(dict(pages=len(d),checked=seen,items=rows),ensure_ascii=False))
"#;
fn docx(p: &Path) -> Result<String> {
    let mut zip = zip::ZipArchive::new(File::open(p)?)?;
    let part = zip.by_name("word/document.xml")?;
    if part.size() > 32 * 1024 * 1024 {
        return Err("DOCX XML exceeds 32 MiB / DOCX 主文档 XML 超过 32 MiB".into());
    }
    let mut reader = Reader::from_reader(BufReader::new(part.take(32 * 1024 * 1024)));
    let mut buf = Vec::new();
    let mut s = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Eof => break,
            Event::Start(ref e) if e.local_name().as_ref() == b"t" => in_text = true,
            Event::End(ref e) if e.local_name().as_ref() == b"t" => in_text = false,
            Event::End(ref e) if e.local_name().as_ref() == b"p" => s.push('\n'),
            Event::Empty(ref e) if matches!(e.local_name().as_ref(), b"tab" | b"br") => s.push(' '),
            Event::Text(ref e) if in_text => s.push_str(&e.unescape()?),
            _ => (),
        }
        buf.clear();
    }
    Ok(s)
}
pub fn extract(a: &Args) -> Result<Value> {
    let suffix = ext(&a.path);
    if matches!(suffix.as_str(), "pptx" | "xlsx") {
        return Err(format!("doc cannot extract .{suffix} text. Use verify for package checks / doc 暂不支持提取 .{suffix}，可用 verify 检查文件结构").into());
    }
    if suffix == "pdf" {
        let o = media::tool("python")?
            .args(["-I", "-c", PDF])
            .arg(a.path.canonicalize()?)
            .arg(a.page.unwrap_or(0).to_string())
            .arg(&a.key)
            .arg(a.chars.to_string())
            .arg(a.limit.to_string())
            .output()?;
        if !o.status.success() {
            return Err(format!(
                "Cannot extract PDF, check PyMuPDF / PDF 需要可用的 PyMuPDF。{}",
                String::from_utf8_lossy(&o.stderr)
                    .lines()
                    .last()
                    .unwrap_or("Extraction failed / 提取失败")
            )
            .into());
        }
        return Ok(serde_json::from_slice(&o.stdout)?);
    }
    if a.page.is_some() {
        return Err("Only PDFs support --page / --page 只适用于 PDF".into());
    }
    let s = if suffix == "docx" {
        docx(&a.path)?
    } else {
        if a.path.metadata()?.len() > 32 * 1024 * 1024 {
            return Err("Text exceeds 32 MiB / 文本超过 32 MiB".into());
        }
        fs::read_to_string(&a.path)?
    };
    let mut result = vec![];
    let mut left = a.chars;
    let mut matches = 0;
    for (i, line) in s.lines().enumerate() {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        let low = text.to_lowercase();
        let Some(pos) = low.find(&a.key) else {
            continue;
        };
        matches += 1;
        if left == 0 || result.len() >= a.limit {
            continue;
        }
        let start = low[..pos]
            .chars()
            .count()
            .saturating_sub((left / 4).min(100));
        let snippet: String = text.chars().skip(start).take(left).collect();
        left -= snippet.chars().count();
        result.push(json!({"line":i+1,"text":snippet}));
    }
    Ok(json!({"chars":s.chars().count(),"matches":matches,"items":result}))
}
