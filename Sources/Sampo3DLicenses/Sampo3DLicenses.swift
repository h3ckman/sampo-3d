// SPDX-License-Identifier: MPL-2.0
import Foundation

/// The third-party things this release ships, each with its license text.
public enum Sampo3DLicenses {
    /// One third-party thing and the license text that goes with it.
    public struct Notice: Sendable, Hashable, Identifiable {
        /// The row's id in `third-party.json`, such as `crate:uniffi@0.33.0`.
        public let id: String
        public let name: String
        public let version: String
        /// The SPDX license expression, such as `MIT OR Apache-2.0`.
        public let license: String
        public let source: URL
        /// The license text that applies, with the thing's own notice where it has one.
        public let text: String
    }

    public static func notices() throws -> [Notice] { [] }
}
