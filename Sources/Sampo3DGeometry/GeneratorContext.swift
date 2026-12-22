// SPDX-License-Identifier: MPL-2.0
import Foundation

/// What a generator knows besides its values: the chosen printer and the person's preferences.
/// Every value is optional; a setting whose manifest names one (`x-default-from`) takes it as
/// its default when it's known.
///
/// ```swift
/// let context = GeneratorContext(printer: .init(bed: .init(width: 220, depth: 220, height: 250),
///                                               nozzle: 0.4, fitClearance: 0.2))
/// ```
public struct GeneratorContext: Hashable, Sendable {
    /// The printer's build volume in millimeters.
    public struct Bed: Hashable, Sendable {
        /// Along X, millimeters.
        public var width: Double
        /// Along Y, millimeters.
        public var depth: Double
        /// Along Z, millimeters.
        public var height: Double

        /// A build volume in millimeters.
        public init(width: Double, depth: Double, height: Double) {
            self.width = width
            self.depth = depth
            self.height = height
        }
    }

    /// The chosen printer; `nil` values aren't known.
    public struct Printer: Hashable, Sendable {
        /// The build volume. A build whose parts don't fit it warns `parts.larger_than_bed`.
        public var bed: Bed?
        /// The nozzle's diameter, millimeters.
        public var nozzle: Double?
        /// The clearance the person's fit test found, millimeters.
        public var fitClearance: Double?
        /// The layer height, millimeters.
        public var layerHeight: Double?

        /// A printer with these values known.
        public init(bed: Bed? = nil, nozzle: Double? = nil, fitClearance: Double? = nil, layerHeight: Double? = nil) {
            self.bed = bed
            self.nozzle = nozzle
            self.fitClearance = fitClearance
            self.layerHeight = layerHeight
        }
    }

    /// The person's preferences.
    public struct Preferences: Hashable, Sendable {
        /// The default material, such as `PLA`.
        public var material: String?

        /// Preferences with these values known.
        public init(material: String? = nil) {
            self.material = material
        }
    }

    /// The chosen printer.
    public var printer: Printer
    /// The person's preferences.
    public var preferences: Preferences

    /// A context; the default knows nothing.
    public init(printer: Printer = Printer(), preferences: Preferences = Preferences()) {
        self.printer = printer
        self.preferences = preferences
    }

    /// The context as the core reads it: `{"printer": {"bed": {…}, "nozzle": …,
    /// "fit_clearance": …, "layer_height": …}, "preferences": {"material": …}}`, leaving out what
    /// isn't known.
    public var json: GeneratorValue {
        var printer: [String: GeneratorValue] = [:]
        if let bed = self.printer.bed {
            printer["bed"] = ["width": .number(bed.width), "depth": .number(bed.depth), "height": .number(bed.height)]
        }
        printer["nozzle"] = self.printer.nozzle.map(GeneratorValue.number)
        printer["fit_clearance"] = self.printer.fitClearance.map(GeneratorValue.number)
        printer["layer_height"] = self.printer.layerHeight.map(GeneratorValue.number)
        var preferences: [String: GeneratorValue] = [:]
        preferences["material"] = self.preferences.material.map(GeneratorValue.string)
        return ["printer": .object(printer), "preferences": .object(preferences)]
    }
}
