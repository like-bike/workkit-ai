use super::*;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap as Map, time::SystemTime};

use ignore::gitignore::{Gitignore, GitignoreBuilder};

#[cfg(windows)]
mod reparse {
    use super::*;
    use std::os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    };
    use windows_sys::Win32::{
        Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FileAttributeTagInfo, GetFileInformationByHandleEx,
        },
        System::SystemServices::{
            IO_REPARSE_TAG_CLOUD, IO_REPARSE_TAG_CLOUD_MASK, IO_REPARSE_TAG_FILE_PLACEHOLDER,
            IO_REPARSE_TAG_ONEDRIVE,
        },
    };

    fn cloud(tag: u32) -> bool {
        tag & !IO_REPARSE_TAG_CLOUD_MASK == IO_REPARSE_TAG_CLOUD
            || matches!(
                tag,
                IO_REPARSE_TAG_ONEDRIVE | IO_REPARSE_TAG_FILE_PLACEHOLDER
            )
    }

    pub(super) fn skip_link(path: &Path, metadata: &fs::Metadata) -> io::Result<bool> {
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
            return Ok(false);
        }
        if metadata.is_symlink() {
            return Ok(true);
        }
        // Inspect the tag without following junctions or reading the file contents.
        let file = fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        let mut info = FILE_ATTRIBUTE_TAG_INFO::default();
        // SAFETY: the handle stays open and the writable buffer matches FileAttributeTagInfo.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileAttributeTagInfo,
                (&raw mut info).cast(),
                size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(!cloud(info.ReparseTag))
    }

    #[test]
    fn only_cloud_reparse_tags_pass() {
        use windows_sys::Win32::System::SystemServices::{
            IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK,
        };
        for tag in [
            IO_REPARSE_TAG_CLOUD,
            IO_REPARSE_TAG_CLOUD | 0x1000,
            IO_REPARSE_TAG_CLOUD | 0xF000,
            IO_REPARSE_TAG_ONEDRIVE,
            IO_REPARSE_TAG_FILE_PLACEHOLDER,
        ] {
            assert!(cloud(tag));
        }
        for tag in [
            0,
            IO_REPARSE_TAG_SYMLINK,
            IO_REPARSE_TAG_MOUNT_POINT,
            0x80000000,
        ] {
            assert!(!cloud(tag));
        }
    }
}
#[cfg(windows)]
use reparse::skip_link;

#[cfg(not(windows))]
fn skip_link(_: &Path, m: &fs::Metadata) -> io::Result<bool> {
    Ok(m.is_symlink())
}

fn skip_directory(name: &std::ffi::OsStr, a: &Args) -> bool {
    let name = name.to_string_lossy().to_lowercase();
    matches!(name.as_str(), ".git" | ".agent" | ".svn")
        || (!a.no_default_excludes
            && matches!(
                name.as_str(),
                "node_modules"
                    | "target"
                    | ".venv"
                    | "__pycache__"
                    | ".next"
                    | "dist"
                    | ".cache"
                    | ".pytest_cache"
                    | "build"
                    | "out"
                    | "vendor"
            ))
}

fn local_rules(dir: &Path) -> Result<Option<Gitignore>> {
    let path = dir.join(".gitignore");
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !meta.is_file() || skip_link(&path, &meta)? {
        return Ok(None);
    }
    let mut builder = GitignoreBuilder::new(dir);
    if let Some(err) = builder.add(path) {
        return Err(err.into());
    }
    Ok(Some(builder.build()?))
}

struct Rules {
    excludes: Gitignore,
    nested: Vec<Gitignore>,
}
impl Rules {
    fn new(a: &Args) -> Result<Self> {
        let mut builder = GitignoreBuilder::new(&a.path);
        for pattern in &a.excludes {
            builder.add_line(None, pattern)?;
        }
        Ok(Self {
            excludes: builder.build()?,
            nested: vec![],
        })
    }

    fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        // A nearer .gitignore takes precedence. Explicit exclusions always apply.
        self.excludes.matched(path, is_dir).is_ignore()
            || self
                .nested
                .iter()
                .rev()
                .map(|r| r.matched(path, is_dir))
                .find(|m| !m.is_none())
                .is_some_and(|m| m.is_ignore())
    }
}

