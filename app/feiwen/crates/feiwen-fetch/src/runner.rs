use std::time::{Duration, Instant};

use async_channel::Sender;
use feiwen_data::{DbConn, FeiwenError};
use reqwest::ClientBuilder;
use tracing::{Level, event};

use crate::{
    fetch::{self, FetchPageError},
    store::service::Novel,
};

use super::{form::FetchRequest, run::FetchMessage};

const PAGE_DELAY: Duration = Duration::from_millis(500);

pub(super) struct Runner {
    request: FetchRequest,
    progress: Sender<FetchMessage>,
    catalog_changed: Sender<()>,
}

impl Runner {
    pub(super) fn new(
        request: FetchRequest,
        progress: Sender<FetchMessage>,
        catalog_changed: Sender<()>,
    ) -> Self {
        Self {
            request,
            progress,
            catalog_changed,
        }
    }

    pub(super) async fn run(self, pool: DbConn, client_builder: ClientBuilder) {
        event!(
            Level::INFO,
            start_page = self.request.start_page,
            end_page = self.request.end_page,
            has_cookie = !self.request.cookie.is_empty(),
            "fetch runner started"
        );
        let mut conn = match pool.get() {
            Ok(conn) => conn,
            Err(err) => {
                self.mark_failed(
                    FetchPageError::new(self.request.start_page, FeiwenError::from(err).into()),
                    None,
                )
                .await;
                return;
            }
        };
        let mut total = match Novel::count(&conn) {
            Ok(total) => total,
            Err(err) => {
                event!(
                    Level::ERROR,
                    error = %err,
                    "failed to count novels before fetch run"
                );
                self.mark_failed(
                    FetchPageError::new(self.request.start_page, err.into()),
                    None,
                )
                .await;
                return;
            }
        };
        event!(Level::INFO, total, "initial novel count loaded");

        let client = match client_builder.build() {
            Ok(client) => client,
            Err(err) => {
                self.mark_failed(
                    FetchPageError::new(self.request.start_page, err.into()),
                    None,
                )
                .await;
                return;
            }
        };
        for page in self.request.start_page..=self.request.end_page {
            if self
                .progress
                .send(FetchMessage::PageStarted(page))
                .await
                .is_err()
            {
                return;
            }
            let started_at = Instant::now();
            let novels =
                match fetch::fetch_page(&self.request.url, page, &self.request.cookie, &client)
                    .await
                {
                    Ok(novels) => novels,
                    Err(err) => {
                        event!(
                            Level::ERROR,
                            page,
                            error = %err,
                            elapsed_ms = started_at.elapsed().as_millis(),
                            "failed to fetch page data"
                        );
                        self.mark_failed(
                            FetchPageError::new(page, err),
                            Some(started_at.elapsed().as_millis()),
                        )
                        .await;
                        return;
                    }
                };

            let inserted = novels.len();
            for novel in novels {
                if self.progress.is_closed() {
                    return;
                }
                if let Err(err) = novel.save(&mut conn) {
                    event!(
                        Level::ERROR,
                        page,
                        error = %err,
                        elapsed_ms = started_at.elapsed().as_millis(),
                        "failed to save fetched novel"
                    );
                    self.mark_failed(
                        FetchPageError::new(page, err.into()),
                        Some(started_at.elapsed().as_millis()),
                    )
                    .await;
                    return;
                }
                let _ = self.catalog_changed.try_send(());
            }

            match Novel::count(&conn) {
                Ok(next_total) => total = next_total,
                Err(err) => {
                    event!(
                        Level::ERROR,
                        page,
                        error = %err,
                        elapsed_ms = started_at.elapsed().as_millis(),
                        "failed to count novels after page fetch"
                    );
                    self.mark_failed(
                        FetchPageError::new(page, err.into()),
                        Some(started_at.elapsed().as_millis()),
                    )
                    .await;
                    return;
                }
            }
            if self
                .progress
                .send(FetchMessage::PageSucceeded {
                    page,
                    inserted,
                    total,
                    elapsed_ms: started_at.elapsed().as_millis(),
                })
                .await
                .is_err()
            {
                return;
            }
            if page < self.request.end_page {
                tokio::time::sleep(PAGE_DELAY).await;
            }
        }

        event!(
            Level::INFO,
            start_page = self.request.start_page,
            end_page = self.request.end_page,
            total,
            "fetch runner completed"
        );
        let _ = self.progress.send(FetchMessage::Succeeded).await;
    }

    async fn mark_failed(&self, error: FetchPageError, elapsed_ms: Option<u128>) {
        event!(
            Level::ERROR,
            page = error.page,
            kind = %error.kind,
            message = %error.message,
            "Failed to fetch page"
        );
        let _ = self
            .progress
            .send(FetchMessage::Failed { error, elapsed_ms })
            .await;
    }
}

#[cfg(test)]
mod tests {
    use std::{future::pending, time::Duration};

    use gpui_kit::Task;
    use gpui_operation::Transition;
    use tokio::{io::AsyncWriteExt, net::TcpListener, sync::oneshot, time::timeout};

    use super::{DbConn, FetchMessage, FetchRequest, Runner, fetch};
    use crate::{
        fetch::FetchErrorKind,
        run::{FetchPageLogStatus, FetchRun, FetchStatus},
    };

    #[tokio::test]
    async fn stalled_page_body_marks_the_fetch_failed_at_that_page() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/library", listener.local_addr().unwrap());
        let (partial_body_tx, partial_body_rx) = oneshot::channel();
        let server = tokio::spawn(async move {
            let (mut connection, _) = listener.accept().await.unwrap();
            connection
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 16\r\n\r\n<a")
                .await
                .unwrap();
            partial_body_tx.send(()).unwrap();
            pending::<()>().await;
        });

        let pool = DbConn::builder()
            .max_size(1)
            .build(duckdb::DuckdbConnectionManager::memory().unwrap())
            .unwrap();
        feiwen_data::initialize_schema(&pool.get().unwrap()).unwrap();
        let request = FetchRequest {
            url,
            start_page: 42,
            end_page: 43,
            cookie: String::new(),
        };
        let mut run = FetchRun::default();
        run.transition(FetchMessage::Start {
            request: request.clone(),
            clear_logs: true,
            task: Task::ready(()),
        });
        let (progress_tx, progress_rx) = async_channel::bounded(1);
        let (catalog_tx, _catalog_rx) = async_channel::bounded(1);
        let runner = Runner::new(request, progress_tx, catalog_tx);
        let client = fetch::client_builder(Duration::from_millis(500)).no_proxy();
        let result = timeout(Duration::from_secs(5), async {
            tokio::join!(runner.run(pool, client), async {
                while let Ok(message) = progress_rx.recv().await {
                    run.transition(message);
                }
            });
        })
        .await;
        server.abort();
        result.expect("the request should hit its own deadline");
        partial_body_rx
            .await
            .expect("the server sent a partial body");

        let FetchStatus::Failed(failure) = run.status() else {
            panic!("the fetch must fail after the request times out");
        };
        assert_eq!(failure.kind, FetchErrorKind::Network);
        assert_eq!(run.failed_page(), Some(42));
        assert_eq!(run.logs().len(), 1);
        assert_eq!(run.logs()[0].status, FetchPageLogStatus::Failed);
    }
}
