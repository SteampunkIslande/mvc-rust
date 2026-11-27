use mvc::askama::Template;
use mvc::prelude::*;
use mvc::sea_orm::entity::prelude::*;
use mvc::serde::Serialize;

pub mod form_defs {
    use super::*;

    #[mvc(
        prefix = "/formdefs",
        api_prefix = "/api/formdefs",
        views(row(fields = [id, name]), list),
        routes(list(view = list))
    )]
    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "FormDefs")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
    }

    impl ActiveModelBehavior for ActiveModel {}

    #[derive(Debug, Serialize, MvcView)]
    #[mvc_view(model = Model)]
    pub struct FormDefRowView {
        pub id: i64,
        pub name: String,
    }

    #[derive(Serialize, MvcListView, Template)]
    #[template(source = "{{ page.total_items }}", ext = "html")]
    #[mvc_list(model = Model, row = FormDefRowView)]
    pub struct FormDefListView {
        pub page: Page<FormDefRowView>,
    }
}
