use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const FILE: &str = "whystack.lock";

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub shop: String,
    pub entry: String,
    pub commit: String,
    pub tree: String,
}

pub type Rows = BTreeMap<String, Row>;

impl Row {
    pub fn fields(&self) -> toml::Table {
        [("shop", &self.shop), ("entry", &self.entry), ("commit", &self.commit), ("tree", &self.tree)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), toml::Value::String(v.clone())))
            .collect()
    }

    pub fn from_fields(fields: &toml::Table) -> Result<Self, String> {
        let field = |key: &str| {
            fields
                .get(key)
                .and_then(toml::Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("{FILE} needs {key}"))
        };
        Ok(Self {
            shop: field("shop")?,
            entry: field("entry")?,
            commit: field("commit")?,
            tree: fields.get("tree").and_then(toml::Value::as_str).unwrap_or_default().into(),
        })
    }
}

pub fn read(stack: &Path) -> Result<Rows, String> {
    let file = stack.join(FILE);
    if file.is_symlink() {
        return Err(format!("{FILE} is a link"));
    }
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Rows::new()),
        Err(e) => return Err(format!("cannot read {FILE}: {e}")),
    };
    let rows: BTreeMap<String, toml::Table> = toml::from_str(&text).map_err(|e| format!("cannot read {FILE}: {e}"))?;
    rows.into_iter().map(|(key, table)| Ok((key, Row::from_fields(&table)?))).collect()
}

pub fn write(stack: &Path, rows: &Rows) -> Result<(), String> {
    let tables: BTreeMap<_, _> = rows.iter().map(|(k, v)| (k, v.fields())).collect();
    let text = whystack_base::toml_text::to_toml(&serde_json::json!(tables));
    crate::stack_files::save_text(&stack.join(FILE), FILE, &text)
}

pub fn put(stack: &Path, kind: &str, name: &str, row: Row) -> Result<(), String> {
    let mut rows = read(stack)?;
    rows.insert(format!("{kind}/{name}"), row);
    write(stack, &rows)
}

pub fn drop(stack: &Path, kind: &str, name: &str) -> Result<(), String> {
    let mut rows = read(stack)?;
    rows.remove(&format!("{kind}/{name}"));
    write(stack, &rows)
}
