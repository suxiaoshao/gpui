use errors::HttpClientResult;
use foundation::I18n;
use gpui_kit::*;
use std::{fs::create_dir_all, path::PathBuf};
use tracing::{Level, event, level_filters::LevelFilter};
use tracing_subscriber::{Layer, fmt, layer::SubscriberExt, util::SubscriberInitExt};
use workspace::WorkspaceView;

use crate::errors::HttpClientError;

mod errors;
mod foundation;
mod workspace;

static APP_NAME: &str = "top.sushao.http-client";

actions!(http_client, [Quit]);

fn quit(_: &Quit, cx: &mut App) {
    event!(Level::INFO, "quit by action");
    cx.quit();
}

fn init(cx: &mut App) {
    gpui_kit::init(cx);
    gpui_tokio::init(cx);
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.activate(true);
    cx.on_action(quit);
    foundation::i18n::init_i18n(cx);
}

fn get_logs_dir() -> HttpClientResult<PathBuf> {
    #[cfg(target_os = "macos")]
    let path = dirs_next::home_dir()
        .ok_or(HttpClientError::LogFileNotFound)
        .map(|dir| dir.join("Library/Logs").join(APP_NAME));

    #[cfg(not(target_os = "macos"))]
    let path = dirs_next::data_local_dir()
        .ok_or(HttpClientError::LogFileNotFound)
        .map(|dir| dir.join(APP_NAME).join("logs"));

    if let Ok(path) = &path
        && !path.exists()
    {
        create_dir_all(path).map_err(|_| HttpClientError::LogFileNotFound)?;
    }
    path
}

fn main() -> HttpClientResult<()> {
    // tracing
    tracing_subscriber::registry()
        .with(
            fmt::layer()
                .with_timer(fmt::time::LocalTime::rfc_3339())
                .with_writer(
                    std::fs::OpenOptions::new()
                        .append(true)
                        .create(true)
                        .open(get_logs_dir()?.join("data.log"))
                        .map_err(|_| HttpClientError::LogFileNotFound)?,
                )
                .with_filter(LevelFilter::INFO),
        )
        .with(
            fmt::layer()
                .with_timer(fmt::time::LocalTime::rfc_3339())
                .event_format(fmt::format().pretty())
                .with_filter(LevelFilter::INFO),
        )
        .init();

    let span = tracing::info_span!("init");
    let _enter = span.enter();

    let app = gpui_kit::application().with_assets(gpui_kit::assets::Assets);
    app.run(|cx: &mut App| {
        init(cx);
        let title = cx.global::<I18n>().t("app-title");
        let open = gpui_kit::open_window(
            WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                window_background: WindowBackgroundAppearance::Blurred,
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| WorkspaceView::new(window, cx)),
        );
        cx.spawn(async move |_| match open.await {
            Ok(_) => event!(Level::INFO, "window opened"),
            Err(err) => event!(Level::ERROR, error = %err, "failed to open main window"),
        })
        .detach();
    });
    Ok(())
}
