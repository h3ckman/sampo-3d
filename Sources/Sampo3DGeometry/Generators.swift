// SPDX-License-Identifier: MPL-2.0
import Foundation
import os
import Sampo3DFormats
import Sampo3DGeneratorsRust

/// The generators in Sampo3D's geometry core: parametric parts made from a JSON object of
/// values (forge `spec/generator.schema.json`).
///
/// ```swift
/// for manifest in Generators.all { print(manifest.title) }
/// let findings = await Generators.check("spacer", values: ["height": 10])
/// let result = try await Generators.build("spacer", values: ["height": 10],
///                                         context: GeneratorContext(printer: printer))
/// scene.add(result.mesh)
/// ```
///
/// Builds run on Dispatch threads of their own, off the main actor and off Swift
/// concurrency's shared threads, at most ``maxConcurrentBuilds`` at a time (one fewer than the
/// active processors, so one core stays free for the app; later ones wait their turn), and stop
/// early when their task is cancelled, so an editor can cancel a stale
/// build when a value changes.
///
/// The text generators' `font` setting names a font in ``fonts``: the bundled ones, and any the
/// app adds with ``registerFont(id:data:)``.
public enum Generators {
    /// The core's version, which a manifest's ``GeneratorManifest/core`` is compared with.
    public static let coreVersion: String = Sampo3DGeneratorsRust.coreVersion()

    /// Every generator the core ships, in the core's order.
    ///
    /// A panic in the core while listing, or a manifest that doesn't decode, stops the process
    /// with a message naming it: either is a bug, and this list can't throw. The tests read every
    /// manifest before a release.
    public static let all: [GeneratorManifest] = orStop(coreManifests)

    /// The manifest of the generator with this id, when the core ships it.
    public static func manifest(_ id: String) -> GeneratorManifest? {
        all.first { $0.id == id }
    }

    /// Every font the text generators can draw, in picker order: the bundled fonts first, then
    /// those registered with ``registerFont(id:data:)`` in the order they came. Read it again after
    /// registering a font.
    ///
    /// A panic in the core while listing, or a font that doesn't decode, stops the process with a
    /// message naming it, as for ``all``.
    public static var fonts: [GeneratorFont] {
        orStop(coreFonts)
    }

    /// The core's manifests.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` when the core panics while listing, or naming the
    ///   manifest that doesn't decode.
    static func coreManifests() throws -> [GeneratorManifest] {
        try manifests(fromJSON: listed(Sampo3DGeneratorsRust.manifests))
    }

    /// The core's fonts.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` when the core panics while listing, or naming the
    ///   font that doesn't decode.
    static func coreFonts() throws -> [GeneratorFont] {
        try GeneratorFont.fonts(fromJSON: listed(Sampo3DGeneratorsRust.fonts))
    }

    /// A list as JSON from the core's `list`, its errors as ``GeneratorError``.
    private static func listed(_ list: () throws -> String) throws -> String {
        do {
            return try list()
        } catch let error as GeneratorsError {
            throw translate(error)
        }
    }

    /// What `read` returns; when it throws, the process stops with the error's description. For
    /// the lists that can't throw, whose only error is a bug.
    private static func orStop<Value>(_ read: () throws -> Value) -> Value {
        do {
            return try read()
        } catch {
            fatalError("Sampo3DGeometry: \(error.localizedDescription)")
        }
    }

    /// Adds a font file, such as one of the device's own fonts, so a text generator's `font`
    /// setting can name it by `id` for the rest of the process. The app reads the file; the core
    /// checks and shapes it.
    ///
    /// - Parameters:
    ///   - id: The id to name it by: it starts with `device-`, has at most 200 characters, and
    ///     isn't one ``fonts`` already has. The prefix keeps a bundled font added in a later
    ///     version from ever taking an id a saved model names.
    ///   - data: The font file's bytes: TrueType or OpenType (the first font of a collection),
    ///     with outlines and a character map.
    /// - Returns: The font as ``fonts`` now lists it, with the file's SHA-256.
    /// - Throws: ``GeneratorError/invalid(_:)`` with one finding: `text.bad_font_id` (`font`,
    ///   `reason`: `not_device`, `too_long` or `taken`) for an id the rules above refuse, checked
    ///   before the bytes are read, or `text.invalid_font` (`reason`) for bytes that aren't a
    ///   usable font; ``GeneratorError/panicked(_:)`` for a bug in the core.
    @discardableResult
    public static func registerFont(id: String, data: Data) throws -> GeneratorFont {
        let json: String
        do {
            json = try Sampo3DGeneratorsRust.registerFont(id: id, bytes: data)
        } catch let error as GeneratorsError {
            throw translate(error)
        }
        return try registeredFont(fromJSON: json)
    }

