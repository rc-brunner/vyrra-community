import XCTest
@testable import Vyrra

final class KeyboardGeometryTests: XCTestCase {
    func testPreferredContentHeightClosesExactly() {
        XCTAssertEqual(
            KeyboardGeometry.preferredContentHeight,
            KeyboardGeometry.topInset
                + KeyboardGeometry.commandBarHeight
                + KeyboardGeometry.sectionGap
                + KeyboardGeometry.keyRowsHeight
                + KeyboardGeometry.bottomInset,
            accuracy: 0.001
        )
        XCTAssertEqual(KeyboardGeometry.preferredContentHeight, 262, accuracy: 0.001)
    }

    func testToolbarKeepsControlsTappableWithoutOversizing() {
        XCTAssertEqual(KeyboardGeometry.compactKeyHeight, 44, accuracy: 0.001)
        XCTAssertGreaterThanOrEqual(KeyboardGeometry.compactKeyHeight, 44)
        XCTAssertEqual(KeyboardGeometry.commandBarHeight, 44, accuracy: 0.001)
        XCTAssertEqual(KeyboardGeometry.primaryControlSize, 44, accuracy: 0.001)
        XCTAssertLessThanOrEqual(
            KeyboardGeometry.primaryControlSize,
            KeyboardGeometry.commandBarHeight
        )
    }

    func testAlphabetRowsHaveEqualHeightWithoutChangingSymbolRows() {
        let alphabetRows = Array(repeating: KeyboardGeometry.letterKeyHeight, count: 3)
        let symbolRows = [
            KeyboardGeometry.compactKeyHeight,
            KeyboardGeometry.compactKeyHeight,
            KeyboardGeometry.keyHeight,
            KeyboardGeometry.keyHeight
        ]

        XCTAssertEqual(alphabetRows, [44, 44, 44])
        XCTAssertEqual(symbolRows, [44, 44, 44, 44])
        XCTAssertEqual(KeyboardGeometry.letterKeyRowsHeight, KeyboardGeometry.keyRowsHeight)
        XCTAssertEqual(KeyboardGeometry.symbolKeyRowsHeight, KeyboardGeometry.keyRowsHeight)
        XCTAssertEqual(KeyboardGeometry.preferredContentHeight, 262, accuracy: 0.001)
    }

    func testTenKeyRowsRemainTappableAtSupportedPortraitAndLandscapeWidths() {
        for width in containerWidths {
            let frames = KeyboardGeometry.frames(
                for: Array(repeating: 1, count: 10),
                in: CGRect(x: 0, y: 0, width: width, height: KeyboardGeometry.compactKeyHeight)
            )

            XCTAssertEqual(frames.count, 10)
            XCTAssertGreaterThanOrEqual(frames.map(\.width).min() ?? 0, 23)
            XCTAssertEqual(frames.last?.maxX ?? 0, width, accuracy: 0.001)
        }
    }

    private let containerWidths: [CGFloat] = [292, 315, 347, 374, 402, 858]

    func testTenKeyRowsFillEverySupportedWidthWithoutOverlap() {
        for width in containerWidths {
            let bounds = CGRect(x: 0, y: 0, width: width, height: KeyboardGeometry.compactKeyHeight)
            let frames = KeyboardGeometry.frames(for: Array(repeating: 1, count: 10), in: bounds)

            XCTAssertEqual(frames.count, 10)
            XCTAssertEqual(frames.first!.minX, bounds.minX, accuracy: 0.001)
            XCTAssertEqual(frames.last!.maxX, bounds.maxX, accuracy: 0.001)
            assertConsistentGaps(frames)
            assertNoOverlap(frames)
            XCTAssertTrue(frames.allSatisfy { $0.width >= 23 })
            XCTAssertTrue(frames.allSatisfy { $0.height == KeyboardGeometry.compactKeyHeight })
        }
    }

    func testHomeRowIsCenteredAndMatchesTopRowKeyWidth() {
        for width in containerWidths {
            let bounds = CGRect(x: 0, y: 0, width: width, height: KeyboardGeometry.keyHeight)
            let topFrames = KeyboardGeometry.frames(for: Array(repeating: 1, count: 10), in: bounds)
            let homeFrames = KeyboardGeometry.frames(
                for: Array(repeating: 1, count: 9),
                in: bounds,
                referenceUnitCount: 10
            )

            XCTAssertEqual(homeFrames.count, 9)
            XCTAssertEqual(homeFrames.first!.width, topFrames.first!.width, accuracy: 0.001)
            XCTAssertEqual(homeFrames.first!.minX, bounds.maxX - homeFrames.last!.maxX, accuracy: 0.001)
            XCTAssertGreaterThan(homeFrames.first!.minX, 0)
            assertConsistentGaps(homeFrames)
            assertNoOverlap(homeFrames)
        }
    }

