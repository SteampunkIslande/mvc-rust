# MVC

A convention-over-configuration CRUD framework for Rust web applications, built on [Rocket](https://rocket.rs), [SeaORM](https://www.sea-ql.org/SeaORM/), and [Askama](https://askama.readthedocs.io/).

You describe an entity once and the framework generates the rest: typed HTML and JSON routes, paginated list and detail views, create DTOs, edit forms, relationship loaders, validation hooks, and partial-update (patch) semantics. The guiding principle is that **compilation is the linter**: if the code builds, the project's conventions are satisfied.

## Why

Adding a feature to a web UI usually means remembering every place it has to be wired up: the model, the route, the list view, the detail view, the create form, the edit form, the validation, the JSON endpoint, the relationship loading, the pivot-table sync. Miss one and you have a half-finished feature that compiles but misbehaves.

This framework makes those consequences inseparable from the feature. A single annotation on a SeaORM model generates the routes, views, and forms, and compile-time assertions verify that every declared view, editor, and field actually exists and implements the right trait. You cannot ship a model change that leaves its routes, views, or editors behind: the build fails first.

## How it works

The pipeline has four stages:

1. **Entity annotation.** `#[mvc(...)]` on a SeaORM `Model` reads the table name, fields, primary key, and `sea_orm` relations, then emits the `MvcEntity` impl, route prefixes, field metadata, relationship helpers, Rocket handlers, and a discovered route bundle.
2. **View/editor derives.** `MvcView`, `MvcListView`, `MvcEditor`, and `MvcCreateDto` generate the read and write layers against that entity, including batched relation loading and transactional writes.
3. **Route registration.** Each generated bundle is submitted to [`inventory`](https://docs.rs/inventory), so `mount_all` mounts every entity's routes without manual wiring.
4. **Compile-time checks.** The `#[mvc(...)]` expansion emits static assertions that the named editors and views exist, implement the expected traits, and cover the fields they claim.

## Quick start

```rust
use mvc::askama::Template;
use mvc::prelude::*;
use mvc::sea_orm::entity::prelude::*;
use mvc::sea_orm::DatabaseConnection;
use mvc::serde::{Deserialize, Serialize};

#[mvc(
    prefix = "/articles",
    api_prefix = "/api/articles",
    editors(default(fields = [title])),
    views(detail(fields = [id, title]), row(fields = [id, title]), list),
    routes(
        list(view = list),
        show(view = detail),
        create(dto = CreateArticleDto, check = validate_create),
        edit(editor = default, check = validate_edit),
        custom(path = "/<id>/review", page = ArticleReviewPage),
    )
)]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "articles")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: u32,
    pub title: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[derive(Template)]
#[template(source = "{{ id }}", ext = "html")]
pub struct ArticleReviewPage {
    pub id: u32,
}

#[async_trait]
impl MvcCustomPage<Entity> for ArticleReviewPage {
    async fn load_page(
        _db: &DatabaseConnection,
        id: <Entity as MvcEntity>::PrimaryKeyType,
    ) -> Result<Self, HtmlError> {
        Ok(Self { id })
    }
}

#[derive(Debug, Serialize, MvcView, Template)]
#[template(source = "{{ title }}", ext = "html")]
#[mvc_view(model = Model)]
pub struct ArticleDetailView {
    pub id: u32,
    pub title: String,
}

#[derive(Debug, Serialize, MvcView, Template)]
#[template(source = "{{ title }}", ext = "html")]
#[mvc_view(model = Model)]
pub struct ArticleRowView {
    pub id: u32,
    pub title: String,
}

#[derive(Serialize, MvcListView, Template)]
#[template(source = "{{ page.total_items }}", ext = "html")]
#[mvc_list(model = Model, row = ArticleRowView)]
pub struct ArticleListView {
    pub page: Page<ArticleRowView>,
}

#[derive(MvcEditor, Template)]
#[template(source = "{{ title.name }}", ext = "html")]
#[mvc_editor(model = Model)]
pub struct ArticleEditor {
    pub id: u32,
    pub title: Editable<String>,
}

#[derive(Deserialize, MvcCreateDto)]
#[mvc_create(model = Model)]
pub struct CreateArticleDto {
    pub title: String,
}

#[async_trait]
impl MvcDtoCheck<DatabaseConnection> for CreateArticleDto {
    async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
        Ok(())
    }
}

#[async_trait]
impl MvcDtoCheck<DatabaseConnection> for ArticleEditorDto {
    async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
        Ok(())
    }
}

async fn validate_create(
    _dto: &CreateArticleDto,
    _db: &DatabaseConnection,
) -> Result<(), ValidationErrors> {
    Ok(())
}

async fn validate_edit(
    _dto: &ArticleEditorDto,
    _db: &DatabaseConnection,
) -> Result<(), ValidationErrors> {
    Ok(())
}
```

Then mount the discovered routes in your Rocket application. `mount_all` walks the `inventory` of route bundles and mounts each pair of HTML/JSON routes:

```rust
#[rocket::launch]
fn rocket() -> _ {
    let db: mvc::sea_orm::DatabaseConnection = /* connect to your database */;
    let rocket = rocket::build().manage(db);
    mvc::mount_all(rocket)
}
```

## The `#[mvc]` attribute

Applied to a struct with named fields (normally a SeaORM `Model`). It splits work across `editors`, `views`, and `routes`.

| Parameter      | Meaning                                                    | Default             |
| -------------- | ---------------------------------------------------------- | ------------------- |
| `prefix`       | Base path for the HTML (frontend) routes                   | `/<table_name>`     |
| `api_prefix`   | Base path for the JSON (API) routes                        | `/api/<table_name>` |
| `guard`        | Rocket request guard injected into every generated handler | none                |
| `write_guard`  | Extra Rocket guard for state-changing handlers             | none                |
| `access`       | Type implementing `MvcAccess<Entity>` for authorization    | none                |
| `editors(...)` | Editors you claim to provide, with optional field coverage | none                |
| `views(...)`   | Views you claim to provide, with optional field coverage   | none                |
| `routes(...)`  | Routes to generate and wire                                | none                |

### Editors and views

```rust
editors(
    default(fields = [title]),   // -> ArticleEditor
    advanced(fields = [title])   // -> ArticleAdvancedEditor
)
views(
    detail(fields = [id, title]),// -> ArticleDetailView
    row(fields = [id, title]),   // -> ArticleRowView
    list                         // -> ArticleListView (list routes)
)
```

An editor named `default` maps to `<ModelName>Editor`; any other editor name is PascalCased and appended, e.g. `advanced` -> `ArticleAdvancedEditor`. Views always map to `<ModelName><PascalName>View`, so `detail` -> `ArticleDetailView` and `row` -> `ArticleRowView`. `fields = [...]` asks the macro to assert the view/editor covers those entity fields. Because `create` and `edit` responses load `<ModelName>DetailView`, you need a view named `detail` whenever those routes are enabled.

### Routes

| Route                                                        | Generated path                       | Output                                     |
| ------------------------------------------------------------ | ------------------------------------ | ------------------------------------------ |
| `list(view = ..., context = true, filters = MyFilters)`      | `GET /` + query-string filters       | HTML page + JSON page                      |
| `show(view = ..., context = true)`                           | `GET /<id>`                          | HTML detail + JSON detail                  |
| `create(dto = ..., check = ..., page = ..., context = true)` | `POST /` + `GET /new`                | JSON (created detail) + optional HTML form |
| `edit(editor = ..., check = ..., context = true)`            | `GET` and `POST /<id>/edit`          | HTML form + JSON (updated)                 |
| `destroy(check = ..., delete = ..., dto = DeleteDto)`        | `DELETE /<id>` + `POST /<id>/delete` | JSON 204 + HTML redirect                   |
| `custom(path = "...", page = ..., context = true)`           | `GET` at the given path with `<id>`  | HTML page                                  |

All paths are relative to the bundle's `prefix` (HTML) or `api_prefix` (JSON). A named editor other than `default` lives at `/<id>/edit/<editor>`. Every `edit` route also emits a searchable, paginated lookup endpoint (`GET /<id>/edit/lookup/<field>?page=<page>&q=<query>`) for each `belongs_to` and `has_many` relation. Both relation kinds use the same `RelationPicker`.

`destroy` runs `check(db, id)` then deletes the row. Pass `delete = my_delete` to replace the default `delete_by_id` with an atomic, domain-specific deletion. Add `dto = MyDeleteDto` when deletion needs a request body (for example an `expected_name` confirmation): both handlers then accept JSON and call `check(&dto, db, id)` / `delete(&dto, db, id)`. `create(page = MyCreatePage)` adds `GET /new`, rendered by `MvcCreatePage`; the page usually hosts a `data-mvc-mode="create"` form.

`write_guard = MyGuard` adds a second request guard to every state-changing handler (`create`, `edit` POST and both `destroy` variants). It is independent of `guard` and is the intended place for CSRF/same-origin checks. The built-in `CLIENT_SCRIPT` sends `X-MVC-Action: write`, so a guard can require that header and reject `Sec-Fetch-Site: cross-site`.

### Filtered lists

`list(..., filters = MyFilters)` parses the query string into a flat filter struct and passes it to the view:

```rust
#[derive(Default, Serialize, Deserialize)]
pub struct BookFilters {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

impl MvcFilter for BookFilters {
    fn from_query(query: Option<&str>) -> Result<Self, ApiError> { mvc::filter_from_query(query) }
    fn to_query(&self) -> String { mvc::filter_to_query(self) }
}
```

The row view declares how the filter is applied to the SeaORM query:

```rust
#[mvc_view(model = Model, filter = BookFilters, filter_with = apply_book_filters)]
```

`apply_book_filters(query: Select<Entity>, filter: &BookFilters) -> Select<Entity>` adds the conditions. Pagination keeps the filters: `Page::query` stores the serialized filter and `page.page_url(n)` builds the next URL. `page` and `per_page` are stripped before deserialization.

### Context injection

`context = true` passes the configured guard to the page loader. This is how list, detail, edit and create pages receive the current user:

```rust
impl MvcListView<Entity> for UserListView {
    type Row = UserRowView;
    type Context = Authenticated;
    type Filter = EmptyFilter;

    fn from_page(
        page: Page<Self::Row>,
        actor: &Self::Context,
        _filter: &Self::Filter,
    ) -> Self {
        Self { user: PageUser::from_actor(actor), page }
    }
}
```

The same associated `Context` exists on `MvcViewDetail`, `MvcEditor`, `MvcCreatePage` and `MvcCustomPage`. Without `context = true`, the context is `()`.

Derived detail views and editors can receive a context value directly. Add `context = MyContext` to the derive and mark the injected field with `#[mvc_context]`:

```rust
#[derive(Serialize, MvcView, Template)]
#[mvc_view(model = Model, context = Authenticated)]
pub struct UserDetailView {
    #[mvc_context]
    pub user: PageUser,
    pub id: i64,
    pub username: String,
}

impl MvcContextValue<Authenticated> for PageUser {
    fn from_context(context: &Authenticated) -> Self {
        PageUser::from_actor(context)
    }
}
```

`#[mvc_context]` fields are initialized from the guard; they are not model fields and do not participate in `HasViewField`. A context view cannot be used as a list row, so its generated `MvcViewList` impl is omitted. When `create` or `edit` uses `context = true`, the generated JSON response also loads `<Model>DetailView` with the guard, so that detail view must use the same `Context` type.

### Authentication and authorization

```rust
#[mvc(
    guard = crate::auth::Authenticated,
    access = crate::routes::access::AdminAccess,
    // ...
)]
```

Every generated handler takes the guard and calls `MvcAccess::check(actor, db, action)` before touching the database. `MvcAction` distinguishes `List`, `Show`, `Create`, `Edit`, `Delete` and `Custom`, so one access implementation covers the whole entity:

```rust
impl MvcAccess<Entity> for AdminAccess {
    type Actor = Authenticated;

    async fn check(actor: &Authenticated, _db: &DatabaseConnection, _action: MvcAction<'_, i64>) -> Result<(), ApiError> {
        if actor.user.is_admin { Ok(()) } else { Err(ApiError::Forbidden("Admins only".into())) }
    }
}
```

Access is entity-level. `MvcAction` receives the row id for row-level decisions; use the action variant when create/list differ from show/edit/delete.

`check` is a function `async fn(&Dto, &DatabaseConnection) -> Result<(), ValidationErrors>`; it is called before writes.

### Field attributes

Entity fields can carry `#[mvc(...)]` metadata:

| Attribute            | Applies to        | Purpose                                                                  |
| -------------------- | ----------------- | ------------------------------------------------------------------------ |
| `label = "..."`      | scalar / relation | Column used as the relation picker's display and search label |
| `page_size = N`      | relation fields   | Page size for the generated relation picker (default 20)       |
| `via_from = "..."`   | `has_many`        | Pivot column pointing at this entity                                     |
| `via_to = "..."`     | `has_many`        | Pivot column pointing at the related entity                              |
| `value_kind = "..."` | relation fields   | `"int"`, `"bool"`, or `"string"`; controls form value coercion           |

## Derive macros

### `MvcView`

```rust
#[derive(MvcView)]
#[mvc_view(model = Model)]
```

Generates `MvcViewDetail<Entity>` and `MvcViewList<Entity>`. Primitive fields are cloned from the model. Relation fields are loaded through the entity's generated helpers: `Vec<T>` becomes a batched `has_many` load, and a single relation becomes a `belongs_to` load. List pages preload relations in batch to avoid N+1 queries. The derive also generates a `<View>List` wrapper type (the `MvcViewList::ListTemplate`) that renders a page as escaped JSON. Add `context = MyContext` and a `#[mvc_context]` field to inject request context; such a view is detail-only and no `MvcViewList` impl is generated.

### `MvcListView`

```rust
#[derive(MvcListView)]
#[mvc_list(model = Model, row = ArticleRowView)]
pub struct ArticleListView {
    pub page: Page<ArticleRowView>,
}
```

Generates `MvcListView<Entity>` with `from_page`. It requires a single field named `page`; add your own `MvcListView` impl if you need extra fields.

### `MvcEditor`

```rust
#[derive(MvcEditor)]
#[mvc_editor(model = Model)]
pub struct ArticleEditor {
    pub id: u32,
    pub title: Editable<String>,
}
```

Generates:

- `MvcEditor<Entity>` (`load_editor`), loading the model and building each widget.
- A `<Editor>Dto` patch type with one `Patch<T>` field per editable field, named with the same key as its create-DTO counterpart: `<field>` for `Editable`, `<field>_id` for a single `RelationPicker`, and `<field>_ids` for a multi `RelationPicker`. It also provides its `MvcPatch<Entity>` impl (`apply`): validate, open a transaction, apply only the changed fields, write, sync many-to-many pivots, and commit. If `dto = ...` is supplied, the struct and `MvcPatch` impl are not generated, and you provide both.

`#[mvc_editor(model = Model, context = MyContext)]` plus a `#[mvc_context]` field injects request context into the editor page without adding a DTO field.

Widget-to-form mapping:

| Editor field type         | Generated DTO field | Behavior                                                                            |
| ------------------------- | ------------------- | ----------------------------------------------------------------------------------- |
| `Editable<T>`               | `<field>`           | Scalar input; `bool` -> checkbox, integers -> number, `body` -> textarea, else text |
| `RelationPicker<T>`         | `<field>_id`        | Searchable, paginated single relation; writes the foreign key `<field>_id`          |
| `RelationPicker<T, true>`   | `<field>_ids`       | Searchable, paginated multiple relation; replaces pivot rows via `sync_rel_<field>` |

Edit and create forms use the same JSON field names, so a widget can be reused unchanged in both modes. For a `categories: RelationPicker<u32, true>` editor field, the edit DTO field is `category_ids`, matching `category_ids: Vec<u32>` on the create DTO.


`MvcPatch` sends a `Patch::Null` for a required field as a validation error, and a `Patch::Null` for an optional field clears it.

### `MvcCreateDto`

```rust
#[derive(Deserialize, MvcCreateDto)]
#[mvc_create(model = Model)]
pub struct CreateArticleDto {
    pub title: String,
    pub category_ids: Vec<i32>,
}
```

Generates `MvcCreate<Entity>`: validates, opens a transaction, inserts the model (`id` is `NotSet`), syncs any `*_ids` vector fields through the matching `sync_rel_*` helper, and commits, returning the new primary key.

## Relationships

`#[mvc]` inspects `sea_orm` relation attributes and generates helpers on the entity:

`belongs_to`:

- `load_rel_<field>(db, model)` -> target model
- `batch_load_rel_<field>(db, models)` -> `Vec<Option<target>>` aligned with `models`
- `build_picker_<field>(db, model_id, current_fk, page, search)` -> `RelationPicker<target_pk>`

`has_many` (through a pivot entity):

- `load_rel_<field>(db, model)` -> `Vec<target>`
- `batch_load_rel_<field>(db, models)` -> `Vec<Vec<target>>` aligned with `models`
- `build_picker_<field>(db, model_id, page, search)` -> `RelationPicker<target_pk, true>`
- `sync_rel_<field>(db, model_id, target_ids)` -> replaces the pivot rows inside one transaction with `delete_many` followed by `insert_many`

Both helpers use SeaORM's native `LoaderTrait` for batch loading and `ModelTrait::find_related` for single-model loads. The related entity's primary key is read through `EntityTrait::PrimaryKey`; it does not need to be named `id`. When `#[mvc(label = "...")]` is present on the relation field, that column is used for display and search; otherwise the related primary key is shown.

`#[mvc(label = "...")]` on a relation field also controls the lookup ordering and the search filter. Pagination defaults to 20 items and can be overridden with `#[mvc(page_size = ...)]`.

Pivot naming is derived from the table and field when `#[sea_orm(via = "...")]` is absent: the pivot module defaults to `<singular_table>_<singular_field>` and the columns to `<singular_table>_id` / `<singular_field>_id`. Override them with `via_from` / `via_to`.

## Partial updates

`Patch<T>` distinguishes three cases during deserialization:

| JSON             | `Patch<T>`   | SeaORM mapping                             |
| ---------------- | ------------ | ------------------------------------------ |
| field absent     | `Unchanged`  | `ActiveValue::NotSet`                      |
| `"field": null`  | `Null`       | `Set(None)` if optional, error if required |
| `"field": value` | `Set(value)` | `Set(value)`                               |

`IntoActiveValue` converts a `Patch<T>` into the right `ActiveValue`, with required-vs-optional semantics handled by the impl.

## Validation and errors

- `MvcDtoCheck<Connection>` is the per-DTO validation trait (`async fn check`).
- `ValidationErrors` is a field-keyed map of messages with helpers (`single`, `add`, `is_empty`).
- `ApiError` renders JSON: `NotFound` -> 404, `Validation` -> 422 with the error map, `Database` -> 500.
- `HtmlError::render` renders an Askama template into a `RawHtml` response; `HtmlError` renders a minimal error page and escapes its message.

## Widgets and client behavior

- `Editable<T>` and `RelationPicker<T, MULTI>` render Askama partials from `templates/partial/`. They emit their DTO field names directly (`title`, `author_id`, `category_ids`) with no mode-specific suffix.
- `RelationPicker<T>` is the single-cardinality form (radio inputs); `RelationPicker<T, true>` is the multi-cardinality form (checkboxes). Both render a search input, a paginated list, and the same lookup endpoint.
- `Page<T>` carries `items`, `page`, `page_size`, `total_items`, `total_pages`; `RelationPicker` clamps invalid page sizes and computes page counts.
- `SelectOption<T>` is the shared option shape.
- `CLIENT_SCRIPT` is an embedded progressive-enhancement script that intercepts submissions of `form[data-mvc-action]`, serializes `[data-mvc-field]` inputs, sends only changed fields as JSON (or the whole payload in `create` or `destroy` mode), and dispatches `mvc:error` on failure. It also keeps relation selections across search and paginated lookups and swaps the next page in place.

### Error pages

Generated HTML handlers return `HtmlError`, which otherwise renders a bare built-in page. Applications can install their own renderer once at startup:

```rust
mvc::set_html_error_renderer(|status, message| {
    // render an Askama template, return None to use the built-in page
    Some(my_error_page(status, message))
});
```

This keeps authorization and validation failures inside the application's layout while leaving the generic behavior available for tests and small apps.

## Compile-time guarantees

The `#[mvc]` expansion emits zero-cost static assertions:

- Each declared editor implements `MvcEditor<Entity>`; each listed field is covered via `HasEditorField`.
- Views named by a `list` route are asserted to implement `MvcListView<Entity>`; every other declared view is asserted to implement `MvcViewDetail<Entity>`; each listed field is covered via `HasViewField`.
- Route handlers reference the concrete trait methods, so a missing or mismatched view/editor cannot compile.

This is how the framework enforces single responsibility and feature completeness: the trait bounds make the consequences of a change part of the type system.

## Project layout

```
mvc/
├── src/
│   ├── lib.rs          # Public API, prelude, embedded client script
│   ├── traits.rs       # MvcEntity, view/editor/create/patch traits
│   ├── patch.rs        # Patch<T>, IntoActiveValue, ValidationErrors, MvcDtoCheck
│   ├── routing.rs      # RouteBundle, inventory collection, mount_all
│   ├── widgets.rs      # Editable, RelationPicker, Page, ...
│   ├── error.rs        # ApiError, HtmlError, Responder impls, escape_html
│   └── main.rs
├── mvc_macros/
│   └── src/
│       ├── lib.rs              # Proc-macro entry points
│       ├── parse.rs            # Attribute/field/route parsing, relations
│       ├── codegen_model.rs    # #[mvc] expansion: entity, helpers, routes
│       ├── codegen_views.rs    # MvcView expansion
│       ├── codegen_list_views.rs # MvcListView expansion
│       ├── codegen_editors.rs  # MvcEditor expansion
│       └── codegen_create.rs   # MvcCreateDto expansion
├── templates/partial/          # Askama partials for widgets
└── tests/                      # Macro expansion and behavior tests
```

## Building and testing

```sh
cargo build
cargo test
```

The test suite exercises macro expansion, route registration via `inventory`, patch semantics, relation-picker clamping, lookup routes, non-`id` primary keys, and HTML escaping.

## Limitations

- Annotated structs must have named fields and cannot be generic.
- `MvcListView` generation requires exactly one `page` field; write the impl manually for richer list views.
- A `list` route renders HTML through the `MvcListView` struct's own Askama template. The generated `<View>List` wrapper only renders escaped JSON and is not used by the list route itself.
- Compile-time diagnostics from the macros are currently written in French.
- The crate is at version `0.1.0`; expect the API to change.
