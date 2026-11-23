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

pub trait MvcFieldMeta<FieldTag> {
    type Value;
}

pub trait MvcLabeledModel {
    type Id: Clone + PartialEq + std::fmt::Display + Serialize;

    fn mvc_id(&self) -> Self::Id;
    fn mvc_label(&self) -> String;
}

#[async_trait]
pub trait MvcViewDetail<Entity: MvcEntity>: Sized + Serialize + Send {
    async fn load_detail(
        db: &DatabaseConnection,
        id: Entity::PrimaryKeyType,
    ) -> Result<Self, ApiError>;
}

#[async_trait]
pub trait MvcViewList<Entity: MvcEntity>: Sized + Serialize + Send {
    type ListTemplate: crate::askama::Template + Send;

    async fn load_page(
        db: &DatabaseConnection,
        page: u64,
        page_size: u64,
    ) -> Result<Page<Self>, ApiError>;

    async fn load_list_template(
        db: &DatabaseConnection,
        page: u64,
        page_size: u64,
    ) -> Result<Self::ListTemplate, HtmlError>;
}

#[async_trait]
pub trait MvcListView<Entity: MvcEntity>: Sized + crate::askama::Template + Send {
    type Row: MvcViewList<Entity>;

    fn from_page(page: Page<Self::Row>) -> Self;

    async fn load_list_view(
        db: &DatabaseConnection,
        page: u64,
        page_size: u64,
    ) -> Result<Self, HtmlError> {
        let page = <Self::Row as MvcViewList<Entity>>::load_page(db, page, page_size).await?;
        Ok(Self::from_page(page))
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

    async fn load_editor(
        db: &DatabaseConnection,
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
    async fn load_page(
        db: &DatabaseConnection,
        id: Entity::PrimaryKeyType,
    ) -> Result<Self, HtmlError>;
}
