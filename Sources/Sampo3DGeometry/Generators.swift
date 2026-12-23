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
    public static let all: [GeneratorManifest] = manifests(fromJSON: Sampo3DGeneratorsRust.manifests())

    /// The manifest of the generator with this id, when the core ships it.
    public static func manifest(_ id: String) -> GeneratorManifest? {
        all.first { $0.id == id }
    }

    /// Every font the text generators can draw, in picker order: the bundled fonts first, then
    /// those registered with ``registerFont(id:data:)`` in the order they came. Read it again after
    /// registering a font.
    public static var fonts: [GeneratorFont] {
        GeneratorFont.fonts(fromJSON: Sampo3DGeneratorsRust.fonts())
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
        do {
            return try JSONDecoder().decode(GeneratorFont.self, from: Data(json.utf8))
        } catch {
            throw GeneratorError.panicked("unreadable font entry: \(error)")
        }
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
    ///   `generator.unknown` error.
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
    ///   `generator.unknown` error.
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
        do {
            return try JSONDecoder().decode([GeneratorFinding].self, from: Data(json.utf8))
        } catch {
            return [GeneratorFinding(severity: .error, key: "generator.panicked",
                                     arguments: ["reason": .string("\(error)")])]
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
        return result(built)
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
            .separate(parts.map { part in
                GeneratorPreviewPart(id: part.id, mesh: mesh(part.id, flat: part.positions, indices: part.indices),
                                     bounds: bounds(part.bounds))
            })
        case .exact(let built):
            .exact(result(built))
        }
        return GeneratorPreview(content: content, findings: findings(previewed.findingsJson),
                                bounds: bounds(previewed.bounds), values: values(previewed.valuesJson))
    }

    private static func result(_ built: BuiltParts) -> GeneratorResult {
        GeneratorResult(parts: built.parts.map(part), findings: findings(built.findingsJson),
                        values: values(built.valuesJson))
    }

    private static func findings(_ json: String) -> [GeneratorFinding] {
        (try? JSONDecoder().decode([GeneratorFinding].self, from: Data(json.utf8))) ?? []
    }

    private static func values(_ json: String) -> GeneratorValues {
        (try? JSONDecoder().decode(GeneratorValues.self, from: Data(json.utf8))) ?? [:]
    }

    private static func translate(_ error: GeneratorsError) -> any Error {
        let decoder = JSONDecoder()
        switch error {
        case .Cancelled:
            return CancellationError()
        case .Invalid(let json):
            return GeneratorError.invalid((try? decoder.decode([GeneratorFinding].self, from: Data(json.utf8))) ?? [])
        case .UnknownGenerator(let id):
            return GeneratorError.unknownGenerator(id)
        case .Failed(let json):
            let finding = (try? decoder.decode(GeneratorFinding.self, from: Data(json.utf8)))
                ?? GeneratorFinding(severity: .error, key: "geometry.failed")
            return GeneratorError.failed(finding)
        case .BadJson(let what, let reason):
            return GeneratorError.notJSON(what: what, reason: reason)
        case .Panicked(let reason):
            return GeneratorError.panicked(reason)
        }
    }

    private static func part(_ part: BuiltPart) -> GeneratorPart {
        let s = part.stats
        let stats = GeneratorStats(volume: s.volume, area: s.area, bounds: bounds(s.bounds),
                                   pieceCount: Int(clamping: s.pieces), triangleCount: Int(clamping: s.triangles),
                                   isWatertight: s.watertight)
        return GeneratorPart(id: part.id, mesh: mesh(part.id, flat: part.positions, indices: part.indices),
                             stats: stats)
    }

    /// One `ViewportMesh.Part` named `id`, from three floats per position.
    private static func mesh(_ id: String, flat: [Float], indices: [UInt32]) -> ViewportMesh {
        let positions = stride(from: 0, to: flat.count - 2, by: 3).map { SIMD3(flat[$0], flat[$0 + 1], flat[$0 + 2]) }
        return ViewportMesh(parts: [ViewportMesh.Part(name: id, positions: positions, indices: indices)],
                            format: .threeMF)
    }

    private static func bounds(_ b: PartBounds?) -> GeneratorStats.Bounds? {
        guard let b, b.min.count == 3, b.max.count == 3 else { return nil }
        return GeneratorStats.Bounds(min: SIMD3(b.min[0], b.min[1], b.min[2]), max: SIMD3(b.max[0], b.max[1], b.max[2]))
    }

    static func manifests(fromJSON json: String) -> [GeneratorManifest] {
        guard let list = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [Any] else { return [] }
        return list.compactMap { element in
            guard let data = try? JSONSerialization.data(withJSONObject: element, options: [.sortedKeys]) else {
                return nil
            }
            return try? GeneratorManifest(json: data)
        }
    }
}
