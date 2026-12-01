use mvc::askama::Template;
use mvc::prelude::*;
use mvc::sea_orm::entity::prelude::*;
use mvc::serde::{Deserialize, Serialize};

pub mod tags {
    use super::*;

    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Serialize, DeriveEntityModel)]
    #[serde(crate = "mvc::serde")]
    #[sea_orm(table_name = "tags")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i32,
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
        pub tag_id: i32,
        #[sea_orm(belongs_to, from = "book_id", to = "id")]
        pub book: BelongsTo<books::Entity>,
        #[sea_orm(belongs_to, from = "tag_id", to = "id")]
        pub tag: BelongsTo<tags::Entity>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod authors {
    use super::*;
    #[mvc(
        prefix = "/authors",
        api_prefix = "/api/authors",
        views(detail(fields = [id, name]), row(fields = [id, name]), list),
        routes(list(view = list), show(view = detail))
    )]
    #[mvc::sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Serialize, DeriveEntityModel)]
    #[serde(crate = "mvc::serde")]
    #[sea_orm(table_name = "authors")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i32,
        #[mvc(label = "name")]
        pub name: String,
    }

    impl ActiveModelBehavior for ActiveModel {}

    #[derive(Debug, Serialize, MvcView, Template)]
    #[template(source = "{{ name }}", ext = "html")]
    #[mvc_view(model = Model)]
    pub struct AuthorDetailView {
        pub id: i32,
        pub name: String,
    }

    #[derive(Debug, Serialize, MvcView, Template)]
    #[template(source = "{{ name }}", ext = "html")]
    #[mvc_view(model = Model)]
    pub struct AuthorRowView {
        pub id: i32,
        pub name: String,
    }

    #[derive(Serialize, MvcListView, Template)]
    #[template(source = "{{ page.total_items }}", ext = "html")]
    #[mvc_list(model = Model, row = AuthorRowView)]
    pub struct AuthorListView {
        pub page: Page<AuthorRowView>,
    }
}

pub mod books {
    use super::*;
    use crate::{authors, tags};

    #[mvc(
        prefix = "/books",
        api_prefix = "/api/books",
        editors(default(fields = [title, author])),
        views(detail(fields = [id, title, author]), row(fields = [id, title]), list),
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
        pub author_id: i32,
        #[sea_orm(belongs_to, from = "author_id", to = "id")]
        pub author: BelongsTo<authors::Entity>,
        #[sea_orm(has_many, via = "book_tags")]
        #[mvc(label = "name", page_size = 10)]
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

    #[derive(Debug, Serialize, MvcView, Template)]
    #[template(source = "{{ title }}", ext = "html")]
    #[mvc_view(model = Model)]
    pub struct BookRowView {
        pub id: i32,
        pub title: String,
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
        pub author: RelationPicker<i32>,
        pub tags: RelationPicker<i32, true>,
    }

    #[derive(Deserialize, MvcCreateDto)]
    #[mvc_create(model = Model)]
    pub struct CreateBookDto {
        pub title: String,
        pub author_id: i32,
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
fn sea_orm2_relations_are_registered() {
    assert!(
        mvc::inventory::iter::<mvc::RouteBundle>().any(|bundle| bundle.frontend_base == "/books")
    );
    assert!(
        mvc::inventory::iter::<mvc::RouteBundle>().any(|bundle| bundle.frontend_base == "/authors")
    );
}
