use mvc::askama::Template;
use mvc::prelude::*;
use mvc::sea_orm::entity::prelude::*;
use mvc::serde::{Deserialize, Serialize};

pub mod categories {
    use super::*;

    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Serialize, DeriveEntityModel)]
    #[sea_orm(table_name = "categories")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: u32,
        pub name: String,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod tags {
    use super::*;

    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Serialize, DeriveEntityModel)]
    #[sea_orm(table_name = "tags")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: u32,
        pub name: String,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod widget_tags {
    use super::*;
    use crate::widgets;

    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "widget_tags")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub widget_id: u32,
        #[sea_orm(primary_key)]
        pub tag_id: u32,
        #[sea_orm(belongs_to, from = "widget_id", to = "id")]
        pub widget: BelongsTo<widgets::Entity>,
        #[sea_orm(belongs_to, from = "tag_id", to = "id")]
        pub tag: BelongsTo<tags::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod widgets {
    use super::*;
    use crate::{categories, tags};

    #[mvc(
        prefix = "/widgets",
        api_prefix = "/api/widgets",
        editors(default),
        views(detail, row, list),
        routes(
            list(view = list),
            show(view = detail),
            create(dto = CreateWidgetDto, check = validate_create),
            edit(editor = default, check = validate_edit),
            custom(path = "/<id>/review", page = WidgetReviewPage)
        )
    )]
    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "widgets")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: u32,
        #[mvc(label = "name")]
        pub name: String,
        pub category_id: u32,
        #[sea_orm(belongs_to, from = "category_id", to = "id")]
        #[mvc(label = "name")]
        pub category: BelongsTo<categories::Entity>,
        #[sea_orm(has_many, via = "widget_tags")]
        #[mvc(label = "name")]
        pub tags: HasMany<tags::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}

    #[derive(Debug, Serialize, MvcView, Template)]
    #[template(source = "{{ name }}", ext = "html")]
    #[mvc_view(model = Model)]
    pub struct WidgetDetailView {
        pub id: u32,
        pub name: String,
        pub category: categories::Model,
        pub tags: Vec<tags::Model>,
    }

    #[derive(Debug, Serialize, MvcView)]
    #[mvc_view(model = Model)]
    pub struct WidgetRowView {
        pub id: u32,
        pub name: String,
    }

    #[derive(Serialize, MvcListView, Template)]
    #[template(source = "{{ page.total_items }}", ext = "html")]
    #[mvc_list(model = Model, row = WidgetRowView)]
    pub struct WidgetListView {
        pub page: Page<WidgetRowView>,
    }

    #[derive(MvcEditor, Template)]
    #[template(source = "{{ name.name }}", ext = "html")]
    #[mvc_editor(model = Model)]
    pub struct WidgetEditor {
        pub id: u32,
        pub name: Editable<String>,
        pub category: RelationPicker<u32>,
        pub tags: RelationPicker<u32, true>,
    }

    #[derive(Deserialize, MvcCreateDto)]
    #[mvc_create(model = Model)]
    pub struct CreateWidgetDto {
        pub name: String,
        pub category_id: u32,
        pub tag_ids: Vec<u32>,
    }

    #[derive(Template)]
    #[template(source = "{{ id }}", ext = "html")]
    pub struct WidgetReviewPage {
        pub id: u32,
    }

    #[async_trait]
    impl MvcCustomPage<Entity> for WidgetReviewPage {
        type Context = ();

        async fn load_page(
            _db: &DatabaseConnection,
            _context: &Self::Context,
            id: <Entity as MvcEntity>::PrimaryKeyType,
        ) -> Result<Self, HtmlError> {
            Ok(Self { id })
        }
    }

    #[async_trait]
    impl MvcDtoCheck<DatabaseConnection> for CreateWidgetDto {
        async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
            Ok(())
        }
    }

    #[async_trait]
    impl MvcDtoCheck<DatabaseConnection> for WidgetEditorDto {
        async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
            Ok(())
        }
    }

    async fn validate_create(
        _dto: &CreateWidgetDto,
        _db: &DatabaseConnection,
    ) -> Result<(), ValidationErrors> {
        Ok(())
    }

    async fn validate_edit(
        _dto: &WidgetEditorDto,
        _db: &DatabaseConnection,
    ) -> Result<(), ValidationErrors> {
        Ok(())
    }
}

#[test]
fn u32_ids_are_supported_across_views_editors_and_routes() {
    assert!(
        mvc::inventory::iter::<mvc::RouteBundle>().any(|bundle| bundle.frontend_base == "/widgets")
    );
}

#[test]
fn editor_dto_relation_fields_match_create_dto() {
    let dto: widgets::WidgetEditorDto =
        mvc::serde_json::from_str(r#"{"name":"Widget","category_id":1,"tag_ids":[1,2]}"#).unwrap();

    assert!(matches!(dto.name, Patch::Set(name) if name == "Widget"));
    assert!(matches!(dto.category_id, Patch::Set(1)));
    assert!(matches!(dto.tag_ids, Patch::Set(ids) if ids == vec![1, 2]));
}
