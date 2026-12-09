// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::{io::IsTerminal, net::SocketAddr};

use questhold_server::{AppState, app, auth, config::Config, connect, spawn_scheduler, story};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_ansi(std::io::stdout().is_terminal())
        .init();
    if let Err(err) = run().await {
        tracing::error!("{err}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let mut config = Config::from_env()?;
    let db = connect(&config.database_url)
        .await
        .map_err(|e| format!("database: {e}"))?;
    if let Some(command) = std::env::args().nth(1) {
        return run_command(&db, &command, std::env::args().nth(2)).await;
    }

    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&db)
        .await
        .map_err(|e| e.to_string())?;
    if users == 0 && config.setup_code.is_none() {
        let code = auth::random_code();
        tracing::warn!(setup_code = %code, "no users yet: create the first account with this one-time setup code");
        config.setup_code = Some(code);
    }

    let state = AppState::new(db, config)?;
    story::resume(&state)
        .await
        .map_err(|e| format!("resuming stories: {e}"))?;
    questhold_server::avatar::resume(&state)
        .await
        .map_err(|e| format!("resuming portraits: {e}"))?;
    spawn_scheduler(state.clone());

    let bind = state.config.bind;
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, "questhold-server listening");
    axum::serve(
        listener,
        app(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
    .map_err(|e| e.to_string())
}

/// `questhold-server reset-code <username>`: prints a password-reset code, for example for the
/// server admin, whom party admins cannot reset.
async fn run_command(
    db: &sqlx::SqlitePool,
    command: &str,
    arg: Option<String>,
) -> Result<(), String> {
    let (Some(username), "reset-code") = (arg, command) else {
        return Err(format!(
            "unknown command `{command}`; usage: questhold-server [reset-code <username>]"
        ));
    };
    let mut conn = db.acquire().await.map_err(|e| e.to_string())?;
    let user: Option<String> =
        sqlx::query_scalar("SELECT id FROM users WHERE lower(username) = lower(?)")
            .bind(&username)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;
    let user = user.ok_or_else(|| format!("no user named `{username}`"))?;
    let (code, expires_at) = auth::issue_reset_code(&mut conn, &user, None)
        .await
        .map_err(|e| format!("{e:?}"))?;
    // The operator named the user; repeating the name is not needed (and CodeQL flags it).
    println!("Reset code: {code} (valid until {expires_at})");
    Ok(())
}
