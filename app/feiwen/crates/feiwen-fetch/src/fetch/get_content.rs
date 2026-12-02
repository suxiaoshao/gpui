use reqwest::{
    Client,
    header::{ACCEPT, ACCEPT_LANGUAGE, CACHE_CONTROL, COOKIE, PRAGMA, REFERER, USER_AGENT},
};

use crate::errors::{FetchError, FetchResult};
use tracing::{Level, event};

const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

pub(crate) async fn get_content(
    url: &str,
    page: u32,
    cookies: &str,
    client: &Client,
) -> FetchResult<String> {
    event!(
        Level::INFO,
        page,
        has_cookie = !cookies.is_empty(),
        "sending feiwen page request"
    );
    let mut response = client
        .get(url)
        .header(COOKIE, cookies)
        .header(
            ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8",
        )
        .header(ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9")
        .header(CACHE_CONTROL, "no-cache")
        .header(PRAGMA, "no-cache")
        .header(REFERER, url)
        .header("sec-ch-ua", "\"Chromium\";v=\"147\", \"Not.A/Brand\";v=\"8\"")
        .header("sec-ch-ua-mobile", "?0")
        .header("sec-ch-ua-platform", "\"macOS\"")
        .header("sec-fetch-dest", "document")
        .header("sec-fetch-mode", "navigate")
        .header("sec-fetch-site", "same-origin")
        .header("sec-fetch-user", "?1")
        .header("upgrade-insecure-requests", "1")
        .header(
            USER_AGENT,
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36",
        )
        .query(&[("page", page)])
        .send()
        .await?;
    let status = response.status();
    event!(
        Level::INFO,
        page,
        status = %status,
        "feiwen page request completed"
    );
    if response
        .content_length()
        .is_some_and(|length| length > MAX_BODY_BYTES as u64)
    {
        return Err(FetchError::BodyTooLarge(MAX_BODY_BYTES));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > MAX_BODY_BYTES - bytes.len() {
            return Err(FetchError::BodyTooLarge(MAX_BODY_BYTES));
        }
        bytes.extend_from_slice(&chunk);
    }
    // Decode the bounded body with reqwest's existing charset and BOM handling.
    let (parts, _) = http::Response::<reqwest::Body>::from(response).into_parts();
    let body = reqwest::Response::from(http::Response::from_parts(parts, bytes))
        .text()
        .await?;
    event!(
        Level::INFO,
        page,
        body_len = body.len(),
        "feiwen page body read"
    );
    Ok(body)
}
