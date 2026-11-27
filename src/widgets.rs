use askama::Template;
use serde::{Deserialize, Serialize};
use std::fmt::Display;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectOption<T> {
    pub value: T,
    pub label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationBadge<T> {
    pub id: T,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub page: u64,
    pub page_size: u64,
    pub total_items: u64,
    pub total_pages: u64,
    /// Serialized filters, excluding pagination, used to keep the query string
    /// when building pagination links. Not part of the JSON payload.
    #[serde(skip)]
    pub query: String,
}

impl<T> Page<T> {
    /// URL query string for `page`, preserving the active filters.
    pub fn page_url(&self, page: u64) -> String {
        if self.query.is_empty() {
            format!("?page={page}")
        } else {
            format!("?{}&page={page}", self.query)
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
#[template(path = "partial/select_combo.html.j2")]
pub struct ComboSelect<T: Display + PartialEq + Serialize> {
    pub fk_name: &'static str,
    pub value_kind: &'static str,
    pub current: T,
    pub initial_json: String,
    pub options: Vec<SelectOption<T>>,
}

impl<T: Display + PartialEq + Serialize> ComboSelect<T> {
    pub fn new(
        fk_name: &'static str,
        value_kind: &'static str,
        current: T,
        options: Vec<SelectOption<T>>,
    ) -> Self {
        let initial_json = serde_json::to_string(&current).unwrap_or_else(|_| "null".to_owned());
        Self {
            fk_name,
            value_kind,
            current,
            initial_json,
            options,
        }
    }
}

#[derive(Debug, Clone, Serialize, Template)]
#[template(path = "partial/paginated_select.html.j2")]
pub struct MultiPaginatedSelect<T: Display + PartialEq + Serialize> {
    pub field_name: &'static str,
    pub field_key: &'static str,
    pub value_kind: &'static str,
    pub lookup_base_url: String,
    pub page: u64,
    pub page_count: u64,
    pub total_count: u64,
    pub page_size: u64,
    pub selected_ids: Vec<T>,
    pub initial_json: String,
    pub items: Vec<SelectOption<T>>,
}

impl<T: Display + PartialEq + Serialize> MultiPaginatedSelect<T> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        field_name: &'static str,
        field_key: &'static str,
        value_kind: &'static str,
        lookup_base_url: String,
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
        let initial_json = serde_json::to_string(&selected_ids).unwrap_or_else(|_| "[]".to_owned());
        Self {
            field_name,
            field_key,
            value_kind,
            lookup_base_url,
            page: page.max(1),
            page_count,
            total_count,
            page_size,
            selected_ids,
            initial_json,
            items,
        }
    }
}
