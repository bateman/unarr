//! Lidarr's identification of a folder of files against album releases
//! (`MediaFiles/TrackImport/Identification`, docs/phase-6-lidarr.md 6c point
//! 4): grouping, candidates from the library or the metadata server, the
//! weighted distance, the Munkres assignment of files to tracks, and the
//! fingerprints when the match is poor. Ported class for class, the
//! original's tests as vectors.

pub mod calculator;
pub mod candidates;
pub mod distance;
pub mod filename;
pub mod grouping;
pub mod memory;
pub mod model;
pub mod munkres;
pub mod service;

#[cfg(test)]
mod munkres_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vectors;
