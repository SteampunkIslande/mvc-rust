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
        custom(path = "/<id>/review", page = ArticleReviewPage)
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
    type Context = ();

    async fn load_page(
        _db: &DatabaseConnection,
        _context: &Self::Context,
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

#[derive(Deserialize)]
struct PatchPayload {
    #[serde(default)]
    title: Patch<String>,
}

#[test]
fn patch_deserialization_distinguishes_missing_null_and_value() {
    let missing: PatchPayload = mvc::serde_json::from_str("{}").unwrap();
    assert!(matches!(missing.title, Patch::Unchanged));

    let null: PatchPayload = mvc::serde_json::from_str(r#"{"title":null}"#).unwrap();
    assert!(matches!(null.title, Patch::Null));

    let value: PatchPayload = mvc::serde_json::from_str(r#"{"title":"updated"}"#).unwrap();
    assert!(matches!(value.title, Patch::Set(title) if title == "updated"));
}

#[test]
fn patch_converts_to_nullable_and_required_active_values() {
    use mvc::sea_orm::ActiveValue;

    let unchanged: ActiveValue<String> = Patch::Unchanged.into_active_value("title").unwrap();
    assert!(matches!(unchanged, ActiveValue::NotSet));

    let set: ActiveValue<String> = Patch::Set("updated".to_owned())
        .into_active_value("title")
        .unwrap();
    assert!(matches!(set, ActiveValue::Set(title) if title == "updated"));

    let null: ActiveValue<Option<String>> = Patch::<String>::Null
        .into_active_value("optional_title")
        .unwrap();
    assert!(matches!(null, ActiveValue::Set(None)));

    assert!(
        <Patch<String> as IntoActiveValue<String>>::into_active_value(Patch::Null, "title",)
            .is_err()
    );
}

#[test]
fn editable_input_escapes_untrusted_content() {
    let input = Editable::new(
        "title",
        "text",
        "string",
        "<script>alert(1)</script>".to_owned(),
    );
    let rendered = input.render().unwrap();

    assert!(rendered.contains("&#60;script&#62;"));
    assert!(!rendered.contains("<script>"));
}

#[test]
fn mvc_routes_are_registered() {
    assert!(mvc::inventory::iter::<mvc::RouteBundle>()
        .any(|bundle| bundle.frontend_base == "/articles"));
}

#[test]
fn custom_route_is_registered_in_frontend_bundle() {
    let bundle = mvc::inventory::iter::<mvc::RouteBundle>()
        .find(|bundle| bundle.frontend_base == "/articles")
        .expect("bundle /articles introuvable");
    let uris: Vec<String> = (bundle.frontend_routes)()
        .iter()
        .map(|route| route.uri.to_string())
        .collect();

    assert!(uris.iter().any(|uri| uri == "/<id>/review"));
    assert!(uris.iter().any(|uri| uri == "/<id>/edit"));
}

#[test]
fn relation_picker_clamps_invalid_page_sizes() {
    let select = RelationPicker::<i32, true>::new(
        "categories",
        "category_ids",
        "int",
        "/articles/1/edit/lookup/categories".to_owned(),
        String::new(),
        0,
        0,
        0,
        Vec::new(),
        Vec::new(),
    );

    assert_eq!(select.page, 1);
    assert_eq!(select.page_size, 1);
    assert_eq!(select.page_count, 1);
}

#[test]
fn widgets_emit_the_same_field_names_as_create_dtos() {
    let input = Editable::new("title", "text", "string", "Hello".to_owned());
    let rendered = input.render().unwrap();
    assert!(rendered.contains(r#"data-mvc-field="title""#), "{rendered}");
    assert!(!rendered.contains("title_after"));

    let combo = RelationPicker::<i32>::new(
        "author_id",
        "author_id",
        "int",
        "/articles/1/edit/lookup/author".to_owned(),
        String::new(),
        1,
        20,
        1,
        vec![3],
        vec![SelectOption {
            value: 3,
            label: "Ada".to_owned(),
            selected: true,
        }],
    );
    let rendered = combo.render().unwrap();
    assert!(
        rendered.contains(r#"data-mvc-field="author_id""#),
        "{rendered}"
    );
    assert!(!rendered.contains("author_id_after"));

    let select = RelationPicker::<i32, true>::new(
        "categories",
        "category_ids",
        "int",
        "/articles/1/edit/lookup/categories".to_owned(),
        String::new(),
        1,
        20,
        2,
        vec![2],
        Vec::new(),
    );
    let rendered = select.render().unwrap();
    assert!(rendered.contains(r#"data-mvc-field="category_ids""#));
    assert!(!rendered.contains("categories_after"));
}

#[test]
fn editor_dto_uses_the_same_field_names_as_create_dto() {
    let editor: ArticleEditorDto = mvc::serde_json::from_str(r#"{"title":"Hello"}"#).unwrap();
    assert!(matches!(editor.title, Patch::Set(title) if title == "Hello"));

    let create: CreateArticleDto = mvc::serde_json::from_str(r#"{"title":"Hello"}"#).unwrap();
    assert_eq!(create.title, "Hello");
}

#[test]
fn list_page_view_uses_its_own_template() {
    let page = Page {
        items: vec![ArticleRowView {
            id: 1,
            title: "Hello".to_owned(),
        }],
        page: 1,
        page_size: 20,
        total_items: 1,
        total_pages: 1,
        query: String::new(),
    };
    let view = <ArticleListView as MvcListView<Entity>>::from_page(page, &(), &mvc::EmptyFilter);
    let rendered = view.render().unwrap();

    assert_eq!(rendered, "1");
}

#[test]
fn generated_list_template_escapes_serialized_content() {
    let template = ArticleDetailViewList {
        page: Page {
            items: vec![ArticleDetailView {
                id: 1,
                title: "<script>alert(1)</script>".to_owned(),
            }],
            page: 1,
            page_size: 20,
            total_items: 1,
            total_pages: 1,
            query: String::new(),
        },
    };
    let rendered = template.render().unwrap();

    assert!(rendered.contains("&lt;script&gt;"));
    assert!(!rendered.contains("<script>"));
}
