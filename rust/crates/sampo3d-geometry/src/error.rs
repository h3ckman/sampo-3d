// SPDX-License-Identifier: MPL-2.0
//! Why a solid or shape holds nothing it should.

use sampo3d_generators::{BuildError, Finding};

/// Why geometry failed. A solid or shape that failed carries its error through every later
/// operation (the first error wins), so a build checks once, at the end, with
/// [`crate::Solid::check`] or [`crate::Shape::check`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GeometryError {
    /// A size, radius, angle, point or factor was not a finite number, or a size was negative.
    /// `what` names the input, such as `cube.size`.
    InvalidInput {
        /// The input, such as `cube.size`.
        what: &'static str,
    },
    /// A mesh given to [`crate::Solid::from_mesh`] isn't closed and manifold, or has an index past
    /// its last position.
    NotManifold,
    /// The build's context was cancelled.
    Cancelled,
    /// The kernel reported a failure, named as it names it.
    Kernel {
        /// The kernel's name for the failure.
        status: String,
    },
}

impl GeometryError {
    /// The localization key of the finding this error becomes.
    pub fn key(&self) -> &'static str {
        match self {
            GeometryError::InvalidInput { .. } => "geometry.invalid_input",
            GeometryError::NotManifold => "geometry.not_manifold",
            GeometryError::Cancelled => "geometry.cancelled",
            GeometryError::Kernel { .. } => "geometry.failed",
        }
    }
}

impl std::fmt::Display for GeometryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GeometryError::InvalidInput { what } => write!(f, "invalid input: {what}"),
            GeometryError::NotManifold => write!(f, "the mesh isn't closed and manifold"),
            GeometryError::Cancelled => write!(f, "cancelled"),
            GeometryError::Kernel { status } => write!(f, "geometry failed: {status}"),
        }
    }
}

impl std::error::Error for GeometryError {}

/// `Cancelled` stays `Cancelled`; every other error becomes `Failed` with a finding whose key is
/// [`GeometryError::key`] and whose arguments are `what` or `status` where the error has one.
impl From<GeometryError> for BuildError {
    fn from(error: GeometryError) -> BuildError {
        let finding = Finding::error(error.key());
        let finding = match &error {
            GeometryError::Cancelled => return BuildError::Cancelled,
            GeometryError::InvalidInput { what } => finding.with("what", *what),
            GeometryError::Kernel { status } => finding.with("status", status.as_str()),
            GeometryError::NotManifold => finding,
        };
        BuildError::Failed { finding }
    }
}
