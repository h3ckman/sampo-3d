// SPDX-License-Identifier: MPL-2.0
#if DEBUG
import Foundation
import Metal
import Sampo3DRender
import UIKit
import os

/// The device memory probe (h3ckman/sampo-3d#81; forge docs/plans/3d-memory.md, questions 1, 3, 5
/// and 9), in Debug builds only. Launched with `-MemoryProbe run`, it logs the device, its memory
/// and its GPU, then allocates 64 MiB at a time, touching every page so each step is dirty
/// memory, and appends the footprint to a log before each step, until iOS ends the process. The
/// next launch, with or without the argument, turns that log into a device profile
/// (spec/memory/device-profile.schema.json) and a PerfKit run file.
///
/// Files land in the app's Documents folder, under `MemoryProbe/<date>-<model>/`:
/// `probe.log` (one JSON object a line), and
/// `<date>-<model>-<os><version>-entitlement-<on|off>.device-profile.json` and `….run.json`.
enum MemoryProbe {
    /// The probe's version: bumped when what it does changes.
    static let version = 1
    static let stepBytes = 64 << 20
    /// A simulator's process isn't killed for memory, so it stops itself here.
    static let simulatorCap: UInt64 = 4 << 30
    static let logger = Logger(subsystem: "org.sampo3d.samples.ViewingModels", category: "MemoryProbe")

    /// At launch: finishes any run a kill ended, then starts a new one when asked.
    @MainActor static func launch() {
        let root = folder()
        finishPendingRuns(in: root)
        guard UserDefaults.standard.string(forKey: "MemoryProbe") == "run" else { return }
        do {
            let run = try Run(root: root)
            logger.notice("memory probe: logging to \(run.folder.path, privacy: .public)")
            try run.start()
        } catch {
            logger.error("memory probe: couldn't start: \(error)")
        }
    }

    static func folder() -> URL {
        URL.documentsDirectory.appending(path: "MemoryProbe", directoryHint: .isDirectory)
    }

    // MARK: Reading the device

    struct ProbeError: Error, CustomStringConvertible {
        let description: String
    }

