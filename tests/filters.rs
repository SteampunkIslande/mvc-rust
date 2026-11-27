use mvc::askama::Template;
use mvc::prelude::*;
use mvc::sea_orm::entity::prelude::*;
use mvc::sea_orm::{ColumnTrait, QueryFilter, Select};
use mvc::serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArticleFilters {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_views: Option<i32>,
}

impl MvcFilter for ArticleFilters {
    fn from_query(query: Option<&str>) -> Result<Self, ApiError> {
        mvc::filter_from_query(query)
    }

    fn to_query(&self) -> String {
        mvc::filter_to_query(self)
    }
}

#[mvc(
    prefix = "/filtered-articles",
    api_prefix = "/api/filtered-articles",
    views(row(fields = [id, title, status]), list),
    routes(list(view = list, filters = ArticleFilters))
)]
#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "filtered_articles")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub title: String,
    pub status: String,
    pub views: i32,
}

impl ActiveModelBehavior for ActiveModel {}

#[derive(Debug, Serialize, MvcView)]
#[mvc_view(model = Model, filter = ArticleFilters, filter_with = apply_article_filters)]
pub struct FilteredArticleRowView {
    pub id: i32,
    pub title: String,
    pub status: String,
}

fn apply_article_filters(mut query: Select<Entity>, filter: &ArticleFilters) -> Select<Entity> {
    if let Some(status) = &filter.status {
        query = query.filter(Column::Status.eq(status));
    }
    if let Some(min_views) = filter.min_views {
        query = query.filter(Column::Views.gte(min_views));
    }
    query
}

#[derive(Serialize, MvcListView, Template)]
#[template(source = "{{ page.total_items }}", ext = "html")]
#[mvc_list(model = Model, row = FilteredArticleRowView)]
pub struct FilteredArticleListView {
    pub page: Page<FilteredArticleRowView>,
}

#[test]
fn filters_are_parsed_without_pagination_and_serialized_back() {
    let filters =
        ArticleFilters::from_query(Some("page=2&per_page=50&status=published&min_views=10"))
            .expect("filters");
    assert_eq!(filters.status.as_deref(), Some("published"));
    assert_eq!(filters.min_views, Some(10));

    let query = filters.to_query();
    assert!(query.contains("status=published"));
    assert!(query.contains("min_views=10"));
    assert!(!query.contains("page="));
    assert!(!query.contains("per_page="));
}

#[test]
fn pagination_links_keep_filters_and_json_omits_query() {
    let page = Page {
        items: Vec::<FilteredArticleRowView>::new(),
        page: 2,
        page_size: 20,
        total_items: 0,
        total_pages: 1,
        query: "status=published".to_owned(),
    };
    assert_eq!(page.page_url(3), "?status=published&page=3");

    let json = mvc::serde_json::to_value(&page).expect("json");
    assert!(json.get("query").is_none());
}

#[test]
fn filtered_routes_are_registered() {
    let bundle = mvc::inventory::iter::<mvc::RouteBundle>()
        .find(|bundle| bundle.frontend_base == "/filtered-articles")
        .expect("bundle");
    let uris: Vec<String> = (bundle.frontend_routes)()
        .iter()
        .map(|route| route.uri.to_string())
        .collect();
    assert!(uris.iter().any(|uri| uri.starts_with('/')));
}
