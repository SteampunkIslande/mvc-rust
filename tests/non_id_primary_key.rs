use mvc::askama::Template;
use mvc::prelude::*;
use mvc::sea_orm::entity::prelude::*;
use mvc::serde::{Deserialize, Serialize};

pub mod authors {
    use super::*;

    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Serialize, DeriveEntityModel)]
    #[serde(crate = "mvc::serde")]
    #[sea_orm(table_name = "authors")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub code: String,
        pub name: String,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod tags {
    use super::*;

    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Serialize, DeriveEntityModel)]
    #[serde(crate = "mvc::serde")]
    #[sea_orm(table_name = "tags")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub code: String,
        pub name: String,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod book_tags {
    use super::*;
    use crate::{books, tags};

    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "book_tags")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub book_id: i32,
        #[sea_orm(primary_key)]
        pub tag_id: String,
        #[sea_orm(belongs_to, from = "book_id", to = "id")]
        pub book: BelongsTo<books::Entity>,
        #[sea_orm(belongs_to, from = "tag_id", to = "code")]
        pub tag: BelongsTo<tags::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod books {
    use super::*;
    use crate::{authors, tags};

    #[mvc(
        prefix = "/books",
        api_prefix = "/api/books",
        editors(default(fields = [title, author, tags])),
        views(detail(fields = [id, title, author, tags]), row(fields = [id, title, author, tags]), list),
        routes(
            list(view = list),
            show(view = detail),
            create(dto = CreateBookDto, check = validate_create),
            edit(editor = default, check = validate_edit)
        )
    )]
    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "books")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i32,
        pub title: String,
        pub author_id: String,
        #[sea_orm(belongs_to, from = "author_id", to = "code")]
        #[mvc(label = "name")]
        pub author: BelongsTo<authors::Entity>,
        #[sea_orm(has_many, via = "book_tags")]
        #[mvc(label = "name")]
        pub tags: HasMany<tags::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}

    #[derive(Debug, Serialize, MvcView, Template)]
    #[template(source = "{{ title }}", ext = "html")]
    #[mvc_view(model = Model)]
    pub struct BookDetailView {
        pub id: i32,
        pub title: String,
        pub author: authors::Model,
        pub tags: Vec<tags::Model>,
    }

    #[derive(Debug, Serialize, MvcView)]
    #[mvc_view(model = Model)]
    pub struct BookRowView {
        pub id: i32,
        pub title: String,
        pub author: authors::Model,
        pub tags: Vec<tags::Model>,
    }

    #[derive(Serialize, MvcListView, Template)]
    #[template(source = "{{ page.total_items }}", ext = "html")]
    #[mvc_list(model = Model, row = BookRowView)]
    pub struct BookListView {
        pub page: Page<BookRowView>,
    }

    #[derive(MvcEditor, Template)]
    #[template(source = "{{ title.name }}", ext = "html")]
    #[mvc_editor(model = Model)]
    pub struct BookEditor {
        pub id: i32,
        pub title: Editable<String>,
        pub author: RelationPicker<String>,
        pub tags: RelationPicker<String, true>,
    }

    #[derive(Deserialize, MvcCreateDto)]
    #[mvc_create(model = Model)]
    pub struct CreateBookDto {
        pub title: String,
        pub author_id: String,
        pub tag_ids: Vec<String>,
    }

    #[async_trait]
    impl MvcDtoCheck<DatabaseConnection> for CreateBookDto {
        async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
            Ok(())
        }
    }

    #[async_trait]
    impl MvcDtoCheck<DatabaseConnection> for BookEditorDto {
        async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
            Ok(())
        }
    }

    async fn validate_create(
        _dto: &CreateBookDto,
        _db: &DatabaseConnection,
    ) -> Result<(), ValidationErrors> {
        Ok(())
    }

    async fn validate_edit(
        _dto: &BookEditorDto,
        _db: &DatabaseConnection,
    ) -> Result<(), ValidationErrors> {
        Ok(())
    }
}

#[test]
fn non_id_related_primary_keys_are_supported() {
    let dto: books::BookEditorDto =
        mvc::serde_json::from_str(r#"{"title":"Book","author_id":"ada","tag_ids":["rust","sql"]}"#)
            .unwrap();

    assert!(matches!(dto.author_id, Patch::Set(code) if code == "ada"));
    assert!(matches!(dto.tag_ids, Patch::Set(ids) if ids == vec!["rust", "sql"]));
}

#[test]
fn lookup_routes_are_registered_for_both_relation_kinds() {
    let bundle = mvc::inventory::iter::<mvc::RouteBundle>()
        .find(|bundle| bundle.frontend_base == "/books")
        .expect("bundle /books introuvable");
    let uris: Vec<String> = (bundle.frontend_routes)()
        .iter()
        .map(|route| route.uri.to_string())
        .collect();

    assert!(
        uris.iter().any(|uri| uri.contains("lookup/author")),
        "{uris:?}"
    );
    assert!(
        uris.iter().any(|uri| uri.contains("lookup/tags")),
        "{uris:?}"
    );
}
