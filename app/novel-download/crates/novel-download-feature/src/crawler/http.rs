use std::{future::Future, num::NonZeroU8, time::Duration};

use reqwest::{StatusCode, Url, redirect};

use crate::errors::{HttpCause, HttpProblem};

const ZGZL_HOST: &str = "m.zgzl.net";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
const DEFAULT_ATTEMPTS: NonZeroU8 = NonZeroU8::new(3).expect("three is non-zero");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RetryPolicy {
    max_attempts: NonZeroU8,
    delay: Duration,
}

impl RetryPolicy {
    pub(crate) const fn new(max_attempts: NonZeroU8, delay: Duration) -> Self {
        Self {
            max_attempts,
            delay,
        }
    }

    const fn standard() -> Self {
        Self::new(DEFAULT_ATTEMPTS, Duration::from_secs(1))
    }
}

#[derive(Clone, Debug)]
pub(crate) struct HttpClient {
    client: reqwest::Client,
    retry: RetryPolicy,
}

impl HttpClient {
    pub(crate) fn new() -> Result<Self, HttpProblem> {
        let client = client_builder(REQUEST_TIMEOUT)
            .build()
            .map_err(|source| HttpProblem::new(root_url(), 1, source.into()))?;

        Ok(Self {
            client,
            retry: RetryPolicy::standard(),
        })
    }

    pub(crate) async fn get_text(&self, url: &Url) -> Result<String, HttpProblem> {
        let client = self.client.clone();
        let request_url = url.clone();
        let result = retry_with(
            self.retry,
            |cause| matches!(cause, HttpCause::Request(error) if is_transient_http_error(error)),
            move || {
                let client = client.clone();
                let url = request_url.clone();
                async move {
                    let response = client.get(url).send().await?.error_for_status()?;
                    read_text(response).await
                }
            },
            |delay| async move {
                smol::Timer::after(delay).await;
            },
        )
        .await;

        result.map_err(|failure| HttpProblem::new(url.clone(), failure.attempts, failure.error))
    }
}

fn client_builder(request_timeout: Duration) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(request_timeout)
        .redirect(redirect_policy())
}

async fn read_text(mut response: reqwest::Response) -> Result<String, HttpCause> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_BODY_BYTES as u64)
    {
        return Err(HttpCause::BodyTooLarge(MAX_BODY_BYTES));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > MAX_BODY_BYTES - bytes.len() {
            return Err(HttpCause::BodyTooLarge(MAX_BODY_BYTES));
        }
        bytes.extend_from_slice(&chunk);
    }
    // Decode the bounded body with reqwest's existing charset and BOM handling.
    let (parts, _) = http::Response::<reqwest::Body>::from(response).into_parts();
    let body = reqwest::Response::from(http::Response::from_parts(parts, bytes))
        .text()
        .await?;
    Ok(body)
}

fn redirect_policy() -> redirect::Policy {
    redirect_policy_for(is_allowed_redirect_target)
}

fn redirect_policy_for(
    is_allowed_target: impl Fn(&Url) -> bool + Send + Sync + 'static,
) -> redirect::Policy {
    let default_policy = redirect::Policy::default();
    redirect::Policy::custom(move |attempt| {
        if is_allowed_target(attempt.url()) {
            default_policy.redirect(attempt)
        } else {
            attempt.error("redirect target must remain https://m.zgzl.net")
        }
    })
}

fn is_allowed_redirect_target(target: &Url) -> bool {
    target.scheme() == "https" && target.host_str() == Some(ZGZL_HOST)
}

#[derive(Debug)]
struct RetryFailure<E> {
    attempts: u8,
    error: E,
}

async fn retry_with<T, E, Attempt, AttemptFuture, Sleep, SleepFuture>(
    policy: RetryPolicy,
    should_retry: impl Fn(&E) -> bool,
    mut attempt: Attempt,
    mut sleep: Sleep,
) -> Result<T, RetryFailure<E>>
where
    Attempt: FnMut() -> AttemptFuture,
    AttemptFuture: Future<Output = Result<T, E>>,
    Sleep: FnMut(Duration) -> SleepFuture,
    SleepFuture: Future<Output = ()>,
{
    for attempt_number in 1..=policy.max_attempts.get() {
        match attempt().await {
            Ok(value) => return Ok(value),
            Err(error) if attempt_number < policy.max_attempts.get() && should_retry(&error) => {
                sleep(policy.delay).await;
            }
            Err(error) => {
                return Err(RetryFailure {
                    attempts: attempt_number,
                    error,
                });
            }
        }
    }

    unreachable!("a non-zero retry policy always executes at least one attempt")
}

fn is_transient_http_error(error: &reqwest::Error) -> bool {
    error.is_timeout()
        || error.is_connect()
        || error.is_body()
        || error.status().is_some_and(is_transient_status)
}

fn is_transient_status(status: StatusCode) -> bool {
    status == StatusCode::REQUEST_TIMEOUT
        || status == StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
}

