use super::*;

pub fn summarize(a: &Args) -> Result<Value> {
    const MAX: u64 = 64 * 1024 * 1024;
    let file = File::open(&a.path)?;
    if file.metadata()?.len() > MAX {
        return Err("Log exceeds 64 MiB / 日志超过 64 MiB".into());
    }
    let mut input = BufReader::new(file.take(MAX + 1));
    let mut line = String::new();
    let mut bytes = 0;
    let mut data = Vec::new();
    let mut skipped = 0;
    loop {
        line.clear();
        let n = input.by_ref().take(524289).read_line(&mut line)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if n > 524288 || bytes > MAX {
            return Err("Log or line too long / 日志或单行超过读取上限".into());
        }
        if !a.filters.iter().all(|s| line.contains(s)) {
            continue;
        }
        let value = line
            .split_whitespace()
            .filter_map(|s| s.split_once('='))
            .find(|(k, _)| *k == a.key)
            .and_then(|(_, v)| v.parse::<f64>().ok())
            .filter(|v| v.is_finite());
        if let Some(x) = value {
            data.push(x);
        } else {
            skipped += 1;
        }
    }
    let n = data.len();
    let tail = data[n.saturating_sub(a.limit)..].to_vec();
    data.sort_unstable_by(f64::total_cmp);
    let median = if n == 0 {
        None
    } else {
        Some(data[(n - 1) / 2].midpoint(data[n / 2]))
    };
    let p90 = (n > 0).then(|| data[(9 * n).div_ceil(10) - 1]);
    Ok(json!({"count":n,"skipped":skipped,"median":median,"p90":p90,"max":data.last(),"tail":tail}))
}

pub fn trials(a: &Args) -> Result<Value> {
    use std::collections::BTreeMap;
    const MAX: u64 = 8 * 1024 * 1024;
    let mut buf = Vec::new();
    File::open(&a.path)?.take(MAX + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX {
        return Err("Trials file exceeds 8 MiB / 复测文件超过 8 MiB".into());
    }
    let v: Value = serde_json::from_slice(buf.strip_prefix(&[239, 187, 191]).unwrap_or(&buf))?;
    let n = v["trials"]
        .as_u64()
        .filter(|x| (2..=100).contains(x))
        .ok_or("Expected 2 to 100 trials / trials 应为 2..100")? as usize;
    let cases = v["cases"]
        .as_array()
        .filter(|x| (1..=1000).contains(&x.len()))
        .ok_or("Expected 1 to 1000 cases / 需要 1..1000 个用例")?;
    let rows = v["results"]
        .as_array()
        .ok_or("Missing results / 缺少 results")?;
    if rows.len() != cases.len() * n {
        return Err("Unexpected trial count / 复测记录数量不匹配".into());
    }
    let mut counts = BTreeMap::new();
    for id in cases {
        let id = id
            .as_str()
            .filter(|s| !s.is_empty() && s.trim() == *s && s.len() <= 160)
            .ok_or("Invalid case name / 用例名无效")?;
        if counts.insert(id, (0u128, 0usize, 0usize)).is_some() {
            return Err("Duplicate case / 用例名重复".into());
        }
    }
    let mut regressions = 0;
    for row in rows {
        let r = row.as_array().filter(|x| x.len() == 4).ok_or(
            "Expected case, round, baseline and candidate / 每行需要用例、轮次、原版通过、候选通过",
        )?;
        let (seen, b, c) = counts
            .get_mut(r[0].as_str().ok_or("Missing case name / 缺少用例名")?)
            .ok_or("Unknown case / 未知用例")?;
        let round = r[1]
            .as_u64()
            .filter(|&x| x > 0 && x <= n as u64)
            .ok_or("Invalid round / 无效轮次")?;
        let mask = 1u128 << (round - 1);
        if *seen & mask != 0 {
            return Err("Duplicate trial / 复测记录重复".into());
        }
        *seen |= mask;
        let old = r[2]
            .as_bool()
            .ok_or("Expected boolean baseline / 原版结果必须为布尔值")?;
        let new = r[3]
            .as_bool()
            .ok_or("Expected boolean candidate / 候选结果必须为布尔值")?;
        *b += usize::from(old);
        *c += usize::from(new);
        regressions += usize::from(old && !new);
    }
    let mut improved = Vec::new();
    let mut failed = Vec::new();
    let (mut baseline, mut candidate) = (0, 0);
    for (id, (_, b, c)) in counts {
        baseline += b;
        candidate += c;
        if c < n {
            failed.push(id);
        } else if b == 0 {
            improved.push(id);
        }
    }
    Ok(
        json!({"ok":failed.is_empty() && !improved.is_empty(),"pairs":rows.len(),"baseline_pass":baseline,"candidate_pass":candidate,"regressions":regressions,"improved":improved.len(),"failed":failed.len(),"improved_examples":improved.iter().take(a.limit).collect::<Vec<_>>(),"failed_examples":failed.iter().take(a.limit).collect::<Vec<_>>() }),
    )
}