    func testWeightedRowsPreserveRatiosAndFillWidth() {
        let weights: [CGFloat] = [1.25, 1, 1, 1, 1, 1, 1, 1, 1.25]

        for width in containerWidths {
            let bounds = CGRect(x: 0, y: 0, width: width, height: KeyboardGeometry.keyHeight)
            let frames = KeyboardGeometry.frames(for: weights, in: bounds)

            XCTAssertEqual(frames.first!.minX, bounds.minX, accuracy: 0.001)
            XCTAssertEqual(frames.last!.maxX, bounds.maxX, accuracy: 0.001)
            XCTAssertEqual(frames.first!.width / frames[1].width, 1.25, accuracy: 0.001)
            XCTAssertEqual(frames.last!.width / frames[1].width, 1.25, accuracy: 0.001)
            assertConsistentGaps(frames)
            assertNoOverlap(frames)
        }
    }

    func testBottomLettersMatchTheTopRowWidthAndStayCentered() {
        for width in containerWidths {
            let bounds = CGRect(x: 0, y: 0, width: width, height: 44)
            let top = KeyboardGeometry.frames(for: Array(repeating: 1, count: 10), in: bounds)
            let bottom = KeyboardGeometry.letterControlFrames(in: bounds)
            XCTAssertEqual(bottom.count, 9)
            XCTAssertEqual(bottom[1].width, top[0].width, accuracy: 0.001)
            XCTAssertEqual(bottom[1].minX, width - bottom[7].maxX, accuracy: 0.001)
            XCTAssertEqual(bottom[0].minX, 0, accuracy: 0.001)
            XCTAssertEqual(bottom[8].maxX, width, accuracy: 0.001)
            assertNoOverlap(bottom)
        }
    }

