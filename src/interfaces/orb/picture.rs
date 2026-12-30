//! The `/picture` route: the pictures of the search Panel, for the UI's `<img>`s
//! (web-search 04).
//!
//! As for `/camera`, an `<img>` request carries no `Origin`, so this route relies
//! on the `127.0.0.1` bind and on giving out nothing but the pictures of the
//! search that shows. The page names a search and a result, never an address on
//! the internet.

use axum::{
    extract::{Path, State},
    http::{
        StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE},
    },
    response::{IntoResponse, Response},
};

use crate::features::search_pictures::PictureFeed;

/// The route's path; the UI builds the same one: the search's id, and the
/// result's place from 0.
pub(super) const PICTURE_PATH: &str = "/picture/{search}/{result}";

/// One picture, once it is there. 404 when there is none, or its search does not
/// show. Nothing may be cached: a picture goes with its Panel.
pub(super) async fn picture(
    State(feed): State<PictureFeed>,
    Path((search, result)): Path<(u64, usize)>,
) -> Response {
    let Some(picture) = feed.picture(search, result).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (CONTENT_TYPE, picture.kind.media_type()),
            (CACHE_CONTROL, "no-store"),
        ],
        picture.bytes,
    )
        .into_response()
}

#[cfg(test)]
#[path = "../../../tests/unit/interfaces/orb/picture_tests.rs"]
mod tests;
