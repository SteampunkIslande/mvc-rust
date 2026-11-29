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
    MvcLabeledModel, MvcListView, MvcPatch, MvcQuery, MvcViewDetail, MvcViewList,
};
pub use widgets::{ComboSelect, Editable, MultiPaginatedSelect, Page, RelationBadge, SelectOption};

pub const CLIENT_SCRIPT: &str = r#"
<script>
function mvcSelection(container) {
  try {
    const values = JSON.parse(container.dataset.mvcSelected || container.dataset.mvcInitial || "[]");
    return new Set(values.map(String));
  } catch (_) {
    return new Set();
  }
}

function mvcVisibleSelection(container) {
  const values = mvcSelection(container);
  container.querySelectorAll("input[type=checkbox]").forEach((checkbox) => {
    if (checkbox.checked) {
      values.add(String(checkbox.value));
    } else {
      values.delete(String(checkbox.value));
    }
  });
  return values;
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
    if (element.dataset.mvcType === "multi-select") {
      const selected = Array.from(mvcVisibleSelection(element)).sort();
      value = element.dataset.mvcValueKind === "int" ? selected.map(Number) : selected;
    } else if (element instanceof HTMLInputElement && element.type === "checkbox") {
      value = element.checked;
    } else if (element.dataset.mvcValueKind === "int") {
      value = element.value === "" ? null : Number(element.value);
    } else {
      value = element.value;
    }

    if (mode === "create") {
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
  if (!(target instanceof HTMLInputElement) || target.type !== "checkbox") return;
  const container = target.closest("[data-mvc-paginated]");
  if (!container) return;

  const selected = mvcSelection(container);
  if (target.checked) {
    selected.add(String(target.value));
  } else {
    selected.delete(String(target.value));
  }
  container.dataset.mvcSelected = JSON.stringify(Array.from(selected).sort());
});

document.addEventListener("click", async (event) => {
  const target = event.target;
  const button = target instanceof Element ? target.closest("[data-mvc-page-url]") : null;
  if (!button) return;
  event.preventDefault();
  const container = button.closest("[data-mvc-paginated]");
  if (!container) return;

  try {
    const selected = Array.from(mvcVisibleSelection(container));
    const response = await fetch(button.dataset.mvcPageUrl);
    if (response.ok) {
      const template = document.createElement("template");
      template.innerHTML = (await response.text()).trim();
      const nextContainer = template.content.querySelector("[data-mvc-paginated]");
      if (!nextContainer) return;

      const selectedValues = new Set(selected);
      nextContainer.dataset.mvcSelected = JSON.stringify(selected.sort());
      nextContainer.querySelectorAll("input[type=checkbox]").forEach((checkbox) => {
        checkbox.checked = selectedValues.has(String(checkbox.value));
      });
      container.replaceWith(nextContainer);
    }
  } catch (_) {
    button.dispatchEvent(new CustomEvent("mvc:error", {
      detail: { message: "Erreur réseau" },
      bubbles: true,
    }));
  }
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
        MvcLabeledModel, MvcListView, MvcPatch, MvcQuery, MvcViewDetail, MvcViewList,
    };
    pub use crate::widgets::{
        ComboSelect, Editable, MultiPaginatedSelect, Page, RelationBadge, SelectOption,
    };
    pub use ::mvc_macros::{mvc, MvcCreateDto, MvcEditor, MvcListView, MvcView};
}
