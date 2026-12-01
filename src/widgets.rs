use askama::Template;
use serde::{Deserialize, Serialize};
use std::fmt::Display;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectOption<T> {
    pub value: T,
    pub label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cardinality {
    Single,
    Multi,
}

impl Cardinality {
    pub fn key(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Multi => "multi",
        }
    }

    pub fn input_type(self) -> &'static str {
        match self {
            Self::Single => "radio",
            Self::Multi => "checkbox",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u64,
    pub page_size: u64,
    pub total_items: u64,
    pub total_pages: u64,
    #[serde(skip)]
    pub query: String,
}

impl<T> Page<T> {
    pub fn page_url(&self, page: u64) -> String {
        if self.query.is_empty() {
            format!("?page={page}")
        } else {
            format!("?{}&page={}", self.query, page)
        }
    }
}

#[derive(Debug, Clone, Serialize, Template)]
#[template(path = "partial/editable_input.html.j2")]
pub struct Editable<T: Display + Serialize> {
    pub name: &'static str,
    pub input_kind: &'static str,
    pub value_kind: &'static str,
    pub value: T,
    pub initial_json: String,
}

impl<T: Display + Serialize> Editable<T> {
    pub fn new(
        name: &'static str,
        input_kind: &'static str,
        value_kind: &'static str,
        value: T,
    ) -> Self {
        let initial_json = serde_json::to_string(&value).unwrap_or_else(|_| "null".to_owned());
        Self {
            name,
            input_kind,
            value_kind,
            value,
            initial_json,
        }
    }
}

#[derive(Debug, Clone, Serialize, Template)]
#[template(path = "partial/relation_picker.html.j2")]
pub struct RelationPicker<T: Display + PartialEq + Serialize, const MULTI: bool = false> {
    pub field_name: &'static str,
    pub field_key: &'static str,
    pub cardinality: &'static str,
    pub input_type: &'static str,
    pub value_kind: &'static str,
    pub lookup_base_url: String,
    pub query: String,
    pub page: u64,
    pub page_count: u64,
    pub total_count: u64,
    pub page_size: u64,
    pub selected_ids: Vec<T>,
    pub initial_json: String,
    pub selected_json: String,
    pub items: Vec<SelectOption<T>>,
}

impl<T: Display + PartialEq + Serialize, const MULTI: bool> RelationPicker<T, MULTI> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        field_name: &'static str,
        field_key: &'static str,
        value_kind: &'static str,
        lookup_base_url: String,
        query: String,
        page: u64,
        page_size: u64,
        total_count: u64,
        selected_ids: Vec<T>,
        items: Vec<SelectOption<T>>,
    ) -> Self {
        let page_size = page_size.max(1);
        let page_count = if total_count == 0 {
            1
        } else {
            total_count.div_ceil(page_size)
        };
        let cardinality = if MULTI {
            Cardinality::Multi
        } else {
            Cardinality::Single
        };
        let initial_json = match cardinality {
            Cardinality::Single => selected_ids
                .first()
                .and_then(|id| serde_json::to_string(id).ok())
                .unwrap_or_else(|| "null".to_owned()),
            Cardinality::Multi => {
                serde_json::to_string(&selected_ids).unwrap_or_else(|_| "[]".to_owned())
            }
        };
        let selected_json =
            serde_json::to_string(&selected_ids).unwrap_or_else(|_| "[]".to_owned());
        Self {
            field_name,
            field_key,
            cardinality: cardinality.key(),
            input_type: cardinality.input_type(),
            value_kind,
            lookup_base_url,
            query,
            page: page.max(1),
            page_count,
            total_count,
            page_size,
            selected_ids,
            initial_json,
            selected_json,
            items,
        }
    }
}
