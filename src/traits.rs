use crate::error::{ApiError, HtmlError};
use crate::patch::{MvcDtoCheck, ValidationErrors};
use crate::widgets::Page;
use async_trait::async_trait;
use sea_orm::{DatabaseConnection, EntityTrait};
use serde::de::DeserializeOwned;
use serde::Serialize;

#[async_trait]
pub trait MvcEntity: EntityTrait + Sized {
    type PrimaryKeyType: Send + Sync + Clone + 'static;

    const PREFIX: &'static str;
    const API_PREFIX: &'static str;

    async fn assert_exists(
        db: &DatabaseConnection,
        id: Self::PrimaryKeyType,
    ) -> Result<(), ValidationErrors>;
}

/// The operation a generated route is about to perform.
///
/// `MvcAccess` receives it so one implementation can apply different rules for
/// reading a collection, reading one record, creating, editing or deleting.
#[derive(Debug)]
pub enum MvcAction<'a, Id> {
    List,
    Show(&'a Id),
    Create,
    Edit(&'a Id),
    Delete(&'a Id),
    Custom(&'static str, &'a Id),
}

/// Authorization hook attached to an entity with `#[mvc(access = ...)]`.
///
/// The `Actor` is the Rocket request guard configured with
/// `#[mvc(guard = ...)]`. Every generated handler calls `check` before touching
/// the database, so an entity cannot expose a route that forgot its access
/// rule.
#[async_trait]
pub trait MvcAccess<Entity: MvcEntity>: Send + Sync {
    type Actor: Send + Sync;

    async fn check(
        actor: &Self::Actor,
        db: &DatabaseConnection,
        action: MvcAction<'_, Entity::PrimaryKeyType>,
    ) -> Result<(), ApiError>;
}

pub trait MvcFieldMeta<FieldTag> {
    type Value;
}

pub trait MvcLabeledModel {
    type Id: Clone + PartialEq + std::fmt::Display + Serialize;

    fn mvc_id(&self) -> Self::Id;
    fn mvc_label(&self) -> String;
}

/// Builds a view or editor field from the request context.
///
/// Mark a field with `#[mvc_context]` and set `context = ...` on
/// `#[mvc_view]`/`#[mvc_editor]` to inject it from the route guard.
pub trait MvcContextValue<Context> {
    fn from_context(context: &Context) -> Self;
}

#[async_trait]
pub trait MvcViewDetail<Entity: MvcEntity>: Sized + Serialize + Send {
    /// Request context injected by `show(view = ..., context = true)`.
    type Context: Send + Sync;

    async fn load_detail(
        db: &DatabaseConnection,
        context: &Self::Context,
        id: Entity::PrimaryKeyType,
    ) -> Result<Self, ApiError>;
}

/// A filter type attached to a list route with `list(..., filters = ...)`.
///
/// Implement this for flat `Deserialize`/`Serialize` structs, or use
/// [`EmptyFilter`] for an unfiltered list. `from_query` receives the raw query
/// string; pagination parameters are removed before deserialization.
pub trait MvcFilter: DeserializeOwned + Serialize + Default + Send + Sync + 'static {
    fn from_query(query: Option<&str>) -> Result<Self, ApiError>;
    fn to_query(&self) -> String;
}

/// Request guard carrying the raw query string for generated list routes.
pub struct MvcQuery(pub Option<String>);

#[::mvc::rocket::async_trait]
impl<'r> ::mvc::rocket::request::FromRequest<'r> for MvcQuery {
    type Error = std::convert::Infallible;

    async fn from_request(
        request: &'r ::mvc::rocket::request::Request<'_>,
    ) -> ::mvc::rocket::request::Outcome<Self, Self::Error> {
        ::mvc::rocket::request::Outcome::Success(Self(
            request.uri().query().map(|query| query.as_str().to_owned()),
        ))
    }
}

/// Filter used by lists that declare no filters.
#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
pub struct EmptyFilter;

impl MvcFilter for EmptyFilter {
    fn from_query(_query: Option<&str>) -> Result<Self, ApiError> {
        Ok(Self)
    }

    fn to_query(&self) -> String {
        String::new()
    }
}

/// Default query-string deserialization for flat filter structs.
pub fn filter_from_query<T: DeserializeOwned + Default>(
    query: Option<&str>,
) -> Result<T, ApiError> {
    let Some(query) = query.map(str::trim).filter(|query| !query.is_empty()) else {
        return Ok(T::default());
    };
    let filtered = query
        .split('&')
        .filter(|part| !part.starts_with("page=") && !part.starts_with("per_page="))
        .collect::<Vec<_>>()
        .join("&");
    if filtered.is_empty() {
        return Ok(T::default());
    }
    serde_urlencoded::from_str(&filtered).map_err(|error| {
        ApiError::Validation(ValidationErrors::single(
            "filter",
            format!("Filtre invalide: {error}"),
        ))
    })
}

/// Default query-string serialization for flat filter structs.
pub fn filter_to_query<T: Serialize>(filter: &T) -> String {
    serde_urlencoded::to_string(filter).unwrap_or_default()
}

#[async_trait]
pub trait MvcViewList<Entity: MvcEntity>: Sized + Serialize + Send {
    type ListTemplate: crate::askama::Template + Send;
    /// Filter applied before pagination.
    type Filter: MvcFilter;

    async fn load_page(
        db: &DatabaseConnection,
        filter: &Self::Filter,
        page: u64,
        page_size: u64,
    ) -> Result<Page<Self>, ApiError>;

    async fn load_list_template(
        db: &DatabaseConnection,
        filter: &Self::Filter,
        page: u64,
        page_size: u64,
    ) -> Result<Self::ListTemplate, HtmlError>;
}

#[async_trait]
pub trait MvcListView<Entity: MvcEntity>: Sized + crate::askama::Template + Send {
    type Row: MvcViewList<Entity, Filter = Self::Filter>;

    /// Extra request context injected into the HTML page.
    ///
    /// Declare `list(view = ..., context = true)` on a guarded entity to receive
    /// the request guard (typically the authenticated user) in `from_page`.
    type Context: Send + Sync;
    /// Filter parsed from `list(..., filters = ...)`.
    type Filter: MvcFilter;

    fn from_page(page: Page<Self::Row>, context: &Self::Context, filter: &Self::Filter) -> Self;

    async fn load_list_view(
        db: &DatabaseConnection,
        context: &Self::Context,
        filter: &Self::Filter,
        page: u64,
        page_size: u64,
    ) -> Result<Self, HtmlError> {
        let mut page =
            <Self::Row as MvcViewList<Entity>>::load_page(db, filter, page, page_size).await?;
        page.query = filter.to_query();
        Ok(Self::from_page(page, context, filter))
    }
}

#[async_trait]
pub trait MvcPatch<Entity: MvcEntity>:
    Sized + DeserializeOwned + MvcDtoCheck<DatabaseConnection> + Send + Sync
{
    async fn apply(
        self,
        db: &DatabaseConnection,
        id: Entity::PrimaryKeyType,
    ) -> Result<(), ApiError>;
}

#[async_trait]
pub trait MvcEditor<Entity: MvcEntity>: Sized + crate::askama::Template + Send {
    type Dto: MvcPatch<Entity>;
    /// Request context injected by `edit(..., context = true)`.
    type Context: Send + Sync;

    async fn load_editor(
        db: &DatabaseConnection,
        context: &Self::Context,
        id: Entity::PrimaryKeyType,
    ) -> Result<Self, HtmlError>;
}

#[async_trait]
pub trait MvcCreate<Entity: MvcEntity>:
    Sized + DeserializeOwned + MvcDtoCheck<DatabaseConnection> + Send + Sync
{
    async fn insert(self, db: &DatabaseConnection) -> Result<Entity::PrimaryKeyType, ApiError>;
}

#[async_trait]
pub trait MvcCustomPage<Entity: MvcEntity>: Sized + crate::askama::Template + Send {
    /// Request context injected by `custom(..., context = true)`.
    type Context: Send + Sync;

    async fn load_page(
        db: &DatabaseConnection,
        context: &Self::Context,
        id: Entity::PrimaryKeyType,
    ) -> Result<Self, HtmlError>;
}

/// HTML page displayed at `GET <prefix>/new` by a `create(page = ...)` route.
///
/// It typically hosts the same fields as the create DTO and posts them to the
/// entity's create API with `data-mvc-mode="create"`.
#[async_trait]
pub trait MvcCreatePage<Entity: MvcEntity>: Sized + crate::askama::Template + Send {
    /// Request context injected by `create(..., context = true)`.
    type Context: Send + Sync;

    async fn load_page(db: &DatabaseConnection, context: &Self::Context)
        -> Result<Self, HtmlError>;
}
