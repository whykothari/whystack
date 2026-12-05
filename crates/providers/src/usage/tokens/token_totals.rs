use super::*;

pub fn load_seen() -> Seen {
    let Some(saved) = seen_file()
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v["version"] == READ_VERSION)
    else {
        return HashMap::new();
    };
    saved["files"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(path, e)| {
            let recs = e["recs"].as_array()?.iter().filter_map(rec_of).collect();
            let entry = Entry {
                size: e["size"].as_u64()?,
                time: e["time"].as_u64()?,
                offset: e["offset"].as_u64()?,
                recs,
            };
            Some((PathBuf::from(path), entry))
        })
        .collect()
}

pub fn store_seen(seen: &Seen) -> Result<(), String> {
    let files: Map<String, Value> = seen
        .iter()
        .map(|(path, e)| {
            let recs: Vec<Value> = e.recs.iter().map(rec_json).collect();
            let value = json!({ "size": e.size, "time": e.time, "offset": e.offset, "recs": recs });
            (path.to_string_lossy().into_owned(), value)
        })
        .collect();
    save(
        &seen_file()?,
        &json!({ "version": READ_VERSION, "files": files }).to_string(),
    )
}

pub fn plan(seen: &Seen, (path, source, size, time): &LogFile) -> Option<(u64, Vec<Rec>)> {
    let kind = SOURCES[*source].2;
    match seen.get(path) {
        Some(e) if e.size == *size && e.time == *time => None,
        Some(e) if kind == Kind::Claude && *size >= e.size && e.offset <= *size => {
            Some((e.offset, e.recs.clone()))
        }
        _ => Some((0, Vec::new())),
    }
}

pub fn read_all(files: &[LogFile]) -> Vec<(usize, Vec<Rec>)> {
    let mut lock = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let seen = lock.get_or_insert_with(load_seen);
    let todo: Vec<(usize, u64, Vec<Rec>)> = files
        .iter()
        .enumerate()
        .filter_map(|(i, f)| plan(seen, f).map(|(from, before)| (i, from, before)))
        .collect();
    let workers = thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = todo.len().div_ceil(workers).max(1);
    let read: Vec<(usize, Entry)> = thread::scope(|scope| {
        let handles: Vec<_> = todo
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter_map(|(i, from, before)| {
                            let (path, source, size, time) = &files[*i];
                            let (offset, text) = read_lines(path, *from)?;
                            let mut recs = before.clone();
                            recs.extend(match SOURCES[*source].2 {
                                Kind::Claude => read_claude(&text),
                                Kind::Codex => read_codex(&text),
                            });
                            Some((
                                *i,
                                Entry {
                                    size: *size,
                                    time: *time,
                                    offset,
                                    recs,
                                },
                            ))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let changed = !read.is_empty() || seen.len() != files.len();
    for (i, entry) in read {
        seen.insert(files[i].0.clone(), entry);
    }
    seen.retain(|path, _| files.iter().any(|f| &f.0 == path));
    if changed {
        let _ = store_seen(seen);
    }
    files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            (
                i,
                seen.get(&f.0).map(|e| e.recs.clone()).unwrap_or_default(),
            )
        })
        .collect()
}

#[derive(Default)]
pub struct Row {
    pub tokens: [u64; 6],
    pub cost: Option<[Option<f64>; 4]>,
    pub savings: Option<f64>,
}

pub fn add_rec(row: &mut Row, rec: &Rec, table: &Table) {
    for (sum, n) in row.tokens.iter_mut().zip(rec.tokens) {
        *sum += n;
    }
    let Some(rate) = model_prices::lookup(table, &rec.model) else {
        row.cost = None;
        return;
    };
    let t = rec.tokens.map(|n| n as f64);
    let r = rate.at(
        rec.tokens[UNCACHED] + rec.tokens[CACHED] + rec.tokens[WRITE],
        rec.fast,
    );
    let part = |n: f64, rate: Option<f64>| {
        if n > 0.0 {
            rate.map(|r| n * r)
        } else {
            Some(0.0)
        }
    };
    let write = part(t[WRITE] - t[WRITE_1H], r.cache_write)
        .zip(part(t[WRITE_1H], r.cache_write_1h))
        .map(|(a, b)| a + b);
    let cost = [
        Some(t[UNCACHED] * r.input),
        part(t[CACHED], r.cache_read),
        write,
        Some(t[OUTPUT] * r.output),
    ];
    if row.cost.is_none() {
        row.cost = Some([Some(0.0); 4]);
        row.savings = Some(0.0);
    }
    for (s, c) in row.cost.iter_mut().flatten().zip(cost) {
        *s = s.zip(c).map(|(a, b)| a + b);
    }
    let saved = part(t[CACHED], r.cache_read.map(|c| r.input - c));
    row.savings = row.savings.zip(saved).map(|(a, b)| a + b);
}

pub fn once<'a>(read: impl Iterator<Item = (usize, &'a str, Vec<Rec>)>) -> Vec<(Rec, usize)> {
    let mut keyed: HashMap<(&str, String), (Rec, usize)> = HashMap::new();
    let mut plain: Vec<(Rec, usize)> = Vec::new();
    for (i, provider, recs) in read {
        for rec in recs {
            match rec.key.clone() {
                Some(key) => {
                    let held = keyed.entry((provider, key)).or_insert((rec.clone(), i));
                    if size(&rec) > size(&held.0) {
                        *held = (rec, i);
                    }
                }
                None => plain.push((rec, i)),
            }
        }
    }
    keyed.into_values().chain(plain).collect()
}

