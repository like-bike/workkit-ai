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
    fn add(&mut self, kind: &str, layer: String, n: &Map<i32, f64>) {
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
                self.radii.push(r)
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
    let mut s = Stats::default();
    let mut section = false;
    let mut found = false;
    let mut done = false;
    let mut kind = String::new();
    let mut layer = String::from("0");
    let mut nums = Map::new();
    let mut rows = BufReader::new(f).split(b'\n');
    while let Some(line) = rows.next() {
        let line = line?;
        let k = std::str::from_utf8(&line)?
            .trim_start_matches('\u{feff}')
            .trim()
            .parse::<i32>()
            .map_err(|_| "Invalid text DXF group code / 需要文本 DXF，组码无效")?;
        let bytes = rows
            .next()
            .ok_or("Missing DXF group value / DXF 缺少组值")??;
        let raw = String::from_utf8_lossy(&bytes);
        let v = raw.trim();
        if !section {
            if k == 2 && v == "ENTITIES" {
                section = true;
                found = true
            }
            continue;
        }
        match k {
            0 => {
                s.add(&kind, layer, &nums);
                if v == "ENDSEC" {
                    done = true;
                    break;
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
    if !found || !done {
        return Err(
            "Missing or incomplete DXF ENTITIES section / 没有完整的 DXF ENTITIES 段".into(),
        );
    }
    s.radii.sort_by(f64::total_cmp);
    s.radii.dedup();
    s.radii.truncate(a.limit);
    Ok(
        json!({"format":"DXF","scope":"ENTITIES; geometry = LINE/CIRCLE XY only, drawing units","entities":s.types.values().sum::<usize>(),"layer_count":s.layers.len(),"top_layers":top(s.layers,a.limit),"top_types":top(s.types,a.limit),"line_length_xy":s.lines,"zero_xy_lines":s.zero,"invalid_line_circle":s.bad,"line_circle_bounds_xy":s.bounds,"sample_radii":s.radii}),
    )
}
