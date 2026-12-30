use super::*;

pub struct Args {
    pub cmd: String,
    pub path: PathBuf,
    pub key: String,
    pub ext: Vec<String>,
    pub filters: Vec<String>,
    pub depth: usize,
    pub limit: usize,
    pub chars: usize,
    pub page: Option<usize>,
    pub out: Option<PathBuf>,
    pub tolerance: u8,
    pub expected_sha256: Option<String>,
    pub inventory: bool,
    pub max_bytes: u64,
    pub no_ignore: bool,
    pub no_default_excludes: bool,
    pub excludes: Vec<String>,
}
fn num(s: &str, min: usize, max: usize) -> Result<usize> {
    let n = s.parse::<usize>()?;
    if !(min..=max).contains(&n) {
        return Err(format!("Value out of range / 参数范围 {min}..{max}").into());
    }
    Ok(n)
}
fn walks(cmd: &str) -> bool {
    matches!(cmd, "scan" | "find" | "grep" | "dupes" | "images" | "media")
}
fn limited(cmd: &str) -> bool {
    walks(cmd) || matches!(cmd, "cad" | "doc" | "metrics" | "trials")
}

pub fn help(command: Option<&str>, chinese: bool) -> Result<String> {
    let all = if chinese {
        include_str!("help.zh-CN.txt")
    } else {
        include_str!("help.txt")
    };
    let Some(cmd) = command else {
        return Ok(all.into());
    };
    let mut lines = all
        .lines()
        .filter(|line| line.starts_with("  ") && line.split_whitespace().next() == Some(cmd))
        .peekable();
    if cmd.starts_with('-') || lines.peek().is_none() {
        return Err(format!("Unknown command / 未知命令 {cmd}").into());
    }
    let mut text = String::new();
    for line in lines {
        text.push_str("workkit ");
        text.push_str(line.trim_start());
        text.push('\n');
    }
    if limited(cmd) {
        text.push_str("  --limit 1..100 (8)\n");
    }
    if walks(cmd) {
        text.push_str("  --depth 0..32 (5)  --ext jpg,png  --exclude GLOB ...  --no-ignore  --no-default-excludes\n");
    }
    if cmd == "doc" {
        text.push_str("  --chars 80..12000 (1200)\n");
    }
    Ok(text)
}

impl Args {
    pub fn parse(mut a: impl Iterator<Item = String>) -> Result<Self> {
        let cmd = a.next().unwrap_or_default();
        let path = if cmd == "doctor" {
            PathBuf::new()
        } else {
            PathBuf::from(
                a.next()
                    .ok_or("Provide a file or directory / 请指定文件或目录")?,
            )
        };
        let mut v = Args {
            cmd,
            path,
            key: String::new(),
            ext: vec![],
            filters: vec![],
            depth: 5,
            limit: 8,
            chars: 1200,
            page: None,
            out: None,
            tolerance: 0,
            expected_sha256: None,
            inventory: false,
            max_bytes: 64 * 1024 * 1024,
            no_ignore: false,
            no_default_excludes: false,
            excludes: Vec::new(),
        };
        if v.cmd == "atlas" {
            v.key = a.next().ok_or("Expected COLSxROWS / 缺少网格列x行")?;
        } else if v.cmd == "diff-image" {
            v.key = a.next().ok_or("Missing candidate image / 缺少待测图片")?;
        } else if v.cmd == "metrics" {
            v.key = a.next().ok_or("Missing numeric key / 缺少数字字段名")?;
            if v.key.is_empty()
                || !v
                    .key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                return Err("Invalid field name / 无效字段名".into());
            }
        } else if matches!(v.cmd.as_str(), "find" | "grep") {
            v.key = a
                .next()
                .ok_or("Missing search term / 缺少关键词")?
                .to_lowercase();
            if v.key.is_empty() {
                return Err("Empty search term / 关键词不能为空".into());
            }
        }
        let walk = walks(&v.cmd);
        while let Some(k) = a.next() {
            match k.as_str() {
                "--no-ignore" if walk => {
                    v.no_ignore = true;
                    continue;
                }
                "--no-default-excludes" if walk => {
                    v.no_default_excludes = true;
                    continue;
                }
                _ => {}
            }
            let s = a
                .next()
                .ok_or_else(|| format!("Missing option value / 缺少 {k} 的值"))?;
            if s.starts_with("--") && matches!(k.as_str(), "--ext" | "--exclude") {
                return Err(format!("Missing option value / 缺少 {k} 的值").into());
            }
            match k.as_str() {
                "--limit" if limited(&v.cmd) && (v.cmd != "cad" || ext(&v.path) == "dxf") => {
                    v.limit = num(&s, 1, 100)?
                }
                "--inventory" if v.cmd == "scan" && s == "all" => v.inventory = true,
                "--depth" if walk => v.depth = num(&s, 0, 32)?,
                "--max-bytes" if v.cmd == "cad" && ext(&v.path) == "dxf" => {
                    v.max_bytes = s.parse()?;
                    if v.max_bytes == 0 {
                        return Err("--max-bytes must be positive / 文件上限必须大于零".into());
                    }
                }
                "--exclude" if walk && !s.trim().is_empty() => v.excludes.push(s),
                "--ext" if walk => {
                    v.ext = s
                        .split(',')
                        .map(|x| x.trim().trim_start_matches('.').to_lowercase())
                        .collect();
                    if v.ext.iter().any(String::is_empty) {
                        return Err("Empty extension in --ext / 扩展名不能为空".into());
                    }
                }
                "--chars" if v.cmd == "doc" => v.chars = num(&s, 80, 12000)?,
                "--page" if v.cmd == "doc" => v.page = Some(num(&s, 1, 1000000)?),
                "--query" if v.cmd == "doc" => v.key = s.to_lowercase(),
                "--query" if v.cmd == "metrics" && !s.is_empty() => v.filters.push(s),
                "--require" if v.cmd == "verify" && !s.is_empty() => v.filters.push(s),
                "--sha256" if v.cmd == "verify" => {
                    if v.expected_sha256.is_some()
                        || s.len() != 64
                        || !s.bytes().all(|b| b.is_ascii_hexdigit())
                    {
                        return Err("Expected one 64-digit hex digest / --sha256 只接受一个 64 位十六进制值".into());
                    }
                    v.expected_sha256 = Some(s.to_ascii_lowercase());
                }
                "--tolerance" if matches!(v.cmd.as_str(), "diff-image" | "atlas") => {
                    v.tolerance = s.parse()?
                }
                "--out" if matches!(v.cmd.as_str(), "sheet" | "images" | "diff-image") => {
                    v.out = Some(s.into())
                }
                _ => {
                    return Err(
                        format!("Unknown or incompatible option / 未知或不适用的选项 {k}").into(),
                    );
                }
            }
        }
        Ok(v)
    }
}
pub fn run(a: &Args) -> Result<Value> {
    match a.cmd.as_str() {
        "atlas" => qa::atlas(a),
        "diff-image" => qa::diff(a),
        "verify" => qa::verify(a),
        "doctor" => media::doctor(),
        "doc" => docs::extract(a),
        "metrics" => metrics::summarize(a),
        "trials" => metrics::trials(a),
        "cad" => cad::inspect(a),
        "sheet" => media::sheet(a),
        "scan" | "find" | "dupes" | "grep" | "images" | "media" => files::run(a),
        _ => Err("Unknown command, see --help / 未知命令，请用 --help 查看用法".into()),
    }
}
