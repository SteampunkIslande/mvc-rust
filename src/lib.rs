extern crate self as mvc;

pub mod error;
pub mod patch;
pub mod routing;
pub mod traits;
pub mod widgets;

pub use askama;
pub use async_trait::async_trait;
pub use inventory;
pub use mvc_macros::{mvc, MvcCreateDto, MvcEditor, MvcListView, MvcView};
pub use rocket;
pub use sea_orm;
pub use serde;
pub use serde_json;

pub use error::{set_html_error_renderer, ApiError, HtmlError, HtmlErrorRenderer};
pub use patch::{IntoActiveValue, MvcDtoCheck, Patch, ValidationErrors};
pub use routing::{mount_all, RouteBundle};
pub use traits::{
    filter_from_query, filter_to_query, EmptyFilter, MvcAccess, MvcAction, MvcContextValue,
    MvcCreate, MvcCreatePage, MvcCustomPage, MvcEditor, MvcEntity, MvcFieldMeta, MvcFilter,
    MvcListView, MvcPatch, MvcQuery, MvcViewDetail, MvcViewList,
};
pub use widgets::{Cardinality, Editable, Page, RelationPicker, SelectOption};

pub const CLIENT_SCRIPT: &str = r#"
<script>
function mvcPickerState(container) {
  try {
    const values = JSON.parse(container.dataset.mvcSelected || container.dataset.mvcInitial || "[]");
    return new Set(values.map(String));
  } catch (_) {
    return new Set();
  }
}

function mvcSyncPicker(container) {
  const values = mvcPickerState(container);
  const inputs = container.querySelectorAll("input[type=radio], input[type=checkbox]");
  if (container.dataset.mvcType === "single") {
    const selected = Array.from(inputs).filter((input) => input.checked);
    container.dataset.mvcSelected = JSON.stringify(selected.map((input) => String(input.value)));
    return;
  }
  inputs.forEach((input) => {
    if (input.checked) {
      values.add(String(input.value));
    } else {
      values.delete(String(input.value));
    }
  });
  container.dataset.mvcSelected = JSON.stringify(Array.from(values).sort());
}

function mvcSameValue(value, initial) {
  if (!Array.isArray(value)) return JSON.stringify(value) === initial;
  try {
    const initialValues = JSON.parse(initial || "[]");
    const normalize = (values) => JSON.stringify(values.map(String).sort());
    return normalize(value) === normalize(initialValues);
  } catch (_) {
    return false;
  }
}

async function mvcLoadPicker(container, page) {
  const pointer = container;
  const selected = Array.from(mvcPickerState(container));
  const search = container.querySelector("[data-mvc-picker-search]");
  const wasFocused = search && document.activeElement === search;
  const url = new URL(container.dataset.mvcLookupUrl, window.location.origin);
  url.searchParams.set("page", String(page));
  if (search && search.value.trim()) {
    url.searchParams.set("q", search.value.trim());
  }

  try {
    const response = await fetch(url);
    if (!response.ok) return;
    const template = document.createElement("template");
    template.innerHTML = (await response.text()).trim();
    const next = template.content.querySelector("[data-mvc-picker]");
    if (!next) return;

    next.dataset.mvcSelected = JSON.stringify(selected);
    next.querySelectorAll("input[type=radio], input[type=checkbox]").forEach((input) => {
      input.checked = selected.includes(String(input.value));
    });
    pointer.replaceWith(next);

    if (wasFocused) {
      const nextSearch = next.querySelector("[data-mvc-picker-search]");
      if (nextSearch) {
        nextSearch.focus();
        nextSearch.setSelectionRange(nextSearch.value.length, nextSearch.value.length);
      }
    }
  } catch (_) {
    container.dispatchEvent(new CustomEvent("mvc:error", {
      detail: { message: "Erreur réseau" },
      bubbles: true,
    }));
  }
}

