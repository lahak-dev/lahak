use {{crate_name}}::apps::register_apps;

fn main() -> Result<(), lahak::Error> {
    lahak::run!(register_apps)
}
