# Pages personnalisées

Trois manières d'ajouter une route HTML spécifique (écran de relecture, tableau de bord) sans écrire de requête SQL dans les handlers.
Les handlers ne consomment que les contrats exposés par les modèles : `load_detail`, `load_page`, `load_editor`, `load_list_view`, `load_list_template`.

## Choisir une option

| Besoin                                                              | Option                                 |
| ------------------------------------------------------------------- | -------------------------------------- |
| Assembler plusieurs vues/éditeurs d'un même modèle sur une page     | 1 : composition dans un handler Rocket |
| Garder toutes les routes d'un modèle dans son `#[mvc(routes(...))]` | 2 : `custom(...)`                      |
| Page transversale qui agrège plusieurs modèles                      | 3 : module `pages/`                    |

---

|                          | Option 1                                       | Option 2                      | Option 3                                                  |
| ------------------------ | ---------------------------------------------- | ----------------------------- | --------------------------------------------------------- |
| Où est déclarée la route | Handler `#[get]` écrit à la main               | `#[mvc(routes(custom(...)))]` | Handler `#[get]` dans `pages/`                            |
| Enregistrement           | `mvc::inventory::submit!` dans le même fichier | Généré par la macro           | `mvc::inventory::submit!` dans le même fichier            |
| Paramètre `<id>`         | Libre                                          | Obligatoire                   | Aucun en général                                          |
| Contrôlée par ast-grep   | Oui (`submit!` obligatoire)                    | Par construction              | Oui pour `submit!` ; la règle « pas de SQL » ne l'est pas |

## Option 1 : composition dans un handler Rocket

Un handler écrit à la main charge plusieurs contrats existants et les passe à un template.

```rust
// app/src/models/article.rs
use askama::Template;
use mvc::prelude::*;
use rocket::{get, routes};

#[derive(Template)]
#[template(path = "articles/review_workspace.html")]
pub struct ArticleReviewPage {
    pub article: ArticleDetailView,
    pub quick_publish: ArticleQuickPublishEditor,
    pub all_categories: Page<super::category::CategoryRowView>,
}

#[get("/<id>/review")]
pub async fn article_review_html(
    db: &rocket::State<mvc::sea_orm::DatabaseConnection>,
    id: i32,
) -> Result<rocket::response::content::RawHtml<String>, HtmlError> {
    let conn = db.inner();
    let (article, quick_publish, all_categories) = rocket::tokio::try_join!(
        async { ArticleDetailView::load_detail(conn, id).await.map_err(HtmlError::from) },
        ArticleQuickPublishEditor::load_editor(conn, id),
        async {
            super::category::CategoryRowView::load_page(conn, 1, 100)
                .await
                .map_err(HtmlError::from)
        },
    )?;
    HtmlError::render(ArticleReviewPage {
        article,
        quick_publish,
        all_categories,
    })
}

// Ce qui aurait été généré automatiquement si la route avait été décrite via l'attribut #[mvc(routes(custom(...)))]
mvc::inventory::submit! {
    mvc::RouteBundle {
        frontend_base: "/articles",
        frontend_routes: || routes![article_review_html],
        api_base: "/api/articles",
        api_routes: Vec::new,
    }
}
```

Points d'attention :

- `mvc::inventory::submit!` est obligatoire dans le fichier du handler. Sans lui, la route n'est jamais montée par `mvc::mount_all` et répond 404.
- Le bloc `submit!` appelle `routes![...]` : importer `routes` et y lister chaque handler du fichier.
- `rocket::tokio` remplace `tokio` : le crate `mvc` ne dépend pas directement de tokio.
- Le formulaire du template poste vers les routes API existantes (`POST /api/articles/<id>/edit/quick_publish`), avec leur `check`.

Règles ast-grep associées : `mvc-route-handler-requires-inventory-submit` et `mvc-inventory-submit-complete-bundle` (voir plus bas).

## Option 2 : `custom(...)` dans `#[mvc(routes(...))]`

Toutes les routes d'un modèle sont déclarées au même endroit. La macro génère le handler Rocket et l'ajoute au `RouteBundle`, et la page implémente le trait `MvcCustomPage<Entity>`.

Déclaration :

```rust
#[mvc(
    prefix = "/articles",
    api_prefix = "/api/articles",
    editors(default(fields = [title]), quick_publish(fields = [title])),
    views(detail(fields = [id, title])),
    routes(
        show(view = detail),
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
```

Implémentation de la page, dans le même module que le `#[mvc]`.
`ArticleDetailView` et `ArticleQuickPublishEditor` sont les types générés à partir des vues et éditeurs déclarés ci-dessus (voir `src/main.rs` pour leur forme) :