    func testExistingKeyboardPreferencesKeepPreviewAndOptOutOfTypingHaptics() throws {
        let legacy = Data(#"{"size":"large","textSize":"small","hapticsEnabled":true}"#.utf8)
        var prefs = try JSONDecoder().decode(KeyboardAppearancePreferences.self, from:legacy)
        XCTAssertTrue(prefs.showsCharacterPreview); XCTAssertFalse(prefs.showsControlPreview); XCTAssertFalse(prefs.playsTypingHaptics)
        XCTAssertTrue(prefs.usesSmartQuotes)
        prefs.smartQuotesEnabled = false; XCTAssertFalse(prefs.usesSmartQuotes)
        prefs.typingHapticsEnabled = true; prefs.characterPreviewEnabled = false
        XCTAssertEqual(try JSONDecoder().decode(KeyboardAppearancePreferences.self, from: JSONEncoder().encode(prefs)), prefs)
        XCTAssertTrue(prefs.playsTypingHaptics); XCTAssertFalse(prefs.showsCharacterPreview)
        prefs.hapticsEnabled = false; XCTAssertFalse(prefs.playsTypingHaptics)
    }

    func testStandardPhonePitchMatchesMeasuredUSKeyboard() {
        for (width, pitch): (CGFloat, CGFloat) in [(402, 54), (440, 56), (874, 40)] {
            let layout = KeyboardPhoneLayout.profile(width: width, phone: true, systemMajorVersion: 27)
            XCTAssertEqual(layout.keyHeight(size: .standard) + layout.gap(size: .standard), pitch)
            XCTAssertGreaterThan(layout.contentHeight(size: .large), layout.contentHeight(size: .standard))
        }
        XCTAssertEqual(KeyboardPhoneLayout.profile(width: 874, phone: false, systemMajorVersion: 27), .regular)
        XCTAssertEqual(KeyboardPhoneLayout.landscape.sideInset(width:874, screenWidth:874),79)
        XCTAssertEqual(KeyboardPhoneLayout.landscape.sideInset(width:724, screenWidth:874)+75,79)
    }

    func testPortraitFaceMetricsPreserveAppleRowPitchAndTheUsableDockBoundary() {
        let plus = KeyboardPhoneLayout.widePortrait.rows(size: .standard, phone: true, os: 26)
        XCTAssertEqual(plus.letter, 45); XCTAssertEqual(plus.action, 45)
        XCTAssertEqual(plus.letter + plus.gap, 56)
        XCTAssertEqual(plus.rowsHeight + plus.bottom, 218)
        let pro = KeyboardPhoneLayout.regular.rows(size: .standard, phone: true, os: 27)
        XCTAssertEqual(pro.letter, 43); XCTAssertEqual(pro.letter + pro.gap, 54)
        XCTAssertEqual((pro.letter + pro.action)/2 + pro.actionGap, 54)
        XCTAssertEqual(pro.action + pro.actionFaceRise, 39)
        XCTAssertEqual(pro.rowsHeight + pro.bottom, 201)
        for (size, phone, os): (KeyboardSize, Bool, Int) in [(.large, true, 27), (.standard, false, 27), (.standard, true, 18)] {
            let metrics = KeyboardPhoneLayout.regular.rows(size: size, phone: phone, os: os)
            XCTAssertEqual(metrics.action, metrics.letter); XCTAssertEqual(metrics.actionFaceRise, 0)
        }
    }

    func testLandscapeRowsMatchTheSystemVersionOnTheSamePhone() {
        for viewport: CGFloat in [698, 724, 932] {
            let v26 = KeyboardPhoneLayout.profile(width: viewport, phone: true, systemMajorVersion: 26)
            let v27 = KeyboardPhoneLayout.profile(width: viewport, phone: true, systemMajorVersion: 27)
            XCTAssertTrue(v26.isLandscape)
            XCTAssertTrue(v27.isLandscape)
            XCTAssertEqual(v26.keyHeight(size: .standard) + v26.gap(size: .standard), 35.25)
            XCTAssertEqual(v27.keyHeight(size: .standard) + v27.gap(size: .standard), 40)
            XCTAssertEqual(v26.rowsHeight(size: .standard), 133)
            XCTAssertEqual(v26.sideInset(width: viewport, screenWidth: 932),
                           v27.sideInset(width: viewport, screenWidth: 932))
            XCTAssertLessThan(v26.rowsHeight(size: .compact), v26.rowsHeight(size: .standard))
            XCTAssertLessThan(v26.rowsHeight(size: .standard), v26.rowsHeight(size: .large))
        }
        for os in [18, 26, 27] {
            XCTAssertEqual(KeyboardPhoneLayout.profile(width: 430, phone: true, systemMajorVersion: os), .widePortrait)
            XCTAssertEqual(KeyboardPhoneLayout.profile(width: 932, phone: false, systemMajorVersion: os), .regular)
        }
    }

    func testNumbersAndSymbolsKeepTheSameEdgeControlsAsLetters() {
        for width: CGFloat in [320, 390, 418] {
            let area = CGRect(x: 6, y: 0, width: width, height: 45)
            let letters = KeyboardGeometry.letterControlFrames(in: area)
            let symbols = KeyboardGeometry.symbolControlFrames(in: area)
            XCTAssertEqual(symbols.count, 7)
            XCTAssertEqual(symbols.first, letters.first); XCTAssertEqual(symbols.last, letters.last)
            XCTAssertEqual(symbols[1].minX, letters[1].minX)
            XCTAssertEqual(symbols[5].maxX, letters[7].maxX, accuracy: 0.001)
            assertNoOverlap(symbols)
        }
    }

    func testActionRowSplitPointsFollowTheLetterGridAtBothWidths() {
        for width: CGFloat in [390, 428] {
            let frame = CGRect(x: 6, y: 0, width: width, height: 44)
            let unit = (width + KeyboardGeometry.keyGap) / 10
            for cells: [CGFloat] in [[2.5, 5, 2.5], [1.25, 1.25, 5, 2.5], [2.5, 3, 1, 1, 2.5], [2, 6, 2]] {
                let caps = KeyboardGeometry.actionRowFrames(cells: cells, in: frame)
                XCTAssertEqual(caps.count, cells.count)
                XCTAssertEqual(caps[1].minX, frame.minX + cells[0] * unit, accuracy: 0.001)
                XCTAssertEqual(caps.last!.maxX, frame.maxX, accuracy: 0.001)
                assertConsistentGaps(caps); assertNoOverlap(caps)
            }
        }
    }

    func testInvalidGeometryReturnsNoFrames() {
        let bounds = CGRect(x: 0, y: 0, width: 320, height: KeyboardGeometry.keyHeight)

        XCTAssertTrue(KeyboardGeometry.frames(for: [], in: bounds).isEmpty)
        XCTAssertTrue(KeyboardGeometry.frames(for: [1, 0, 1], in: bounds).isEmpty)
        XCTAssertTrue(KeyboardGeometry.frames(for: [1, -1, 1], in: bounds).isEmpty)
        XCTAssertTrue(KeyboardGeometry.frames(for: [1], in: .zero).isEmpty)
    }

    private func assertConsistentGaps(
        _ frames: [CGRect],
        file: StaticString = #filePath,
        line: UInt = #line
    ) {
        for index in frames.indices.dropLast() {
            XCTAssertEqual(
                frames[index + 1].minX - frames[index].maxX,
                KeyboardGeometry.keyGap,
                accuracy: 0.001,
                file: file,
                line: line
            )
        }
    }

    private func assertNoOverlap(
        _ frames: [CGRect],
        file: StaticString = #filePath,
        line: UInt = #line
    ) {
        for index in frames.indices.dropLast() {
            XCTAssertGreaterThanOrEqual(
                frames[index + 1].minX,
                frames[index].maxX,
                file: file,
                line: line
            )
        }
    }
}
