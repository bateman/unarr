//! The music family, Lidarr's: artists and their metadata, albums with their
//! releases and media, tracks and track files (docs/phase-6-lidarr.md). The
//! twin of [`crate::tv`] and [`crate::movies`], three levels deep.

pub mod defaults;
pub mod parser;
pub mod quality;
pub mod store;
