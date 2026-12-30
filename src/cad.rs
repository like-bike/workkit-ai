use super::*;
use std::collections::BTreeMap as Map;

#[derive(Default)]
struct Stats {
    layers: Map<String, usize>,
    types: Map<String, usize>,
    lines: f64,
    zero: usize,
    bad: usize,
    radii: Vec<f64>,
    bounds: Option<[f64; 4]>,
}
impl Stats {
    fn point(&mut self, x: f64, y: f64) {
        let b = self.bounds.get_or_insert([x, y, x, y]);
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x);
        b[3] = b[3].max(y);
    }
    fn add(&mut self, kind: &str, layer: String, n: &Map<i32, f64>, limit: usize) {
        if kind.is_empty() {
            return;
        }
        *self.types.entry(kind.to_owned()).or_default() += 1;
        *self.layers.entry(layer).or_default() += 1;
        if kind == "LINE" {
            if let (Some(&x), Some(&y), Some(&u), Some(&v)) =
                (n.get(&10), n.get(&20), n.get(&11), n.get(&21))
            {
                self.point(x, y);
                self.point(u, v);
                let d = (x - u).hypot(y - v);
                if d == 0. {
                    self.zero += 1
                }
                self.lines += d;
            } else {
                self.bad += 1
            }
        } else if kind == "CIRCLE" {
            if let (Some(&x), Some(&y), Some(&r)) = (n.get(&10), n.get(&20), n.get(&40))
                && r > 0.
            {
                self.point(x - r, y - r);
                self.point(x + r, y + r);
                // Preserve the old sorted, distinct sample without retaining every circle.
                if let Err(i) = self.radii.binary_search_by(|x| x.total_cmp(&r))
                    && i < limit
                {
                    if self.radii.len() == limit {
                        self.radii.pop();
                    }
                    self.radii.insert(i, r);
                }
            } else {
                self.bad += 1
            }
        }
    }
}
fn top(m: Map<String, usize>, n: usize) -> Value {
    let mut rows: Vec<_> = m.into_iter().collect();
    rows.sort_by_key(|p| std::cmp::Reverse(p.1));
    rows.truncate(n);
    json!(rows)
}

enum Section {
    Outside,
    Name,
    Other,
    Entities,
}

const SIZE_ERROR: &str = "DXF exceeds --max-bytes / DXF 文件超过大小限制";

fn read_row(input: &mut impl BufRead, buf: &mut Vec<u8>, budget: &mut u64) -> Result<bool> {
    const MAX_LINE: u64 = 512 * 1024;
    buf.clear();
    let len = input
        .take(MAX_LINE.min(*budget) + 1)
        .read_until(b'\n', buf)? as u64;
    if len > MAX_LINE {
        return Err("DXF line exceeds 512 KiB / DXF 单行超过 512 KiB".into());
    }
    *budget = budget.checked_sub(len).ok_or(SIZE_ERROR)?;
    Ok(len != 0)
}

pub fn inspect(a: &Args) -> Result<Value> {
    let f = File::open(&a.path)?;
    match ext(&a.path).as_str() {
        "dwg" => {
            let mut header = [0; 6];
            (&f).read_exact(&mut header)?;
            if !header.starts_with(b"AC") || !header[2..].iter().all(u8::is_ascii_digit) {
                return Err("Unrecognized DWG signature / 未识别的 DWG 签名".into());
            }
            return Ok(
                json!({"format":"DWG","scope":"header_only","signature":std::str::from_utf8(&header)?,"bytes":f.metadata()?.len()}),
            );
        }
        "dxf" => (),
        _ => return Err("Expected ASCII DXF or DWG / 需要 ASCII DXF 或 DWG 文件".into()),
    }
    let mut budget = a.max_bytes;
    if f.metadata()?.len() > budget {
        return Err(SIZE_ERROR.into());
    }
    let mut s = Stats::default();
    let mut section = Section::Outside;
    let mut found = false;
    let mut kind = String::new();
    let mut layer = String::from("0");
    let mut nums = Map::new();
    let mut rows = BufReader::new(f);
    let mut line = Vec::new();
    while read_row(&mut rows, &mut line, &mut budget)? {
        let k = std::str::from_utf8(&line)?
            .trim_start_matches('\u{feff}')
            .trim()
            .parse::<i32>()
            .map_err(|_| "Invalid text DXF group code / 需要文本 DXF，组码无效")?;
        if !read_row(&mut rows, &mut line, &mut budget)? {
            return Err("Missing DXF group value / DXF 缺少组值".into());
        }
        let raw = String::from_utf8_lossy(&line);
        let v = raw.trim();
        match section {
            Section::Outside => {
                match (k, v) {
                    (0, "SECTION") => section = Section::Name,
                    (0, "EOF") => break,
                    (999, _) => (),
                    _ => return Err("Expected DXF SECTION / 缺少 DXF SECTION".into()),
                }
                continue;
            }
            Section::Name => {
                if k != 2 || v.is_empty() {
                    return Err("Expected DXF section name / DXF 段名无效".into());
                }
                if v == "ENTITIES" {
                    if found {
                        return Err("Duplicate ENTITIES section / 重复的 ENTITIES 段".into());
                    }
                    found = true;
                    section = Section::Entities;
                } else {
                    section = Section::Other;
                }
                continue;
            }
            _ if k == 0 && matches!(v, "SECTION" | "EOF") => {
                return Err("Missing DXF ENDSEC / DXF 段缺少 ENDSEC".into());
            }
            Section::Other => {
                if k == 0 && v == "ENDSEC" {
                    section = Section::Outside;
                }
                continue;
            }
            Section::Entities => (),
        }
        match k {
            0 => {
                s.add(&kind, std::mem::take(&mut layer), &nums, a.limit);
                if v == "ENDSEC" {
                    section = Section::Outside;
                    continue;
                }
                layer = String::from("0");
                kind = clip(v, 64);
                nums.clear();
            }
            8 => layer = clip(v, 100),
            10 | 11 | 20 | 21 | 40 => {
                if let Ok(d) = v.parse::<f64>()
                    && d.is_finite()
                {
                    nums.insert(k, d);
                }
            }
            _ => (),
        }
    }
    if !found || !matches!(section, Section::Outside) {
        return Err(
            "Missing or incomplete DXF ENTITIES section / 没有完整的 DXF ENTITIES 段".into(),
        );
    }
    Ok(
        json!({"format":"DXF","scope":"ENTITIES; geometry = LINE/CIRCLE XY only, drawing units","entities":s.types.values().sum::<usize>(),"layer_count":s.layers.len(),"top_layers":top(s.layers,a.limit),"top_types":top(s.types,a.limit),"line_length_xy":s.lines,"zero_xy_lines":s.zero,"invalid_line_circle":s.bad,"line_circle_bounds_xy":s.bounds,"sample_radii":s.radii}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_storage_is_bounded_while_streaming() {
        let mut stats = Stats::default();
        let mut fields = Map::from([(10, 0.0), (20, 0.0)]);
        for i in (1..=1000).rev() {
            fields.insert(40, f64::from(i));
            stats.add("CIRCLE", "0".into(), &fields, 2);
            assert!(stats.radii.len() <= 2);
        }
        assert_eq!(stats.radii, [1.0, 2.0]);
    }
}
