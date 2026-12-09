import XCTest

/// Taps through the screens the way a person would, with made-up data, so
/// the Simulator's video shows the animations: the copy tick, the star, the
/// filter chips, a shown password, the code's last seconds, the Generator
/// and the security score. It checks nothing; the video is the result.
final class AnimationTour: XCTestCase {
    override func setUp() {
        continueAfterFailure = true
    }

    func testTour() {
        // The list: filter chips.
        var app = open("vaults")
        wait(1.5)
        tap(app, "Logins"); wait(1.2)
        tap(app, "Cards"); wait(1.2)
        tap(app, "All"); wait(1.5)

        // An item: copy, favourite, show the password, and the code's
        // ring counting down into its last seconds.
        app = open("item")
        wait(1.2)
        tap(app, "Copy Password"); wait(1.8)
        tap(app, "Remove from favourites"); wait(1.2)
        tap(app, "Add to favourites"); wait(1.2)
        tap(app, "Show Password"); wait(2)
        wait(13)

        // The Generator: new passwords roll in, copy, the slider.
        app = open("generator")
        wait(1.2)
        tap(app, "New one"); wait(1.2)
        tap(app, "New one"); wait(1.2)
        tap(app, "Copy"); wait(1.8)
        let slider = app.sliders.firstMatch
        if slider.waitForExistence(timeout: 3) { slider.adjust(toNormalizedSliderPosition: 0.6); wait(1.5) }

        // Security: the score counts up.
        _ = open("security")
        wait(3)

        // Settings: the AutoFill section, and the Lock after dropdown.
        app = open("settings")
        wait(1.5)
        tap(app, "Unlocking"); wait(1.2)
        tap(app, "Lock after"); wait(1.5)
        app.tap(); wait(0.8)
        app.swipeUp(); wait(1.5)

        // Editing: the keyboard's Next key moves through the fields.
        app = open("edit")
        wait(1.2)
        let name = app.textFields.firstMatch
        if name.waitForExistence(timeout: 3) {
            name.tap(); wait(1)
            app.keyboards.buttons["Next"].firstMatch.tapIfThere(); wait(1)
            app.keyboards.buttons["Next"].firstMatch.tapIfThere(); wait(1.2)
        }

        // Unlocking: the Face ID screen and the grey "other way" button.
        app = open("unlock")
        wait(1.5)
        tap(app, "Use master password"); wait(1.5)
        tap(app, "Use Face ID"); wait(1.2)

        // Lots of items, sorted A–Z, with the letter strip.
        app = open("vaults", data: "lots")
        wait(1.5)
        app.swipeUp(); wait(1.2)
        app.swipeDown(); wait(1.5)
    }

    private func open(_ screen: String, data: String = "usual") -> XCUIApplication {
        let app = XCUIApplication()
        // The usual text size, whatever an earlier screenshot pass left set.
        app.launchArguments = ["-BBPreview", screen, "-BBData", data,
                               "-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryL"]
        app.launch()
        return app
    }

    /// Taps the button whose label contains `label`, if it turns up.
    private func tap(_ app: XCUIApplication, _ label: String) {
        let button = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", label)).firstMatch
        if button.waitForExistence(timeout: 3) { button.tap() }
    }

    private func wait(_ seconds: Double) {
        Thread.sleep(forTimeInterval: seconds)
    }
}

private extension XCUIElement {
    func tapIfThere() {
        if waitForExistence(timeout: 2) { tap() }
    }
}
