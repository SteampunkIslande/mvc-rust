use mvc::askama::Template;
use mvc::prelude::*;
use mvc::rocket::request::{FromRequest, Outcome, Request};
use mvc::sea_orm::entity::prelude::*;
use mvc::sea_orm::DatabaseConnection;
use mvc::serde::{Deserialize, Serialize};

pub struct Actor;

#[mvc::rocket::async_trait]
impl<'r> FromRequest<'r> for Actor {
    type Error = ();

    async fn from_request(_request: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        Outcome::Success(Actor)
    }
}

pub struct WriteGuard;

#[mvc::rocket::async_trait]
impl<'r> FromRequest<'r> for WriteGuard {
    type Error = ();

    async fn from_request(_request: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        Outcome::Success(WriteGuard)
    }
}

pub struct Access;

#[async_trait]
impl MvcAccess<Entity> for Access {
    type Actor = Actor;

    async fn check(
        _actor: &Self::Actor,
        _db: &DatabaseConnection,
        _action: MvcAction<'_, u32>,
    ) -> Result<(), ApiError> {
        Ok(())
    }
}

#[mvc(
    prefix = "/items",
    api_prefix = "/api/items",
    guard = Actor,
    write_guard = WriteGuard,
    access = Access,
    editors(default(fields = [name])),
    views(detail(fields = [id, name]), row(fields = [id, name]), list),
    routes(
        list(view = list),
        show(view = detail),
        create(dto = CreateItemDto, check = validate_create, page = ItemCreatePage),
        edit(editor = default, check = validate_edit),
        destroy(check = validate_destroy, delete = delete_item)
    )
)]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "items")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u32,
    pub name: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[derive(Debug, Serialize, MvcView, Template)]
#[template(source = "{{ name }}", ext = "html")]
#[mvc_view(model = Model)]
pub struct ItemDetailView {
    pub id: u32,
    pub name: String,
}

#[derive(Debug, Serialize, MvcView)]
#[mvc_view(model = Model)]
pub struct ItemRowView {
    pub id: u32,
    pub name: String,
}

#[derive(Serialize, MvcListView, Template)]
#[template(source = "{{ page.total_items }}", ext = "html")]
#[mvc_list(model = Model, row = ItemRowView)]
pub struct ItemListView {
    pub page: Page<ItemRowView>,
}

#[derive(MvcEditor, Template)]
#[template(source = "{{ name.name }}", ext = "html")]
#[mvc_editor(model = Model)]
pub struct ItemEditor {
    pub id: u32,
    pub name: Editable<String>,
}

#[derive(Deserialize, MvcCreateDto)]
#[mvc_create(model = Model)]
pub struct CreateItemDto {
    pub name: String,
}

#[derive(Template)]
#[template(source = "create", ext = "html")]
pub struct ItemCreatePage;

#[async_trait]
impl MvcCreatePage<Entity> for ItemCreatePage {
    type Context = ();

    async fn load_page(
        _db: &DatabaseConnection,
        _context: &Self::Context,
    ) -> Result<Self, HtmlError> {
        Ok(Self)
    }
}

#[async_trait]
impl MvcDtoCheck<DatabaseConnection> for CreateItemDto {
    async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
        Ok(())
    }
}

#[async_trait]
impl MvcDtoCheck<DatabaseConnection> for ItemEditorDto {
    async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
        Ok(())
    }
}

async fn validate_create(
    _dto: &CreateItemDto,
    _db: &DatabaseConnection,
) -> Result<(), ValidationErrors> {
    Ok(())
}

async fn validate_edit(
    _dto: &ItemEditorDto,
    _db: &DatabaseConnection,
) -> Result<(), ValidationErrors> {
    Ok(())
}

async fn validate_destroy(_db: &DatabaseConnection, _id: u32) -> Result<(), ApiError> {
    Ok(())
}

async fn delete_item(_db: &DatabaseConnection, _id: u32) -> Result<(), ApiError> {
    Ok(())
}

#[test]
fn guarded_bundle_contains_create_destroy_and_guard_routes() {
    let bundle = mvc::inventory::iter::<mvc::RouteBundle>()
        .find(|bundle| bundle.frontend_base == "/items")
        .expect("bundle /items introuvable");

    let uris: Vec<String> = (bundle.frontend_routes)()
        .iter()
        .map(|route| route.uri.to_string())
        .collect();

    assert!(uris.iter().any(|uri| uri == "/new"), "{uris:?}");
    assert!(uris.iter().any(|uri| uri == "/<id>/delete"), "{uris:?}");
    assert!(uris.iter().any(|uri| uri == "/<id>/edit"), "{uris:?}");
}

#[test]
fn delete_is_exposed_on_the_api_bundle() {
    let bundle = mvc::inventory::iter::<mvc::RouteBundle>()
        .find(|bundle| bundle.api_base == "/api/items")
        .expect("bundle /api/items introuvable");

    let routes = (bundle.api_routes)();
    assert!(
        routes
            .iter()
            .any(|route| route.method == mvc::rocket::http::Method::Delete),
        "{:?}",
        routes
            .iter()
            .map(|route| route.uri.to_string())
            .collect::<Vec<_>>()
    );
}