    /// The core's entry for a font it just registered.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` when it doesn't decode.
    static func registeredFont(fromJSON json: String) throws -> GeneratorFont {
        try decode(GeneratorFont.self, "entry for the registered font", fromJSON: json)
    }

    /// The problems with these values: their own errors (unknown, missing, mistyped or out of
    /// range), or else the generator's checks across settings. Fast enough to run on every
    /// change in a form.
    ///
    /// It runs on the calling thread, and a text generator's check lays out the whole text, so
    /// call it off the main actor for text generators; from async code, the `async` overload
    /// runs it on the build threads instead.
    ///
    /// - Parameters:
    ///   - id: The generator's id.
    ///   - values: Setting id to value; a setting left out takes its default.
    ///   - context: The printer and preferences, which fill settings that default from them.
    /// - Returns: Errors and warnings; empty when the values are fine. An unknown id is one
    ///   `generator.unknown` error; findings from the core that don't decode are one
    ///   `generator.panicked` error whose `reason` names them, as the core reports its own bugs.
    public static func check(_ id: String, values: GeneratorValues = [:],
                             context: GeneratorContext = GeneratorContext()) -> [GeneratorFinding] {
        checkNow(id, values: values, context: context)
    }

    /// The problems with these values, as the synchronous `check` finds them, worked out on the
    /// build threads (the Dispatch threads ``build(_:values:context:)`` uses), never the main
    /// actor: a text generator's check lays out the whole text. It shares the build threads'
    /// limit, so it waits its turn while ``maxConcurrentBuilds`` builds run.
    ///
    /// ```swift
    /// let findings = await Generators.check("name-plate", values: ["text": "Mia"])
    /// ```
    ///
    /// - Parameters:
    ///   - id: The generator's id.
    ///   - values: Setting id to value; a setting left out takes its default.
    ///   - context: The printer and preferences, which fill settings that default from them.
    /// - Returns: Errors and warnings; empty when the values are fine. An unknown id is one
    ///   `generator.unknown` error; findings from the core that don't decode are one
    ///   `generator.panicked` error whose `reason` names them, as the core reports its own bugs.
    public static func check(_ id: String, values: GeneratorValues = [:],
                             context: GeneratorContext = GeneratorContext()) async -> [GeneratorFinding] {
        await withCheckedContinuation { continuation in
            buildQueue.addOperation {
                continuation.resume(returning: checkNow(id, values: values, context: context))
            }
        }
    }

    private static func checkNow(_ id: String, values: GeneratorValues,
                                 context: GeneratorContext) -> [GeneratorFinding] {
        let json = Sampo3DGeneratorsRust.check(id: id, valuesJson: GeneratorValue.object(values).jsonString,
                                                   contextJson: context.json.jsonString)
        return checkFindings(fromJSON: json)
    }

    /// The findings the core's check returns; when they don't decode, one `generator.panicked`
    /// error whose `reason` names them and why, as the core reports a panic in a check.
    static func checkFindings(fromJSON json: String) -> [GeneratorFinding] {
        do {
            return try JSONDecoder().decode([GeneratorFinding].self, from: Data(json.utf8))
        } catch {
            return [GeneratorFinding(severity: .error, key: "generator.panicked",
                                     arguments: ["reason": .string(undecodable("findings from check", error))])]
        }
    }

    /// Checks the values and builds the parts on a thread of its own: a Dispatch thread, never
    /// the main actor and never one of the threads Swift concurrency shares, so builds that take
    /// seconds can run side by side without starving other tasks. At most
    /// ``maxConcurrentBuilds`` run at once; the rest wait their turn.
    ///
    /// Cancelling the calling task stops the build at its next step and throws
    /// `CancellationError`; a task cancelled before the call, or while its build waits its turn,
    /// throws it without building.
    ///
    /// Progress: not reported yet; builds take 50–250 ms and cancellation covers an editor's
    /// needs, so a `progress` parameter may come later with a default, without breaking callers.
    ///
    /// - Parameters:
    ///   - id: The generator's id.
    ///   - values: Setting id to value; a setting left out takes its default.
    ///   - context: The printer and preferences, which fill settings that default from them.
    /// - Returns: The parts, with warnings such as `parts.larger_than_bed`.
    /// - Throws: `CancellationError`, or a ``GeneratorError``: ``GeneratorError/invalid(_:)``
    ///   with the findings when the values can't build.
    public static func build(_ id: String, values: GeneratorValues = [:],
                             context: GeneratorContext = GeneratorContext()) async throws -> GeneratorResult {
        let valuesJSON = GeneratorValue.object(values).jsonString
        let contextJSON = context.json.jsonString
        return try await runOnBuildQueue { handle in
            try run(id, valuesJSON: valuesJSON, contextJSON: contextJSON, cancel: handle)
        }
    }