pub fn size(rec: &Rec) -> u64 {
    rec.tokens[UNCACHED] + rec.tokens[CACHED] + rec.tokens[WRITE] + rec.tokens[OUTPUT]
}

pub fn round(n: f64) -> f64 {
    (n * 1e6).round() / 1e6
}

pub fn count_tokens(fresh_prices: bool) -> Result<Value, String> {
    let home = home().ok_or("cannot find your home folder")?;
    let since = SystemTime::now() - Duration::from_secs(DAYS * 24 * 60 * 60);
    let mut files: Vec<LogFile> = Vec::new();
    for (i, (id, dir, _)) in SOURCES.iter().enumerate() {
        if !crate::agents::connected_agents::usable(id) {
            continue;
        }
        logs(&home.join(dir), since, i, &mut files);
    }
    let first_hour = nanos(since) / 3_600_000_000_000;
    let read = read_all(&files);
    let (table, prices_at, price_error) = model_prices::table(fresh_prices);

    let recs = read.into_iter().map(|(i, recs)| {
        let recs = recs.into_iter().filter(|r| r.hour >= first_hour).collect();
        (i, SOURCES[files[i].1].0, recs)
    });
    let mut rows: BTreeMap<(u64, &str, String, bool), Row> = BTreeMap::new();
    let mut sessions: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
    for (rec, i) in once(recs) {
        let provider = SOURCES[files[i].1].0;
        let row = rows
            .entry((rec.hour, provider, rec.model.clone(), rec.fast))
            .or_default();
        add_rec(row, &rec, &table);
        let name = files[i]
            .0
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        if !name.is_some_and(|n| n.starts_with("agent-")) {
            sessions.entry(i).or_default().push(rec.hour);
        }
    }
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|((hour, provider, model, fast), r)| {
            let t = r.tokens;
            json!([
                hour * 3600,
                provider,
                model,
                fast,
                t[UNCACHED],
                t[CACHED],
                t[WRITE],
                t[OUTPUT],
                t[REASONING],
                r.cost.map(|c| c.map(|n| n.map(round))),
                r.savings.map(round),
            ])
        })
        .collect();
    let sessions: Vec<Value> = sessions
        .into_iter()
        .map(|(i, mut hours)| {
            hours.sort_unstable();
            hours.dedup();
            let seconds: Vec<u64> = hours.iter().map(|h| h * 3600).collect();
            json!([SOURCES[files[i].1].0, seconds])
        })
        .collect();
    Ok(json!({
        "days": DAYS,
        "columns": ["hour", "provider", "model", "fast", "uncached", "cached", "cacheWrite",
                    "output", "reasoning", "cost", "savings"],
        "costColumns": ["uncached", "cached", "cacheWrite", "output"],
        "rows": rows,
        "sessions": sessions,
        "pricesAt": prices_at,
        "priceError": price_error,
        "priceSource": "LiteLLM",
    }))
}

pub fn result_file() -> Result<PathBuf, String> {
    Ok(state_dir()?.join("tokens.json"))
}

pub fn tokens_json(fresh: bool) -> Result<String, String> {
    let file = result_file()?;
    if !fresh
        && let Some(mut saved) = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        saved["cached"] = json!(true);
        return Ok(saved.to_string());
    }
    let mut result = count_tokens(false)?;
    result["readAt"] = json!(seconds_now());
    if let Err(e) = save(&file, &result.to_string()) {
        result["saveError"] = json!(e);
    }
    result["cached"] = json!(false);
    Ok(result.to_string())
}
