//! The price of each model per token, from the public LiteLLM price list, as T3 Code uses it.
//! The page downloads the list at most once a day and keeps a slim copy. Nothing about you is sent.

use crate::mac::state_dir;
use crate::providers::{run_capped, save, seconds_now};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs;
use std::process::Command;
use std::time::Duration;

const PRICES_URL: &str =
    "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
const MAX_AGE: u64 = 24 * 60 * 60;
const MAX_BYTES: &str = "20000000";

/// Dollars per token for each kind of token.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    /// Cache writes that live for 1 hour. The 5-minute rate when the list has none.
    pub cache_write_1h: f64,
}

#[derive(Clone, Debug)]
struct SpeedRates {
    standard: Rates,
    fast: Option<Rates>,
}

/// A request whose prompt is above `threshold` tokens pays this rate for every token.
#[derive(Clone, Debug)]
struct Tier {
    threshold: u64,
    rates: SpeedRates,
}

#[derive(Clone, Debug)]
pub struct ModelRate {
    base: SpeedRates,
    /// Highest threshold first.
    tiers: Vec<Tier>,
}

impl ModelRate {
    /// The rates for one request, from its prompt size and its speed.
    pub fn at(&self, prompt: u64, fast: bool) -> Rates {
        let tier = self
            .tiers
            .iter()
            .find(|t| prompt > t.threshold)
            .map(|t| &t.rates);
        let pick = |s: &SpeedRates| if fast { s.fast } else { Some(s.standard) };
        tier.and_then(pick)
            .or_else(|| pick(&self.base))
            .or_else(|| tier.map(|t| t.standard))
            .unwrap_or(self.base.standard)
    }
}

pub type Table = HashMap<String, ModelRate>;

fn number(entry: &Value, key: &str) -> Option<f64> {
    entry[key].as_f64().filter(|n| n.is_finite())
}

/// A missing cache rate takes the same ratio to input as the standard rate, or else the input rate.
fn read_rates(
    entry: &Value,
    suffix: &str,
    standard: Option<&Rates>,
    output_fallback: Option<f64>,
) -> Option<Rates> {
    let input = number(entry, &format!("input_cost_per_token{suffix}"))?;
    let output = number(entry, &format!("output_cost_per_token{suffix}")).or(output_fallback)?;
    let cache = |name: &str, field: fn(&Rates) -> f64, fallback: f64| {
        number(entry, &format!("{name}{suffix}")).unwrap_or_else(|| match standard {
            Some(s) if s.input > 0.0 => field(s) / s.input * input,
            _ => fallback,
        })
    };
    let cache_write = cache("cache_creation_input_token_cost", |r| r.cache_write, input);
    Some(Rates {
        input,
        output,
        cache_read: cache("cache_read_input_token_cost", |r| r.cache_read, input),
        cache_write,
        cache_write_1h: cache(
            "cache_creation_input_token_cost_above_1hr",
            |r| r.cache_write_1h,
            cache_write,
        ),
    })
}

fn scale(r: Rates, by: f64) -> Rates {
    Rates {
        input: r.input * by,
        output: r.output * by,
        cache_read: r.cache_read * by,
        cache_write: r.cache_write * by,
        cache_write_1h: r.cache_write_1h * by,
    }
}

fn speed_rates(entry: &Value, standard: Rates, suffix: &str) -> SpeedRates {
    let multiple = entry["provider_specific_entry"]["fast"]
        .as_f64()
        .filter(|m| m.is_finite() && *m > 0.0);
    SpeedRates {
        standard,
        fast: match multiple {
            Some(m) => Some(scale(standard, m)),
            None => read_rates(entry, &format!("{suffix}_priority"), Some(&standard), None),
        },
    }
}