    /// Checks the values once, as ``build(_:values:context:)`` does, and returns what to draw
    /// while they're being edited: an editor's one call per change, with the findings to show,
    /// the size and the bed-fit warning. It runs on the build threads, at most
    /// ``maxConcurrentBuilds`` at once, and cancelling the calling task stops it at its next
    /// step, as for a build.
    ///
    /// A generator that has a faster preview (Name Keychain and Name Plate) returns its pieces
    /// unjoined, ``GeneratorPreview/Content/separate(_:)``; any other returns its exact build,
    /// ``GeneratorPreview/Content/exact(_:)``. A separate preview is for the screen only: Save,
    /// Print and export call ``build(_:values:context:)``.
    ///
    /// ```swift
    /// let preview = try await Generators.preview("text-keychain", values: ["text": "Mia"])
    /// show(preview.mesh, findings: preview.findings, size: preview.bounds?.size)
    /// ```
    ///
    /// - Parameters:
    ///   - id: The generator's id.
    ///   - values: Setting id to value; a setting left out takes its default.
    ///   - context: The printer and preferences, which fill settings that default from them.
    /// - Returns: What to draw, with warnings such as `parts.larger_than_bed`.
    /// - Throws: `CancellationError`, or a ``GeneratorError``, as ``build(_:values:context:)``
    ///   does: ``GeneratorError/invalid(_:)`` with the findings when the values can't build.
    public static func preview(_ id: String, values: GeneratorValues = [:],
                               context: GeneratorContext = GeneratorContext()) async throws -> GeneratorPreview {
        let valuesJSON = GeneratorValue.object(values).jsonString
        let contextJSON = context.json.jsonString
        return try await runOnBuildQueue { handle in
            try runPreview(id, valuesJSON: valuesJSON, contextJSON: contextJSON, cancel: handle)
        }
    }