document.addEventListener("submit", async (event) => {
  const target = event.target;
  const form = target instanceof Element ? target.closest("form[data-mvc-action]") : null;
  if (!form) return;
  event.preventDefault();

  const mode = form.dataset.mvcMode || "patch";
  const payload = {};

  form.querySelectorAll("[data-mvc-field]").forEach((element) => {
    const key = element.dataset.mvcField;
    let value;
    if (element.dataset.mvcType === "single" || element.dataset.mvcType === "multi") {
      let selected;
      try {
        selected = JSON.parse(element.dataset.mvcSelected || "[]");
      } catch (_) {
        selected = [];
      }
      if (element.dataset.mvcType === "single") {
        const current = selected.length ? selected[0] : null;
        value = current !== null && element.dataset.mvcValueKind === "int" ? Number(current) : current;
      } else {
        selected.sort();
        value = element.dataset.mvcValueKind === "int" ? selected.map(Number) : selected;
      }
    } else if (element instanceof HTMLInputElement && element.type === "checkbox") {
      value = element.checked;
    } else if (element.dataset.mvcValueKind === "int") {
      value = element.value === "" ? null : Number(element.value);
    } else {
      value = element.value;
    }

    if (mode === "create" || mode === "destroy") {
      payload[key] = value;
    } else if (!mvcSameValue(value, element.dataset.mvcInitial)) {
      payload[key] = value;
    }
  });

  try {
    const response = await fetch(form.dataset.mvcAction, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-MVC-Action": "write" },
      body: JSON.stringify(payload),
    });

    if (response.ok) {
      if (form.dataset.mvcRedirect) {
        window.location.href = form.dataset.mvcRedirect;
      } else {
        window.location.reload();
      }
      return;
    }

    const error = await response.json().catch(() => ({ message: "Erreur serveur" }));
    const validation = error.validation && error.validation.errors
      ? Object.values(error.validation.errors).flat().join(" ")
      : "";
    form.dispatchEvent(new CustomEvent("mvc:error", {
      detail: { ...error, message: validation ? `${error.message} : ${validation}` : error.message },
      bubbles: true,
    }));
  } catch (error) {
    form.dispatchEvent(new CustomEvent("mvc:error", {
      detail: { message: error instanceof Error ? error.message : "Erreur réseau" },
      bubbles: true,
    }));
  }
});

document.addEventListener("change", (event) => {
  const target = event.target;
  if (!(target instanceof HTMLInputElement)) return;
  if (target.type !== "radio" && target.type !== "checkbox") return;
  const container = target.closest("[data-mvc-picker]");
  if (container) mvcSyncPicker(container);
});

document.addEventListener("input", (event) => {
  const target = event.target;
  const search = target instanceof Element ? target.closest("[data-mvc-picker-search]") : null;
  if (!search) return;
  const container = search.closest("[data-mvc-picker]");
  if (!container) return;
  clearTimeout(container.mvcSearchTimer);
  container.mvcSearchTimer = setTimeout(() => mvcLoadPicker(container, 1), 250);
});

document.addEventListener("click", async (event) => {
  const target = event.target;
  const button = target instanceof Element ? target.closest("[data-mvc-page]") : null;
  if (!button) return;
  event.preventDefault();
  const container = button.closest("[data-mvc-picker]");
  if (!container) return;
  await mvcLoadPicker(container, Number(button.dataset.mvcPage));
});
</script>
"#;

pub mod prelude {
    pub use crate::async_trait;
    pub use crate::error::{set_html_error_renderer, ApiError, HtmlError, HtmlErrorRenderer};
    pub use crate::patch::{IntoActiveValue, MvcDtoCheck, Patch, ValidationErrors};
    pub use crate::traits::{
        filter_from_query, filter_to_query, EmptyFilter, MvcAccess, MvcAction, MvcContextValue,
        MvcCreate, MvcCreatePage, MvcCustomPage, MvcEditor, MvcEntity, MvcFieldMeta, MvcFilter,
        MvcListView, MvcPatch, MvcQuery, MvcViewDetail, MvcViewList,
    };
    pub use crate::widgets::{Cardinality, Editable, Page, RelationPicker, SelectOption};
    pub use ::mvc_macros::{mvc, MvcCreateDto, MvcEditor, MvcListView, MvcView};
}
