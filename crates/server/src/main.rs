use std::net::SocketAddr;
use std::path::PathBuf;

use clap::Parser;
use maddylab_core::notebook;
use maddylab_core::settings::{self, Settings};

/// Serves MaddyLab's web app and API.
#[derive(Parser)]
#[command(name = "maddylab-server", version)]
struct Args {
    /// Address to listen on. Anything other than loopback exposes your notebooks to the network, protected only by the token.
    #[arg(long, default_value = "127.0.0.1:7477")]
    addr: SocketAddr,
    /// Built web app to serve.
    #[arg(long, default_value = "ui/build")]
    ui: PathBuf,
    /// Notebook library folder. Defaults to $MADDYLAB_HOME (or the older
    /// $STUDYBOT_HOME), else ~/MaddyLab.
    #[arg(long)]
    library: Option<PathBuf>,
    /// Let added links point at this machine or its local network. Leave it off when anyone else can reach the server, directly or through a reverse proxy.
    #[arg(long)]
    allow_private_links: bool,
}

/// Shortest token accepted when anyone else can reach the server.
const MIN_SHARED_TOKEN: usize = 16;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let args = Args::parse();
    let chosen = maddylab_server::token_from_env();
    let token = chosen.clone().unwrap_or_else(maddylab_server::new_token);
    if !args.addr.ip().is_loopback() && token.chars().count() < MIN_SHARED_TOKEN {
        eprintln!(
            "{} (or the older STUDYBOT_TOKEN) must be at least {MIN_SHARED_TOKEN} characters: it is the password for anyone who can reach {}.",
            maddylab_server::TOKEN_ENV,
            args.addr
        );
        std::process::exit(2);
    }
    let ui_dir = args
        .ui
        .join(maddylab_server::UI_SHELL)
        .exists()
        .then_some(args.ui.clone());
    if ui_dir.is_none() {
        eprintln!("No web app at {}; serving the API only.", args.ui.display());
    }
    let settings_path = settings::path();
    let secrets = maddylab_core::secrets::Secrets::os();
    let settings = Settings::load_with(&secrets, &settings_path)
        .map_err(|e| std::io::Error::other(format!("{}: {e}", settings_path.display())))?;
    let library = args.library.unwrap_or_else(notebook::library_root);
    let notifications = maddylab_server::notify::Notifications::default();
    maddylab_server::digest::spawn(
        library.clone(),
        settings_path.clone(),
        secrets.clone(),
        notifications.clone(),
    );
    let app = maddylab_server::router(maddylab_server::Config {
        library,
        token: token.clone(),
        ui_dir,
        settings_path,
        settings,
        secrets,
        private_links: args.allow_private_links,
        notifications,
    });
    let listener = tokio::net::TcpListener::bind(args.addr).await?;
    if !args.addr.ip().is_loopback() {
        eprintln!(
            "Listening on {} without TLS. Anyone who can reach it and has the token can read your notebooks.",
            args.addr
        );
    }
    // A chosen token is a password, and logs get collected and shared, so
    // only a token made for this start is printed.
    if chosen.is_some() {
        println!(
            "MaddyLab is running at http://{}/. Sign in with {}.",
            args.addr,
            maddylab_server::TOKEN_ENV
        );
    } else {
        println!("MaddyLab is running at http://{}/#token={token}", args.addr);
    }
    axum::serve(listener, app).await
}