    /// Runs `work` on the build queue, at most ``maxConcurrentBuilds`` at once, handing it a
    /// handle that cancelling the calling task cancels. A task cancelled before the call, or
    /// while the work waits its turn, throws `CancellationError` without running it.
    static func runOnBuildQueue<Value: Sendable>(
        _ work: @escaping @Sendable (CancelHandle) throws -> Value
    ) async throws -> Value {
        let handle = CancelHandle()
        let pending = PendingBuild<Value>()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                pending.wait(continuation)
                buildQueue.addOperation {
                    // Cancelled while it waited its turn: already answered, nothing to run.
                    guard !handle.isCancelled() else {
                        pending.finish(.failure(CancellationError()))
                        return
                    }
                    pending.finish(Result { try work(handle) })
                }
            }
        } onCancel: {
            handle.cancel()
            pending.finish(.failure(CancellationError()))
        }
    }

    /// The most builds that run at once: one fewer than the active processors (at least one), so
    /// a core stays free for the app's interface while long builds run. Later builds wait their
    /// turn.
    public static let maxConcurrentBuilds = max(1, ProcessInfo.processInfo.activeProcessorCount - 1)

    /// Where builds run: Dispatch's own threads, so a long build never holds one of the threads
    /// Swift concurrency shares between tasks, and at most ``maxConcurrentBuilds``, so many
    /// builds at once neither start a thread each nor take every core.
    private static let buildQueue: OperationQueue = {
        let queue = OperationQueue()
        queue.name = "Sampo3DGeometry.build"
        queue.qualityOfService = .userInitiated
        queue.maxConcurrentOperationCount = maxConcurrentBuilds
        return queue
    }()

    /// One build's answer, given once: by the build when it ends, or at once when its task is
    /// cancelled, so a cancelled build that's still waiting its turn doesn't wait to throw.
    private final class PendingBuild<Value: Sendable>: Sendable {
        private enum State {
            case starting
            case waiting(CheckedContinuation<Value, any Error>)
            case answered(Result<Value, any Error>)
            case done
        }

        private let state = OSAllocatedUnfairLock<State>(uncheckedState: .starting)

        func wait(_ continuation: CheckedContinuation<Value, any Error>) {
            let early: Result<Value, any Error>? = state.withLockUnchecked { state in
                if case .answered(let result) = state {
                    state = .done
                    return result
                }
                state = .waiting(continuation)
                return nil
            }
            if let early { continuation.resume(with: early) }
        }

        func finish(_ result: Result<Value, any Error>) {
            let continuation: CheckedContinuation<Value, any Error>? = state.withLockUnchecked { state in
                switch state {
                case .starting:
                    state = .answered(result)
                    return nil
                case .waiting(let continuation):
                    state = .done
                    return continuation
                case .answered, .done:
                    return nil
                }
            }
            continuation?.resume(with: result)
        }
    }

    private static func run(_ id: String, valuesJSON: String, contextJSON: String,
                            cancel: CancelHandle) throws -> GeneratorResult {
        let built: BuiltParts
        do {
            built = try Sampo3DGeneratorsRust.build(id: id, valuesJson: valuesJSON, contextJson: contextJSON,
                                                        cancel: cancel)
        } catch let error as GeneratorsError {
            throw translate(error)
        }
        return try result(built, from: "build")
    }

    private static func runPreview(_ id: String, valuesJSON: String, contextJSON: String,
                                   cancel: CancelHandle) throws -> GeneratorPreview {
        let previewed: PreviewedParts
        do {
            previewed = try Sampo3DGeneratorsRust.preview(id: id, valuesJson: valuesJSON, contextJson: contextJSON,
                                                              cancel: cancel)
        } catch let error as GeneratorsError {
            throw translate(error)
        }
        let content: GeneratorPreview.Content = switch previewed.content {
        case .separate(let parts):
            .separate(try parts.map { part in
                GeneratorPreviewPart(id: part.id,
                                     mesh: try mesh(part.id, flat: part.positions, indices: part.indices),
                                     bounds: try bounds(part.bounds, of: "preview part \(part.id)"))
            })
        case .exact(let built):
            .exact(try result(built, from: "preview"))
        }
        let (findings, values) = try findingsAndValues(findingsJSON: previewed.findingsJson,
                                                       valuesJSON: previewed.valuesJson, from: "preview")
        return GeneratorPreview(content: content, findings: findings,
                                bounds: try bounds(previewed.bounds, of: "preview"), values: values)
    }

    private static func result(_ built: BuiltParts, from call: String) throws -> GeneratorResult {
        let (findings, values) = try findingsAndValues(findingsJSON: built.findingsJson,
                                                       valuesJSON: built.valuesJson, from: call)
        return GeneratorResult(parts: try built.parts.map(part), findings: findings, values: values)
    }

    /// The findings and the filled values that a build or a preview (`call`) returns as JSON.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` naming the one that doesn't decode, and the call.
    static func findingsAndValues(findingsJSON: String, valuesJSON: String,
                                  from call: String) throws -> ([GeneratorFinding], GeneratorValues) {
        try (decode([GeneratorFinding].self, "findings from \(call)", fromJSON: findingsJSON),
             decode(GeneratorValues.self, "values from \(call)", fromJSON: valuesJSON))
    }

    private static func translate(_ error: GeneratorsError) -> any Error {
        switch error {
        case .Cancelled:
            return CancellationError()
        case .Invalid(let json):
            return invalidError(findingsJSON: json)
        case .UnknownGenerator(let id):
            return GeneratorError.unknownGenerator(id)
        case .Failed(let json):
            return failedError(findingJSON: json)
        case .BadJson(let what, let reason):
            return GeneratorError.notJSON(what: what, reason: reason)
        case .Panicked(let reason):
            return GeneratorError.panicked(reason)
        }
    }

    /// ``GeneratorError/invalid(_:)`` with the findings the core returns for values it refuses;
    /// ``GeneratorError/panicked(_:)`` naming them when they don't decode.
    static func invalidError(findingsJSON json: String) -> GeneratorError {
        do {
            return .invalid(try JSONDecoder().decode([GeneratorFinding].self, from: Data(json.utf8)))
        } catch {
            return .panicked(undecodable("findings for invalid values", error))
        }
    }

    /// ``GeneratorError/failed(_:)`` with the finding the core returns for geometry that failed;
    /// ``GeneratorError/panicked(_:)`` naming it when it doesn't decode.
    static func failedError(findingJSON json: String) -> GeneratorError {
        do {
            return .failed(try JSONDecoder().decode(GeneratorFinding.self, from: Data(json.utf8)))
        } catch {
            return .panicked(undecodable("finding for failed geometry", error))
        }
    }

    private static func part(_ part: BuiltPart) throws -> GeneratorPart {
        let s = part.stats
        let stats = GeneratorStats(volume: s.volume, area: s.area,
                                   bounds: try bounds(s.bounds, of: "part \(part.id)"),
                                   pieceCount: Int(clamping: s.pieces), triangleCount: Int(clamping: s.triangles),
                                   isWatertight: s.watertight)
        return GeneratorPart(id: part.id, mesh: try mesh(part.id, flat: part.positions, indices: part.indices),
                             stats: stats)
    }

    /// One `ViewportMesh.Part` named `id`, from three floats per position.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` naming the mesh when its floats don't fill whole
    ///   positions.
    static func mesh(_ id: String, flat: [Float], indices: [UInt32]) throws -> ViewportMesh {
        guard let positions = positions(fromFlat: flat) else {
            throw GeneratorError.panicked(
                "the core's mesh for \(id) has \(flat.count) position floats, not three per position")
        }
        return ViewportMesh(parts: [ViewportMesh.Part(name: id, positions: positions, indices: indices)],
                            format: .threeMF)
    }

    /// The core's position floats, three per position, as positions; `nil` when they don't fill
    /// whole positions, which each caller reports as its own error naming the mesh.
    static func positions(fromFlat flat: [Float]) -> [SIMD3<Float>]? {
        guard flat.count.isMultiple(of: 3) else { return nil }
        return stride(from: 0, to: flat.count, by: 3).map { SIMD3(flat[$0], flat[$0 + 1], flat[$0 + 2]) }
    }

    /// The box `b`, or `nil` when the core sent none (a part without positions).
    private static func bounds(_ b: PartBounds?, of what: String) throws -> GeneratorStats.Bounds? {
        try b.map { try bounds(min: $0.min, max: $0.max, of: what) }
    }

    /// A box from the core's two corners; `what` is what it bounds, such as `part body`.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` naming `what` when a corner hasn't three
    ///   coordinates.
    static func bounds(min: [Float], max: [Float], of what: String) throws -> GeneratorStats.Bounds {
        guard min.count == 3, max.count == 3 else {
            throw GeneratorError.panicked(
                "the core's box for \(what) has corners of \(min.count) and \(max.count) coordinates, not three")
        }
        return GeneratorStats.Bounds(min: SIMD3(min[0], min[1], min[2]), max: SIMD3(max[0], max[1], max[2]))
    }

    /// Reads the core's JSON array of manifests, in its order.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` naming what doesn't decode: the list, or a
    ///   manifest by its id and index.
    static func manifests(fromJSON json: String) throws -> [GeneratorManifest] {
        try entries("manifest", fromJSON: json, read: GeneratorManifest.init(json:))
    }

    /// The core's answer `json`, read as `T`.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` naming `what` and why when it doesn't decode:
    ///   the core and these types disagree, a bug like a panic in the core.
    static func decode<T: Decodable>(_ type: T.Type, _ what: String, fromJSON json: String) throws -> T {
        do {
            return try JSONDecoder().decode(type, from: Data(json.utf8))
        } catch {
            throw GeneratorError.panicked(undecodable(what, error))
        }
    }

    /// The core's JSON array `json` of `what` objects, each read by `read` from its own JSON, keys
    /// sorted, so each keeps its whole JSON.
    ///
    /// - Throws: ``GeneratorError/panicked(_:)`` naming what doesn't decode: the list, or an entry
    ///   by its id and index.
    static func entries<Entry>(_ what: String, fromJSON json: String,
                               read: (Data) throws -> Entry) throws -> [Entry] {
        let list: Any
        do {
            list = try JSONSerialization.jsonObject(with: Data(json.utf8))
        } catch {
            throw GeneratorError.panicked(undecodable("\(what) list", error))
        }
        guard let entries = list as? [Any] else {
            throw GeneratorError.panicked("the core's \(what) list isn't a JSON array")
        }
        return try entries.enumerated().map { index, entry in
            guard let object = entry as? [String: Any] else {
                throw GeneratorError.panicked("the core's \(what) at index \(index) isn't a JSON object")
            }
            let id = object["id"] as? String
            let name = id.map { "\(what) \($0) (index \(index))" } ?? "\(what) at index \(index)"
            do {
                return try read(JSONSerialization.data(withJSONObject: object, options: [.sortedKeys]))
            } catch {
                throw GeneratorError.panicked(undecodable(name, error))
            }
        }
    }

    /// Why the core's `what` didn't decode: the reason for ``GeneratorError/panicked(_:)``.
    private static func undecodable(_ what: String, _ error: any Error) -> String {
        "the core's \(what) didn't decode: \(error)"
    }
}
