use rocket::{Build, Rocket, Route};

pub struct RouteBundle {
    pub frontend_base: &'static str,
    pub frontend_routes: fn() -> Vec<Route>,
    pub api_base: &'static str,
    pub api_routes: fn() -> Vec<Route>,
}

inventory::collect!(RouteBundle);

pub fn mount_all(mut rocket: Rocket<Build>) -> Rocket<Build> {
    for bundle in inventory::iter::<RouteBundle> {
        rocket = rocket
            .mount(bundle.frontend_base, (bundle.frontend_routes)())
            .mount(bundle.api_base, (bundle.api_routes)());
    }
    rocket
}