    /// phys_footprint, as task_vm_info gives it; an error when the kernel won't say, never a 0.
    static func footprint() throws -> UInt64 {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let result = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                task_info(task_self_trap(), task_flavor_t(TASK_VM_INFO), $0, &count)
            }
        }
        guard result == KERN_SUCCESS else {
            throw ProbeError(description: "task_info(TASK_VM_INFO) failed with \(result)")
        }
        return info.phys_footprint
    }

    static func available() -> UInt64 {
        UInt64(os_proc_available_memory())
    }

    static func sysctl(_ name: String) -> String? {
        var size = 0
        guard sysctlbyname(name, nil, &size, nil, 0) == 0, size > 0 else { return nil }
        var bytes = [CChar](repeating: 0, count: size)
        guard sysctlbyname(name, &bytes, &size, nil, 0) == 0 else { return nil }
        return String(decoding: bytes.prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }, as: UTF8.self)
    }

    static var isSimulator: Bool {
        #if targetEnvironment(simulator)
        true
        #else
        false
        #endif
    }

    @MainActor static func device() -> [String: Any] {
        let model = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"] ?? sysctl("hw.machine") ?? "unknown"
        let name = UIDevice.current.systemName
        return [
            "model": model,
            "os": name == "iPadOS" ? "iPadOS" : "iOS",
            "osVersion": UIDevice.current.systemVersion,
            "osBuild": sysctl("kern.osversion") ?? "",
            "runtime": isSimulator ? "simulator" : "device",
            "physicalMemoryBytes": ProcessInfo.processInfo.physicalMemory,
        ]
    }

    static func gpu() -> [String: Any] {
        guard let device = MTLCreateSystemDefaultDevice() else {
            return ["name": "none", "metal": ["recommendedMaxWorkingSetSize": 0, "maxBufferLength": 0,
                                               "hasUnifiedMemory": false],
                    "wgpu": wgpu()]
        }
        let families: [(MTLGPUFamily, String)] = [
            (.apple1, "apple1"), (.apple2, "apple2"), (.apple3, "apple3"), (.apple4, "apple4"),
            (.apple5, "apple5"), (.apple6, "apple6"), (.apple7, "apple7"), (.apple8, "apple8"),
            (.apple9, "apple9"), (.apple10, "apple10"),
        ]
        return [
            "name": device.name,
            "metal": [
                "recommendedMaxWorkingSetSize": device.recommendedMaxWorkingSetSize,
                "maxBufferLength": device.maxBufferLength,
                "hasUnifiedMemory": device.hasUnifiedMemory,
                "families": families.filter { device.supportsFamily($0.0) }.map(\.1),
            ],
            "wgpu": wgpu(),
        ]
    }

    /// wgpu's view of the GPU, from Sampo3D's render context: its limits and SHADER_F16.
    static func wgpu() -> [String: Any] {
        guard let context = RenderContext.shared else { return ["notMeasured": "no wgpu render context"] }
        do {
            let facts = try context.gpuFacts()
            return [
                "adapter": facts.adapterName,
                "backend": facts.backend.rawValue,
                "maxBufferSize": facts.maxBufferSize,
                "maxStorageBufferBindingSize": facts.maxStorageBufferBindingSize,
                "supportsShaderF16": facts.supportsShaderF16,
            ]
        } catch {
            return ["notMeasured": "the render context couldn't say: \(error)"]
        }
    }

    /// Whether the app is signed with the increased-memory-limit entitlement, read from its own
    /// code signature: the Mach-O's LC_CODE_SIGNATURE, its SuperBlob, and the entitlements blob.
    static func increasedMemoryLimit() -> Bool {
        guard let url = Bundle.main.executableURL, let data = try? Data(contentsOf: url, options: .mappedIfSafe),
              let plist = entitlements(in: data) else { return false }
        return plist["com.apple.developer.kernel.increased-memory-limit"] as? Bool ?? false
    }

    static func entitlements(in data: Data) -> [String: Any]? {
        func le32(_ at: Int) -> UInt32? {
            guard at >= 0, at + 4 <= data.count else { return nil }
            return data.subdata(in: at ..< at + 4).withUnsafeBytes { $0.loadUnaligned(as: UInt32.self) }
        }
        func be32(_ at: Int) -> UInt32? { le32(at).map(UInt32.init(bigEndian:)) }
        // A thin 64-bit Mach-O: magic, then ncmds at 16, the load commands from 32.
        guard le32(0) == 0xfeed_facf, let commands = le32(16) else { return nil }
        var at = 32
        for _ in 0 ..< commands {
            guard let cmd = le32(at), let size = le32(at + 4) else { return nil }
            if cmd == 0x1d, let offset = le32(at + 8) { // LC_CODE_SIGNATURE
                let base = Int(offset)
                guard be32(base) == 0xfade_0cc0, let count = be32(base + 8) else { return nil }
                for i in 0 ..< Int(count) {
                    guard let type = be32(base + 12 + 8 * i), let blob = be32(base + 16 + 8 * i) else { return nil }
                    let start = base + Int(blob)
                    guard type == 5, be32(start) == 0xfade_7171, let length = be32(start + 4),
                          start + Int(length) <= data.count else { continue }
                    let xml = data.subdata(in: start + 8 ..< start + Int(length))
                    return try? PropertyListSerialization.propertyList(from: xml, format: nil) as? [String: Any]
                }
                return nil
            }
            at += Int(size)
        }
        return nil
    }

    // MARK: A run

    /// One probe run: its folder and log, and the memory it holds on purpose.
    final class Run: @unchecked Sendable {
        let folder: URL
        let log: FileHandle
        let lock = NSLock()
        var held: [UnsafeMutableRawPointer] = []
        var warned = false

        init(root: URL) throws {
            let stamp = ISO8601DateFormatter().string(from: Date()).replacingOccurrences(of: ":", with: "-")
            let model = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"]
                ?? MemoryProbe.sysctl("hw.machine") ?? "unknown"
            folder = root.appending(path: "\(stamp)-\(model)", directoryHint: .isDirectory)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let path = folder.appending(path: "probe.log")
            try Data().write(to: path)
            log = try FileHandle(forWritingTo: path)
        }

        /// Appends one JSON line and syncs it to disk, so it survives the kill that follows.
        func append(_ object: [String: Any]) {
            guard let data = try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys]) else { return }
            lock.lock()
            defer { lock.unlock() }
            log.seekToEndOfFile()
            log.write(data + Data("\n".utf8))
            try? log.synchronize()
        }

        @MainActor func start() throws {
            append([
                "kind": "launch",
                "measuredAt": ISO8601DateFormatter().string(from: Date()),
                "probeVersion": MemoryProbe.version,
                "device": MemoryProbe.device(),
                "launch": ["footprintBytes": try MemoryProbe.footprint(), "availableBytes": MemoryProbe.available()],
                // During the measured run, not when the next launch writes the profile.
                "lowPower": ProcessInfo.processInfo.isLowPowerModeEnabled,
                "gpu": MemoryProbe.gpu(),
                "increasedMemoryLimit": MemoryProbe.increasedMemoryLimit(),
                "stepBytes": MemoryProbe.stepBytes,
            ])
            NotificationCenter.default.addObserver(
                forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: .main
            ) { [self] _ in
                guard !warned else { return }
                warned = true
                do {
                    append(["kind": "warning", "footprint": try MemoryProbe.footprint()])
                } catch {
                    append(["kind": "warning", "footprintError": "\(error)"])
                }
            }
            Thread.detachNewThread { [self] in allocate() }
        }

        func allocate() {
            let page = Int(getpagesize())
            for step in 1 ... Int.max {
                let footprint: UInt64
                do {
                    footprint = try MemoryProbe.footprint()
                } catch {
                    append(["kind": "probeFailed", "reason": "\(error)"])
                    return
                }
                append(["kind": "step", "step": step, "footprint": footprint, "available": MemoryProbe.available()])
                if MemoryProbe.isSimulator, footprint >= MemoryProbe.simulatorCap {
                    append(["kind": "stoppedAtCap", "footprint": footprint])
                    return
                }
                guard let block = malloc(MemoryProbe.stepBytes) else {
                    append(["kind": "allocationFailed", "footprint": footprint])
                    return
                }
                // Touch every page, so the step counts as dirty memory.
                for offset in stride(from: 0, to: MemoryProbe.stepBytes, by: page) {
                    block.storeBytes(of: UInt8(truncatingIfNeeded: step), toByteOffset: offset, as: UInt8.self)
                }
                held.append(block)
                // Room for the main thread to deliver a memory warning.
                Thread.sleep(forTimeInterval: 0.02)
            }
        }
    }

    // MARK: Finishing a run

    /// Turns each run's log that has no profile yet into its profile and run file.
    static func finishPendingRuns(in root: URL) {
        let runs = (try? FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)) ?? []
        for run in runs where run.hasDirectoryPath {
            let done = (try? FileManager.default.contentsOfDirectory(atPath: run.path))?
                .contains { $0.hasSuffix(".device-profile.json") } ?? true
            guard !done, let text = try? String(contentsOf: run.appending(path: "probe.log"), encoding: .utf8) else {
                continue
            }
            let lines = text.split(separator: "\n").compactMap {
                (try? JSONSerialization.jsonObject(with: Data($0.utf8))) as? [String: Any]
            }
            do {
                try finish(run: run, lines: lines)
            } catch {
                logger.error("memory probe: couldn't finish \(run.lastPathComponent, privacy: .public): \(error)")
            }
        }
    }

    struct FinishError: Error, CustomStringConvertible {
        let description: String
    }

    static func finish(run: URL, lines: [[String: Any]]) throws {
        guard let header = lines.first(where: { $0["kind"] as? String == "launch" }),
              let launch = header["launch"] as? [String: Any],
              let device = header["device"] as? [String: Any] else {
            throw FinishError(description: "the log has no launch line")
        }
        let steps = lines.filter { $0["kind"] as? String == "step" }
        guard let last = steps.last, let lastFootprint = (last["footprint"] as? NSNumber)?.uint64Value else {
            throw FinishError(description: "the log has no steps: still running, or ended before the first")
        }
        let ended: String = lines.contains { $0["kind"] as? String == "probeFailed" } ? "probeFailed"
            : lines.contains { $0["kind"] as? String == "allocationFailed" } ? "allocationFailed"
            : lines.contains { $0["kind"] as? String == "stoppedAtCap" } ? "stoppedAtCap" : "killed"
        let warning = lines.first { $0["kind"] as? String == "warning" }?["footprint"] as? NSNumber
        let footprint = (launch["footprintBytes"] as? NSNumber)?.uint64Value ?? 0
        let available = (launch["availableBytes"] as? NSNumber)?.uint64Value ?? 0
        let estimate = footprint + available
        let error = (Double(estimate) - Double(lastFootprint)) / Double(max(lastFootprint, 1))
        let profile: [String: Any] = [
            "format": "sampo3d-device-profile",
            "version": 1,
            "measuredAt": header["measuredAt"] as? String ?? "",
            "probeVersion": header["probeVersion"] as? Int ?? version,
            "device": device,
            "launch": launch,
            "limit": [
                "lastFootprintBytes": lastFootprint,
                "steps": steps.count,
                "stepBytes": header["stepBytes"] as? Int ?? stepBytes,
                "ended": ended,
                "firstWarningFootprintBytes": warning ?? NSNull(),
                "launchEstimateBytes": estimate,
                "launchEstimateError": (error * 10_000).rounded() / 10_000,
            ],
            "gpu": header["gpu"] ?? [:],
            "increasedMemoryLimit": header["increasedMemoryLimit"] as? Bool ?? false,
        ]
        let model = device["model"] as? String ?? "unknown"
        let date = String((header["measuredAt"] as? String ?? "").prefix(10))
        // The OS version and the entitlement's state in the name, so runs on one day with and
        // without it (and across OS updates) never overwrite each other.
        let os = (device["os"] as? String ?? "iOS").lowercased()
        let entitlement = (header["increasedMemoryLimit"] as? Bool ?? false) ? "on" : "off"
        let name = "\(date)-\(model)-\(os)\(device["osVersion"] as? String ?? "")-entitlement-\(entitlement)"
        try JSONSerialization.data(withJSONObject: profile, options: [.prettyPrinted, .sortedKeys])
            .write(to: run.appending(path: "\(name).device-profile.json"))

        // The same numbers as a PerfKit run file (forge docs/plans/perfkit.md, Part 2).
        let runtime = device["runtime"] as? String ?? "device"
        let osName = "\(device["os"] as? String ?? "iOS") \(device["osVersion"] as? String ?? "")"
        let measures: [String: Any] = [
            "footprintAtLaunch": footprint, "availableAtLaunch": available,
            "lastFootprint": lastFootprint, "firstWarningFootprint": warning ?? NSNull(),
            "launchEstimateError": (error * 10_000).rounded() / 10_000, "ended": ended,
        ]
        let file: [String: Any] = [
            "schema": 1,
            "runner": "sample-app",
            "environment": [
                "fingerprint": ["model": model, "os": osName, "runtime": runtime, "arch": "arm64",
                                "build": "debug", "renderer": "none"],
                "versions": ["app": Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""],
                "thermal": "unknown", "lowPower": header["lowPower"] ?? "unknown", "charging": "unknown",
            ],
            "benchmarks": [[
                "id": "device.memory/process-limit[step=64MiB]",
                "version": header["probeVersion"] as? Int ?? version,
                "cold": ["memoryLimit": lastFootprint],
                "samples": ["footprint": steps.compactMap { ($0["footprint"] as? NSNumber)?.uint64Value }],
                "summary": [String: Any](),
                "measures": measures,
            ]],
        ]
        try JSONSerialization.data(withJSONObject: file, options: [.prettyPrinted, .sortedKeys])
            .write(to: run.appending(path: "\(name).run.json"))
        logger.notice("memory probe: finished \(run.lastPathComponent, privacy: .public): limit \(lastFootprint) bytes, \(ended, privacy: .public)")
    }
}
#endif
