//! The benchmark's rows, as in the js-framework-benchmark.

use nx_value::NxValue;
use std::collections::BTreeMap;

const ADJECTIVES: &[&str] = &[
    "pretty",
    "large",
    "big",
    "small",
    "tall",
    "short",
    "long",
    "handsome",
    "plain",
    "quaint",
    "clean",
    "elegant",
    "easy",
    "angry",
    "crazy",
    "helpful",
    "mushy",
    "odd",
    "unsightly",
    "adorable",
    "important",
    "inexpensive",
    "cheap",
    "expensive",
    "fancy",
];
const COLOURS: &[&str] = &[
    "red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black",
    "orange",
];
const NOUNS: &[&str] = &[
    "table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger",
    "pizza", "mouse", "keyboard",
];

#[derive(Clone)]
pub struct Row {
    pub id: i64,
    pub label: String,
    /// Bumped whenever the row's label changes, so a core can tell what to patch.
    pub version: u32,
}

#[derive(Default)]
pub struct Rows {
    pub rows: Vec<Row>,
    pub next_id: i64,
    pub selected: i64,
    seed: u32,
    /// Bumped whenever rows are added, removed or reordered.
    pub structure: u32,
}

impl Rows {
    fn random(&mut self, max: usize) -> usize {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((self.seed >> 16) as usize) % max
    }

    fn make(&mut self, count: usize) -> Vec<Row> {
        (0..count)
            .map(|_| {
                self.next_id += 1;
                let label = format!(
                    "{} {} {}",
                    ADJECTIVES[self.random(ADJECTIVES.len())],
                    COLOURS[self.random(COLOURS.len())],
                    NOUNS[self.random(NOUNS.len())]
                );
                Row {
                    id: self.next_id,
                    label,
                    version: 0,
                }
            })
            .collect()
    }

    pub fn create(&mut self, count: usize) {
        self.rows = self.make(count);
        self.structure += 1;
    }

    pub fn append(&mut self, count: usize) {
        let more = self.make(count);
        self.rows.extend(more);
        self.structure += 1;
    }

    pub fn update_every_10th(&mut self) {
        for row in self.rows.iter_mut().step_by(10) {
            row.label.push_str(" !!!");
            row.version += 1;
        }
    }

    pub fn select(&mut self, index: usize) {
        if let Some(row) = self.rows.get(index) {
            self.selected = row.id;
        }
    }

    pub fn swap(&mut self) {
        if self.rows.len() > 998 {
            self.rows.swap(1, 998);
            self.structure += 1;
        }
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.structure += 1;
    }

    pub fn to_value(&self) -> NxValue {
        NxValue::Array(
            self.rows
                .iter()
                .map(|row| {
                    let mut properties = BTreeMap::new();
                    properties.insert("id".to_string(), NxValue::Int(row.id));
                    properties.insert("label".to_string(), NxValue::String(row.label.clone()));
                    NxValue::Record {
                        type_name: Some("RowData".to_string()),
                        properties,
                    }
                })
                .collect(),
        )
    }
}