fn root_url() -> Url {
    Url::parse("https://m.zgzl.net/").expect("fixed HTTPS URL is valid")
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;
    use std::{cell::Cell, num::NonZeroU8, rc::Rc, time::Duration};

    use reqwest::{StatusCode, Url};

    use super::{
        HttpCause, HttpClient, RetryPolicy, client_builder, is_allowed_redirect_target,
        is_transient_status, retry_with,
    };

    #[tokio::test]
    async fn stalled_response_retries_until_the_default_attempt_limit() {
        let server = http_client_test_server::TestServer::spawn().await.unwrap();
        let url = server
            .respond_url(&http_client_test_server::RespondSpec {
                delay_before_headers_ms: 5_000,
                ..Default::default()
            })
            .unwrap()
            .parse()
            .unwrap();
        let client = HttpClient {
            client: client_builder(Duration::from_millis(200))
                .no_proxy()
                .build()
                .unwrap(),
            retry: RetryPolicy::standard(),
        };
        let problem = tokio::time::timeout(Duration::from_secs(5), client.get_text(&url))
            .await
            .expect("the download should reach its own retry limit")
            .unwrap_err();
        assert!(
            problem
                .to_string()
                .starts_with("HTTP request failed after 3 attempt(s)")
        );
        assert!(matches!(
            problem.source().and_then(|source| source.downcast_ref::<HttpCause>()),
            Some(HttpCause::Request(error)) if error.is_timeout()
        ));
    }

    #[test]
    fn retry_sleeps_only_between_transient_failures() {
        smol::block_on(async {
            let attempts = Rc::new(Cell::new(0));
            let sleeps = Rc::new(Cell::new(0));
            let attempts_for_closure = attempts.clone();
            let sleeps_for_closure = sleeps.clone();
            let policy = RetryPolicy::new(NonZeroU8::new(3).unwrap(), Duration::from_secs(1));

            let result = retry_with(
                policy,
                |_| true,
                move || {
                    let attempt = attempts_for_closure.get() + 1;
                    attempts_for_closure.set(attempt);
                    async move {
                        if attempt == 3 {
                            Ok::<_, &'static str>("done")
                        } else {
                            Err("transient")
                        }
                    }
                },
                move |_| {
                    sleeps_for_closure.set(sleeps_for_closure.get() + 1);
                    async {}
                },
            )
            .await;

            assert_eq!(result.unwrap(), "done");
            assert_eq!(attempts.get(), 3);
            assert_eq!(sleeps.get(), 2);
        });
    }

    #[test]
    fn retry_does_not_sleep_after_final_or_non_retryable_error() {
        smol::block_on(async {
            let final_sleeps = Rc::new(Cell::new(0));
            let final_sleeps_for_closure = final_sleeps.clone();
            let policy = RetryPolicy::new(NonZeroU8::new(3).unwrap(), Duration::from_secs(1));

            let result = retry_with(
                policy,
                |_| true,
                || async { Err::<(), _>("transient") },
                move |_| {
                    final_sleeps_for_closure.set(final_sleeps_for_closure.get() + 1);
                    async {}
                },
            )
            .await;

            assert_eq!(result.unwrap_err().attempts, 3);
            assert_eq!(final_sleeps.get(), 2);

            let non_retry_attempts = Rc::new(Cell::new(0));
            let non_retry_sleeps = Rc::new(Cell::new(0));
            let attempts_for_closure = non_retry_attempts.clone();
            let sleeps_for_closure = non_retry_sleeps.clone();
            let result = retry_with(
                policy,
                |_| false,
                move || {
                    attempts_for_closure.set(attempts_for_closure.get() + 1);
                    async { Err::<(), _>("permanent") }
                },
                move |_| {
                    sleeps_for_closure.set(sleeps_for_closure.get() + 1);
                    async {}
                },
            )
            .await;

            assert_eq!(result.unwrap_err().attempts, 1);
            assert_eq!(non_retry_attempts.get(), 1);
            assert_eq!(non_retry_sleeps.get(), 0);
        });
    }

    #[test]
    fn only_retryable_statuses_are_classified_as_transient() {
        for status in [
            StatusCode::REQUEST_TIMEOUT,
            StatusCode::TOO_MANY_REQUESTS,
            StatusCode::INTERNAL_SERVER_ERROR,
            StatusCode::BAD_GATEWAY,
        ] {
            assert!(is_transient_status(status), "{status}");
        }
        for status in [
            StatusCode::BAD_REQUEST,
            StatusCode::UNAUTHORIZED,
            StatusCode::NOT_FOUND,
        ] {
            assert!(!is_transient_status(status), "{status}");
        }
    }

    #[test]
    fn redirects_must_remain_https_on_m_zgzl_net() {
        for url in [
            "https://m.zgzl.net/chapter/1",
            "https://m.zgzl.net:443/chapter/1",
        ] {
            assert!(
                is_allowed_redirect_target(&Url::parse(url).unwrap()),
                "{url}"
            );
        }

        for url in [
            "http://m.zgzl.net/chapter/1",
            "https://zgzl.net/chapter/1",
            "https://www.m.zgzl.net/chapter/1",
            "https://m.zgzl.net.evil.example/chapter/1",
        ] {
            assert!(
                !is_allowed_redirect_target(&Url::parse(url).unwrap()),
                "{url}"
            );
        }
    }
}
