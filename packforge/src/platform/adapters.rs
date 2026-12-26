use std::path::Path;
pub(super) struct Windows;
#[path = "archive.rs"]
pub(crate) mod archive;
#[path = "web.rs"]
pub(crate) mod web;
