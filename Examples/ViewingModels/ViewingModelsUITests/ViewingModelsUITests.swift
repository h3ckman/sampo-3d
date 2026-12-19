// SPDX-License-Identifier: MPL-2.0
import XCTest

/// Opens every bundled model the way a person would and checks that its 3D view appears, and
/// the app answers, within a few seconds. Work on the main actor while a model opens (drawing a
/// snapshot, writing a USDZ) freezes the screen without any error, so this is timed.
final class ViewingModelsUITests: XCTestCase {
    static let models = ["Pair", "Cube"]

    /// How long a bundled model may take, from the tap to a 3D view the app is ready to use.
    /// The bundled files are a few kilobytes; reading one takes milliseconds.
    static let limit: TimeInterval = 4

    override func setUp() {
        continueAfterFailure = false
    }

    @MainActor
    func testBundledModelsOpen() throws {
        let app = XCUIApplication()
        app.launch()

        // RealityKit's first scene in a process takes about a second, and several on a freshly
        // booted simulator; open one model untimed so the times below are the app's own.
        let warmUp = open(Self.models[0], in: app, within: 60)
        print("Warm-up: \(Self.models[0]) opened in \(warmUp) s")

        for name in Self.models {
            let elapsed = open(name, in: app, within: Self.limit * 3)
            print("\(name) opened in \(elapsed) s")
            XCTAssertLessThan(elapsed, Self.limit, "\(name) opened in \(elapsed) s")

            let shot = XCTAttachment(screenshot: app.screenshot())
            shot.name = name
            shot.lifetime = .keepAlways
            add(shot)
        }
    }

    /// A small file is on screen within a second, from the start of reading to the first
    /// frame, as the sample's benchmark measures it: into a scene already on screen, so building
    /// the view isn't counted, and after RealityKit's first scene, which it times on its own row.
    @MainActor
    func testSmallFilesOnScreenWithinASecond() throws {
        let app = XCUIApplication()
        app.launch()
        showModels(in: app)
        app.buttons["Benchmark"].firstMatch.tap()
        let run = app.buttons["Run"].firstMatch
        XCTAssertTrue(run.waitForExistence(timeout: 10))
        run.tap()
        for file in ["Pair.3mf", "Cube.glb"] {
            let row = app.descendants(matching: .any).matching(identifier: file).firstMatch
            XCTAssertTrue(row.waitForExistence(timeout: 120), "\(file) was timed")
            let value = try XCTUnwrap(row.value as? String)
            let milliseconds = try XCTUnwrap(Int(value.split(separator: " ")[0]))
            print("\(file) on screen in \(milliseconds) ms")
            XCTAssertLessThan(milliseconds, 1000, "\(file) on screen in \(milliseconds) ms")
        }
        let shot = XCTAttachment(screenshot: app.screenshot())
        shot.name = "Benchmark"
        shot.lifetime = .keepAlways
        add(shot)
    }

    /// Opens a model from the list and returns the seconds from the end of the tap until its 3D
    /// view and its Share button are there.
    @MainActor
    private func open(_ name: String, in app: XCUIApplication, within timeout: TimeInterval) -> TimeInterval {
        showModels(in: app)
        let row = app.buttons[name].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), "\(name) is listed")

        row.tap()
        // The clock starts once tap() returns (Alex, 2026-12-18): the time measures the app
        // opening the model, not XCUITest's own tap-and-wait-for-idle overhead, which varies
        // with the runner. The in-app benchmark (testSmallFilesOnScreenWithinASecond) checks the
        // speed too.
        let start = Date()
        let view = app.descendants(matching: .any).matching(NSPredicate(format: "label == '3D View'")).firstMatch
        XCTAssertTrue(view.waitForExistence(timeout: timeout), "\(name)'s 3D view appears")
        // The Share button is there from the start and is enabled once the model is ready.
        let share = app.buttons.matching(NSPredicate(format: "identifier == 'Share' AND enabled == true")).firstMatch
        if !share.waitForExistence(timeout: timeout) {
            let tree = XCTAttachment(string: app.debugDescription)
            tree.name = "Elements when \(name) couldn't be shared"
            tree.lifetime = .keepAlways
            add(tree)
            XCTFail("\(name) can be shared")
        }
        return Date().timeIntervalSince(start)
    }

    /// Brings the list of models on screen: back on iPhone; on iPad it's the sidebar.
    @MainActor
    private func showModels(in app: XCUIApplication) {
        if app.staticTexts["Models"].firstMatch.isHittable { return }
        let back = app.navigationBars.buttons.matching(NSPredicate(format: "label IN {'Models', 'Back'}")).firstMatch
        let sidebar = app.buttons["Show Sidebar"].firstMatch
        if back.exists {
            back.tap()
        } else if sidebar.exists {
            sidebar.tap()
        }
    }
}