/// The thresholds in keys such as input_cost_per_token_above_200k_tokens.
fn tiers(entry: &Value, base: &Rates) -> Vec<Tier> {
    let mut thresholds: Vec<u64> = entry
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, _)| {
            let rest = key.strip_prefix("input_cost_per_token_above_")?;
            let (k, tail) = rest.split_once("k_tokens")?;
            matches!(tail, "" | "_priority").then(|| k.parse::<u64>().ok())?
        })
        .collect();
    thresholds.sort_unstable_by(|a, b| b.cmp(a));
    thresholds.dedup();
    thresholds
        .into_iter()
        .map(|k| {
            let suffix = format!("_above_{k}k_tokens");
            let standard =
                read_rates(entry, &suffix, Some(base), Some(base.output)).unwrap_or(*base);
            Tier {
                threshold: k * 1000,
                rates: speed_rates(entry, standard, &suffix),
            }
        })
        .collect()
}

/// The model makers' own APIs. Their price wins over a cloud or a reseller for a bare model name.
const FIRST_PARTY: [&str; 7] = [
    "anthropic",
    "deepseek",
    "gemini",
    "meta",
    "mistral",
    "openai",
    "xai",
];

/// Drops each model without an input or output rate, so the page never shows a cost too low.
pub fn parse(list: &Value) -> Table {
    let mut table: Table = HashMap::new();
    for (name, entry) in list.as_object().into_iter().flatten() {
        let Some(standard) = read_rates(entry, "", None, None) else {
            continue;
        };
        let key = name.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        let rate = ModelRate {
            base: speed_rates(entry, standard, ""),
            tiers: tiers(entry, &standard),
        };
        table.insert(key, rate);
    }
    // A bare name, such as gpt-5 for openai/gpt-5, points to the first-party price.
    let mut aliases: HashMap<String, (ModelRate, bool)> = HashMap::new();
    for (key, rate) in &table {
        let (alias, first) = match key.rsplit_once('/') {
            Some((maker, bare)) => (
                bare.to_string(),
                FIRST_PARTY.contains(&maker.split('/').next().unwrap_or("")),
            ),
            None => match key.strip_prefix("anthropic.") {
                Some(bare) => (bare.to_string(), false),
                None => continue,
            },
        };
        if alias.is_empty() || table.contains_key(&alias) {
            continue;
        }
        match aliases.get(&alias) {
            Some((_, held)) if *held || !first => {}
            _ => {
                aliases.insert(alias, (rate.clone(), first));
            }
        }
    }
    for (alias, (rate, _)) in aliases {
        table.insert(alias, rate);
    }
    table
}

/// Bare family names can mean any generation, so they stay without a price.
const NO_PRICE: [&str; 6] = [
    "<synthetic>",
    "synthetic",
    "opus",
    "sonnet",
    "haiku",
    "fable",
];

pub fn lookup<'a>(table: &'a Table, model: &str) -> Option<&'a ModelRate> {
    let key = model.trim().to_lowercase();
    // Claude's bracketed context variants, such as [1m], price at the base model.
    let key = key.split('[').next().unwrap_or("");
    let bare = key.rsplit('/').next().unwrap_or("");
    if bare.is_empty() || NO_PRICE.contains(&bare) {
        return None;
    }
    table.get(key).or_else(|| table.get(bare))
}

fn rates_json(r: &Rates) -> Value {
    json!([
        r.input,
        r.output,
        r.cache_read,
        r.cache_write,
        r.cache_write_1h
    ])
}

fn rates_of(v: &Value) -> Option<Rates> {
    let n = |i: usize| v[i].as_f64();
    Some(Rates {
        input: n(0)?,
        output: n(1)?,
        cache_read: n(2)?,
        cache_write: n(3)?,
        cache_write_1h: n(4)?,
    })
}

fn speed_json(s: &SpeedRates) -> Value {
    json!({ "s": rates_json(&s.standard), "f": s.fast.as_ref().map(rates_json) })
}

fn speed_of(v: &Value) -> Option<SpeedRates> {
    Some(SpeedRates {
        standard: rates_of(&v["s"])?,
        fast: rates_of(&v["f"]),
    })
}

/// The slim copy on disk: only the rates, not the whole list.
fn table_json(table: &Table) -> Value {
    let map: Map<String, Value> = table
        .iter()
        .map(|(model, rate)| {
            let tiers: Vec<Value> = rate
                .tiers
                .iter()
                .map(|t| json!({ "t": t.threshold, "r": speed_json(&t.rates) }))
                .collect();
            (
                model.clone(),
                json!({ "b": speed_json(&rate.base), "t": tiers }),
            )
        })
        .collect();
    Value::Object(map)
}

