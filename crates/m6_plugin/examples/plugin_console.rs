//! Standalone plugin management console.
//!
//! Loads every plugin under a plugin folder (building from source when needed) and serves the
//! management page at `http://127.0.0.1:8086/plugins`.
//!
//! ```text
//! cargo run -p m6_plugin --example plugin_console -- [PLUGIN_DIR] [PORT]
//! ```

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use m6_plugin::{api, NativeLoader, PluginManager, SourceBuilder};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let root = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("plugins"));
    let port: u16 = args.next().map(|p| p.parse()).transpose()?.unwrap_or(8086);

    let mut manager = PluginManager::new(
        &root,
        NativeLoader::with_source_builds(SourceBuilder::default()),
    )?;
    println!("Loading plugins from {} ...", root.display());
    let report = manager.load_all()?;
    for loaded in &report.loaded {
        println!("  loaded   {loaded}");
    }
    for (id, reason) in &report.failed {
        println!("  failed   {id}: {reason}");
    }

    let app = api::router(Arc::new(RwLock::new(manager)));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    println!("Plugin manager: http://127.0.0.1:{port}/plugins");
    axum::serve(listener, app).await?;
    Ok(())
}
