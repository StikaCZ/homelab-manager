//! The web version's entry point (see src/web.rs).

#[tokio::main]
async fn main() {
    homelab_manager_lib::web::serve().await;
}