fn table_of(v: &Value) -> Table {
    v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(model, r)| {
            let tiers = r["t"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| {
                    Some(Tier {
                        threshold: t["t"].as_u64()?,
                        rates: speed_of(&t["r"])?,
                    })
                })
                .collect();
            Some((
                model.clone(),
                ModelRate {
                    base: speed_of(&r["b"])?,
                    tiers,
                },
            ))
        })
        .collect()
}

fn download() -> Result<Table, String> {
    let mut command = Command::new("curl");
    command.args([
        "-fsSL",
        "--proto",
        "=https",
        "--max-time",
        "30",
        "--max-filesize",
        MAX_BYTES,
        PRICES_URL,
    ]);
    let (ok, body) = run_capped(&mut command, Duration::from_secs(35))?;
    if !ok {
        return Err("cannot download the LiteLLM price list".to_string());
    }
    let list: Value = serde_json::from_str(&body)
        .map_err(|e| format!("cannot read the LiteLLM price list: {e}"))?;
    let table = parse(&list);
    if table.is_empty() {
        return Err("the LiteLLM price list has no prices".to_string());
    }
    Ok(table)
}

/// The prices, the time they were downloaded, and an error when the download failed.
/// A saved copy younger than a day is used as it is. `fresh` downloads the list again.
pub fn table(fresh: bool) -> (Table, Option<u64>, Option<String>) {
    let Ok(file) = state_dir().map(|d| d.join("prices.json")) else {
        return (
            Table::new(),
            None,
            Some("cannot find the state folder".into()),
        );
    };
    let saved: Option<Value> = fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let at = saved.as_ref().and_then(|s| s["fetchedAt"].as_u64());
    if let (Some(saved), Some(at)) = (&saved, at)
        && !fresh
        && seconds_now().saturating_sub(at) < MAX_AGE
    {
        return (table_of(&saved["models"]), Some(at), None);
    }
    match download() {
        Ok(table) => {
            let now = seconds_now();
            let _ = save(
                &file,
                &json!({ "fetchedAt": now, "source": PRICES_URL, "models": table_json(&table) })
                    .to_string(),
            );
            (table, Some(now), None)
        }
        Err(e) => match saved {
            Some(saved) => (table_of(&saved["models"]), at, Some(e)),
            None => (Table::new(), None, Some(e)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rates_tiers_and_aliases() {
        let list = json!({
            "claude-sonnet-4-5": {
                "input_cost_per_token": 3e-6, "output_cost_per_token": 15e-6,
                "cache_read_input_token_cost": 3e-7, "cache_creation_input_token_cost": 3.75e-6,
                "input_cost_per_token_above_200k_tokens": 6e-6,
                "output_cost_per_token_above_200k_tokens": 22.5e-6,
                "provider_specific_entry": { "fast": 2.0 }
            },
            "openai/gpt-5": { "input_cost_per_token": 1.25e-6, "output_cost_per_token": 1e-5 },
            "azure/gpt-5": { "input_cost_per_token": 9e-6, "output_cost_per_token": 9e-5 },
            "no-output": { "input_cost_per_token": 1e-6 }
        });
        let table = parse(&list);
        assert!(!table.contains_key("no-output"));
        let sonnet = lookup(&table, "claude-sonnet-4-5[1m]").expect("sonnet");
        assert_eq!(sonnet.at(1000, false).input, 3e-6);
        assert_eq!(sonnet.at(250_000, false).input, 6e-6);
        assert_eq!(sonnet.at(1000, true).input, 6e-6);
        // A missing tier cache rate keeps the base ratio to input.
        assert!((sonnet.at(250_000, false).cache_read - 6e-7).abs() < 1e-12);
        assert_eq!(
            lookup(&table, "gpt-5").expect("gpt-5").at(0, false).input,
            1.25e-6
        );
        assert!(lookup(&table, "opus").is_none());
        let again = table_of(&table_json(&table));
        assert_eq!(again["gpt-5"].at(0, false), table["gpt-5"].at(0, false));
    }
}