```rust
#[derive(Template)]
#[template(path = "articles/review_workspace.html")]
pub struct ArticleReviewPage {
    pub article: ArticleDetailView,
    pub quick_publish: ArticleQuickPublishEditor,
}

#[async_trait]
impl MvcCustomPage<Entity> for ArticleReviewPage {
    async fn load_page(
        db: &DatabaseConnection,
        id: <Entity as MvcEntity>::PrimaryKeyType,
    ) -> Result<Self, HtmlError> {
        let (article, quick_publish) = rocket::tokio::try_join!(
            async { ArticleDetailView::load_detail(db, id.clone()).await.map_err(HtmlError::from) },
            ArticleQuickPublishEditor::load_editor(db, id.clone()),
        )?;
        Ok(Self { article, quick_publish })
    }
}
```

Contrat de la macro :

- Le chemin doit commencer par `/` et contenir exactement un paramètre, `<id>`. Tout autre chemin échoue à la compilation.
- La route est GET, frontend uniquement (aucune route API générée). Le handler généré s'appelle `custom_<index>_html`, `index` étant la position dans `routes(...)`.
- `page` est résolu relativement au module du modèle (`super::`). Un chemin commençant par `crate`, `self`, `super` ou `::` est utilisé tel quel.
- La page doit implémenter `askama::Template`, `Send` et `MvcCustomPage<Entity>`. Le trait est exporté par `mvc::prelude::*`.
- Le trait est une méthode `load_page(db, id)` qui retourne `Result<Self, HtmlError>`, comme `MvcEditor::load_editor`.
- Le chemin final est `/articles/<id>/review`.

Aucune règle ast-grep n'est nécessaire pour cette option : le handler et son enregistrement sont générés.

## Option 3 : vue agrégée multi-modèles

Pour une page sans modèle propriétaire (ex. `GET /editorial`), isolez-la dans `app/src/pages/` et chargez chaque bloc de données via les contrats des modèles concernés.

```rust
// app/src/pages/editorial.rs
use askama::Template;
use mvc::prelude::*;
use rocket::{get, routes};

#[derive(Template)]
#[template(path = "editorial/overview.html")]
pub struct EditorialOverviewPage {
    pub recent_articles: Page<super::article::ArticleRowView>,
    pub authors: Page<super::author::AuthorRowView>,
    pub categories: Page<super::category::CategoryRowView>,
}

impl EditorialOverviewPage {
    pub async fn load(db: &mvc::sea_orm::DatabaseConnection) -> Result<Self, HtmlError> {
        let (recent_articles, authors, categories) = rocket::tokio::try_join!(
            <super::article::ArticleRowView as MvcViewList<super::article::Entity>>::load_page(db, 1, 10),
            <super::author::AuthorRowView as MvcViewList<super::author::Entity>>::load_page(db, 1, 10),
            <super::category::CategoryRowView as MvcViewList<super::category::Entity>>::load_page(db, 1, 10),
        )?;
        Ok(Self { recent_articles, authors, categories })
    }
}

#[get("/")]
pub async fn overview_html(
    db: &rocket::State<mvc::sea_orm::DatabaseConnection>,
) -> Result<rocket::response::content::RawHtml<String>, HtmlError> {
    HtmlError::render(EditorialOverviewPage::load(db.inner()).await?)
}

mvc::inventory::submit! {
    mvc::RouteBundle {
        frontend_base: "/editorial",
        frontend_routes: || routes![overview_html],
        api_base: "/api/editorial",
        api_routes: Vec::new,
    }
}
```

Points d'attention :

- Les `try_join!` ont tous le même type d'erreur (`ApiError`), converti ensuite en `HtmlError` par `?`.
- Les données viennent uniquement des `load_page` / `load_detail` / `load_editor` des modèles. Si une relation change dans `article.rs`, toutes les pages qui l'utilisent en profitent.
- `mvc::inventory::submit!` reste obligatoire, comme pour l'option 1 ; la règle `mvc-route-handler-requires-inventory-submit` s'applique donc aussi ici.
- Convention à respecter en revue : `pages/` n'importe ni `sea_orm::QueryFilter`, ni `ColumnTrait`, ni `Column`, et n'appelle pas `Entity::find()`. Cette règle n'est pas imposée par ast-grep : une requête peut transiter par n'importe quel helper, donc une interdiction syntaxique serait partielle.

## Tests

- `tests/macros.rs` : la route `custom(...)` est enregistrée dans le `RouteBundle` de `/articles` (`custom_route_is_registered_in_frontend_bundle`).
- `cargo test --workspace` doit passer