struct Item {
    p: PathBuf,
    name: String,
    size: u64,
    mtime: Option<SystemTime>,
    ext: String,
}
#[derive(Default)]
struct Index {
    items: Vec<Item>,
    errors: usize,
    examples: Vec<String>,
    skipped: usize,
}
impl Index {
    fn error(&mut self, e: String) {
        self.errors += 1;
        if self.examples.len() < 3 {
            self.examples.push(clip(&e, 200))
        }
    }
    fn visit(&mut self, p: &Path, depth: usize, a: &Args, rules: &mut Rules) -> Result<()> {
        let m = p.symlink_metadata()?;
        if skip_link(p, &m)? {
            self.skipped += 1;
            return Ok(());
        }
        if m.is_dir() {
            let entries = fs::read_dir(p)?;
            let saved = rules.nested.len();
            if !a.no_ignore
                && let Some(local) = local_rules(p)?
            {
                rules.nested.push(local);
            }
            for entry in entries {
                let entry = match entry {
                    Ok(e) => e,
                    Err(e) => {
                        self.error(e.to_string());
                        continue;
                    }
                };
                let sub = entry.path();
                let is_dir = match entry.file_type() {
                    Ok(ft) => ft.is_dir(),
                    Err(e) => {
                        self.error(format!("{}: {e}", sub.display()));
                        continue;
                    }
                };
                if (is_dir && (depth >= a.depth || skip_directory(&entry.file_name(), a)))
                    || rules.ignored(&sub, is_dir)
                {
                    self.skipped += 1;
                    continue;
                }
                if let Err(e) = self.visit(&sub, depth + 1, a, rules) {
                    self.error(format!("{}: {e}", sub.display()))
                }
            }
            rules.nested.truncate(saved);
        } else if m.is_file() {
            let suffix = ext(p);
            if !a.ext.is_empty() && !a.ext.contains(&suffix) {
                return Ok(());
            }
            let name = p
                .strip_prefix(&a.path)
                .ok()
                .filter(|v| !v.as_os_str().is_empty())
                .unwrap_or(p)
                .to_string_lossy()
                .into_owned();
            self.items.push(Item {
                p: p.into(),
                name,
                size: m.len(),
                mtime: m.modified().ok(),
                ext: suffix,
            });
        }
        Ok(())
    }
}
fn dupes(items: &[Item], limit: usize, index: &mut Index) -> Value {
    let mut by_size = Map::<u64, Vec<&Item>>::new();
    for f in items {
        by_size.entry(f.size).or_default().push(f);
    }
    let mut groups = vec![];
    let mut redundant = 0u64;
    let mut hashed = 0;
    for (size, files) in by_size.into_iter().rev().filter(|(_, v)| v.len() > 1) {
        let mut map = Map::<String, Vec<&str>>::new();
        for f in files {
            let mut hash = Sha256::new();
            match File::open(&f.p).and_then(|mut file| io::copy(&mut file, &mut hash)) {
                Ok(n) if n == size => {
                    hashed += 1;
                    map.entry(format!("{:x}", hash.finalize()))
                        .or_default()
                        .push(&f.name)
                }
                _ => index.error(format!(
                    "Read failed or size changed / 读取失败或大小发生变化 {}",
                    f.name
                )),
            }
        }
        for (hash, names) in map.into_iter().filter(|(_, v)| v.len() > 1) {
            let extra = size * (names.len() - 1) as u64;
            redundant += extra;
            groups.push((extra,json!({"sha256":hash,"bytes_each":size,"copies":names.len(),"paths":&names[..names.len().min(limit.max(2))]})));
        }
    }
    let total = groups.len();
    groups.sort_by_key(|x| std::cmp::Reverse(x.0));
    json!({"groups":total,"hashed":hashed,"repeated_bytes":redundant,"items":groups.into_iter().take(limit).map(|x|x.1).collect::<Vec<_>>()})
}
fn grep(f: &Item, a: &Args, hits: &mut Vec<Value>) -> Result<()> {
    let mut reader = BufReader::new(File::open(&f.p)?);
    let mut line = String::new();
    let mut number = 0;
    while hits.len() < a.limit {
        line.clear();
        let n = reader.by_ref().take(524289).read_line(&mut line)?;
        if n == 0 {
            break;
        }
        if n > 524288 {
            return Err("Line exceeds 512 KiB / 单行过长".into());
        }
        number += 1;
        let lower = line.to_lowercase();
        if let Some(at) = lower.find(&a.key) {
            let start = lower[..at].chars().count().saturating_sub(60);
            let text: String = line.chars().skip(start).take(200).collect();
            hits.push(json!({"file":f.name,"line":number,"text":text.trim_end()}))
        }
    }
    Ok(())
}
fn summary(f: &Item) -> Value {
    json!({"file":f.name,"bytes":f.size})
}
pub fn run(a: &Args) -> Result<Value> {
    let mut idx = Index::default();
    idx.visit(&a.path, 0, a, &mut Rules::new(a)?)?;
    let mut files = std::mem::take(&mut idx.items);
    files.sort_by(|x, y| x.name.cmp(&y.name));
    let n = a.limit;
    let mut v = match a.cmd.as_str() {
        "scan" if a.inventory => {
            if !a.path.is_dir() {
                return Err("Inventory requires a directory / 清单模式需要目录".into());
            }
            json!({"items":files.iter().map(summary).collect::<Vec<_>>(),"bytes":files.iter().map(|f|f.size).sum::<u64>()})
        }
        "scan" => {
            let mut map = Map::<String, (usize, u64)>::new();
            for f in &files {
                let ent = map.entry(f.ext.clone()).or_default();
                ent.0 += 1;
                ent.1 += f.size;
            }
            let mut types: Vec<_> = map.into_iter().collect();
            types.sort_by_key(|x| std::cmp::Reverse(x.1.0));
            files.sort_by_key(|x| std::cmp::Reverse(x.size));
            json!({"bytes":files.iter().map(|f|f.size).sum::<u64>(),"types":types.len(),"by_ext":types.into_iter().take(n).map(|(ext,(count,bytes))|json!({"ext":ext,"count":count,"bytes":bytes})).collect::<Vec<_>>(),"largest":files.iter().take(n).map(summary).collect::<Vec<_>>()})
        }
        "find" => {
            let mut matches: Vec<_> = files
                .iter()
                .filter(|f| {
                    f.p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&a.key)
                })
                .collect();
            matches.sort_by_key(|f| std::cmp::Reverse(f.mtime));
            json!({"matches":matches.len(),"items":matches.into_iter().take(n).map(summary).collect::<Vec<_>>()})
        }
        "dupes" => dupes(&files, n, &mut idx),
        "grep" => {
            let mut hits = vec![];
            let mut searched = 0;
            for f in &files {
                if hits.len() >= n {
                    break;
                }
                if f.size > 16 * 1024 * 1024
                    || (a.ext.is_empty()
                        && a.path.is_dir()
                        && !matches!(
                            f.ext.as_str(),
                            "txt"
                                | "md"
                                | "rs"
                                | "ps1"
                                | "py"
                                | "js"
                                | "ts"
                                | "tsx"
                                | "jsx"
                                | "json"
                                | "xml"
                                | "csv"
                                | "log"
                                | "ini"
                                | "yaml"
                                | "yml"
                                | "toml"
                                | "html"
                                | "css"
                                | "c"
                                | "cpp"
                                | "h"
                                | "cs"
                                | "go"
                                | "java"
                                | "sql"
                                | "srt"
                                | "vtt"
                                | "lsp"
                                | "sh"
                        ))
                {
                    idx.skipped += 1;
                    continue;
                }
                searched += 1;
                if let Err(e) = grep(f, a, &mut hits) {
                    idx.error(format!("{}: {e}", f.name))
                }
            }
            json!({"searched":searched,"limit_reached":hits.len()==n,"hits":hits})
        }
        "images" => {
            let mut dims = Map::new();
            let mut rows = vec![];
            let mut paths = vec![];
            let mut count = 0;
            for f in &files {
                if !matches!(
                    f.ext.as_str(),
                    "png"
                        | "jpg"
                        | "jpeg"
                        | "gif"
                        | "webp"
                        | "bmp"
                        | "tif"
                        | "tiff"
                        | "ico"
                        | "avif"
                ) {
                    continue;
                }
                match imagesize::size(&f.p) {
                    Ok(d) => {
                        if paths.len() < n.min(9) {
                            paths.push(f.p.as_path())
                        }
                        count += 1;
                        *dims
                            .entry(format!("{}x{}", d.width, d.height))
                            .or_insert(0usize) += 1;
                        if rows.len() < n {
                            rows.push(
                                json!({"file":f.name,"w":d.width,"h":d.height,"bytes":f.size}),
                            );
                        }
                    }
                    Err(e) => idx.error(format!("{}: {e}", f.name)),
                }
            }
            let mut list: Vec<_> = dims.into_iter().collect();
            list.sort_by_key(|x| std::cmp::Reverse(x.1));
            let mut report = json!({"images":count,"distinct_sizes":list.len(),"sizes":list.into_iter().take(n).collect::<Vec<_>>(),"items":rows});
            if let Some(p) = &a.out {
                media::thumbnails(&paths, p, None)?;
                report["preview"] = json!({"output":p,"count":paths.len()})
            }
            report
        }
        "media" => {
            let mut rows = vec![];
            let mut found = 0;
            for f in &files {
                if a.path.is_dir()
                    && !matches!(
                        f.ext.as_str(),
                        "mp4"
                            | "webm"
                            | "mov"
                            | "mkv"
                            | "avi"
                            | "m4a"
                            | "mp3"
                            | "wav"
                            | "flac"
                            | "aac"
                            | "ogg"
                            | "m4v"
                            | "wmv"
                            | "opus"
                    )
                {
                    continue;
                }
                found += 1;
                if found > n {
                    continue;
                }
                match media::probe(&f.p) {
                    Ok(mut info) => {
                        info["file"] = json!(f.name);
                        rows.push(info)
                    }
                    Err(e) => idx.error(format!("{}: {e}", f.name)),
                }
            }
            json!({"candidates":found,"probed":found.min(n),"items":rows})
        }
        _ => unreachable!(),
    };
    v["files"] = json!(files.len());
    v["skipped"] = json!(idx.skipped);
    if idx.errors > 0 {
        v["errors"] = json!(idx.errors);
        v["examples"] = json!(idx.examples)
    }
    Ok(v)
}
