use mvc::askama::Template;
use mvc::prelude::*;
use mvc::sea_orm::entity::prelude::*;
use mvc::sea_orm::DatabaseConnection;
use mvc::serde::Serialize;

#[derive(Clone)]
pub struct Actor {
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageActor {
    pub name: String,
}

impl MvcContextValue<Actor> for PageActor {
    fn from_context(context: &Actor) -> Self {
        Self {
            name: context.name.clone(),
        }
    }
}

#[mvc(prefix = "/context-items", api_prefix = "/api/context-items")]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "context_items")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u32,
    pub name: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

#[derive(Debug, Serialize, MvcView, Template)]
#[template(source = "{{ actor.name }}:{{ name }}", ext = "html")]
#[mvc_view(model = Model, context = Actor)]
pub struct Detail {
    pub id: u32,
    pub name: String,
    #[mvc_context]
    pub actor: PageActor,
}

#[derive(MvcEditor, Template)]
#[template(source = "{{ name.name }}", ext = "html")]
#[mvc_editor(model = Model, context = Actor)]
pub struct Editor {
    pub id: u32,
    #[mvc_context]
    pub actor: PageActor,
    pub name: Editable<String>,
}

#[async_trait]
impl MvcDtoCheck<DatabaseConnection> for EditorDto {
    async fn check(&self, _db: &DatabaseConnection) -> Result<(), ValidationErrors> {
        Ok(())
    }
}

fn assert_detail<T: MvcViewDetail<Entity, Context = Actor>>() {}
fn assert_editor<T: MvcEditor<Entity, Context = Actor>>() {}

#[test]
fn context_fields_are_injected_into_views_and_editors() {
    assert_detail::<Detail>();
    assert_editor::<Editor>();
}
