import CoreGraphics
import Foundation

enum KeyboardSize: String, Codable, CaseIterable, Identifiable {
    case compact, standard, large
    var id: String { rawValue }
    var title: String { rawValue.capitalized }

    func rowHeight(_ standardHeight: CGFloat) -> CGFloat {
        switch self {
        case .compact: max(44, standardHeight - 6)
        case .standard: standardHeight
        case .large: standardHeight + 10
        }
    }

    var rowGap: CGFloat { self == .compact ? 6 : KeyboardGeometry.rowGap }

    var keyRowsHeight: CGFloat {
        max(
            rowHeight(KeyboardGeometry.compactKeyHeight) * 2 + rowHeight(KeyboardGeometry.keyHeight) * 2,
            rowHeight(KeyboardGeometry.letterKeyHeight) * 3 + rowHeight(KeyboardGeometry.keyHeight)
        ) + rowGap * 3
    }

    var contentHeight: CGFloat {
        KeyboardGeometry.preferredContentHeight - KeyboardGeometry.keyRowsHeight + keyRowsHeight
    }
}

enum KeyboardTextSize: String, Codable, CaseIterable, Identifiable {
    case small, standard, large
    var id: String { rawValue }
    var title: String { rawValue.capitalized }
    var scale: CGFloat {
        switch self {
        case .small: 0.88
        case .standard: 1
        case .large: 1.18
        }
    }
}

struct KeyboardAppearancePreferences: Codable, Equatable {
    var size: KeyboardSize = .standard
    var textSize: KeyboardTextSize = .standard
    // Optional for compatibility with preferences saved before this setting.
    var hapticsEnabled: Bool? = nil
    var characterPreviewEnabled: Bool? = nil
    var controlPreviewEnabled: Bool? = nil
    var showsControlPreview: Bool { showsCharacterPreview && controlPreviewEnabled == true }
    var smartQuotesEnabled: Bool? = nil
    var usesSmartQuotes: Bool { smartQuotesEnabled ?? true }
    var typingHapticsEnabled: Bool? = nil
    var showsCharacterPreview: Bool { characterPreviewEnabled ?? true }
    var playsTypingHaptics: Bool { typingHapticsEnabled == true && hapticsEnabled != false }
}

/// The standard English key faces, measured in a blank iPhone editor. Row pitch
/// includes the gap. Hit testing includes the clear space between faces.
enum KeyboardPhoneLayout: Equatable {
    case regular, widePortrait, landscape, shortLandscape

    var isLandscape: Bool { self == .landscape || self == .shortLandscape }

    static func profile(width: CGFloat, phone: Bool, systemMajorVersion: Int) -> Self {
        guard phone else { return .regular }
        if width >= 600 {
            // The same phone uses a 35.25 pt row pitch in iOS 26 and 40 pt in iOS 27.
            return systemMajorVersion == 26 ? .shortLandscape : .landscape
        }
        return width >= 428 ? .widePortrait : .regular
    }

    func keyHeight(size: KeyboardSize) -> CGFloat {
        if self == .shortLandscape { return size == .large ? 33.25 : 27.25 }
        if self == .landscape { return size == .large ? 38 : 32 }
        return size.rowHeight(self == .widePortrait ? 46 : 44)
    }

    func gap(size: KeyboardSize) -> CGFloat {
        isLandscape ? (size == .compact ? 6 : 8) : size.rowGap
    }

    func rowsHeight(size: KeyboardSize) -> CGFloat { 4 * keyHeight(size: size) + 3 * gap(size: size) }
    func contentHeight(size: KeyboardSize) -> CGFloat {
        KeyboardGeometry.preferredContentHeight - KeyboardGeometry.keyRowsHeight + rowsHeight(size: size)
    }
    /// The extension ends above the system keyboard switcher. On the measured
    /// iOS 27 portrait host its bottom edge is four points above Apple's key face.
    func rows(size: KeyboardSize, phone: Bool, os: Int) -> KeyboardRowMetrics {
        let height = keyHeight(size: size), spacing = gap(size: size)
        guard phone, !isLandscape, size == .standard, os == 26 || os == 27 else {
            return .init(letter: height, action: height, gap: spacing, actionGap: spacing,
                         bottom: KeyboardGeometry.bottomInset, actionFaceRise: 0)
        }
        let face = height - 1, gap = spacing + 1
        if os == 27 {
            // Preserve all four touch centers. Give the action faces four extra
            // points above their logical frame, inside the gap we own.
            return .init(letter: face, action: face - 8, gap: gap, actionGap: gap + 4,
                         bottom: 0, actionFaceRise: 4)
        }
        return .init(letter: face, action: face, gap: gap, actionGap: gap, bottom: 5, actionFaceRise: 0)
    }
    func sideInset(width: CGFloat, screenWidth: CGFloat) -> CGFloat {
        guard isLandscape else { return KeyboardGeometry.horizontalInset }
        // Some keyboard hosts have already inset the entire extension window.
        // The native keyboard's margin is measured from the physical display.
        let display = max(width, screenWidth)
        return max(4, (display * 0.09).rounded() - (display - width) / 2)
    }
}

struct KeyboardRowMetrics: Equatable {
    let letter, action, gap, actionGap, bottom, actionFaceRise: CGFloat
    var rowsHeight: CGFloat { 3 * letter + action + 2 * gap + actionGap }
    var contentHeight: CGFloat {
        KeyboardGeometry.topInset + KeyboardGeometry.commandBarHeight + KeyboardGeometry.sectionGap + rowsHeight + bottom
    }
}

enum KeyboardGeometry {
    static let horizontalInset: CGFloat = 6
    static let topInset: CGFloat = 4
    static let bottomInset: CGFloat = 4
    static let sectionGap: CGFloat = 4
    static let commandBarHeight: CGFloat = 44
    static let primaryControlSize: CGFloat = 44
    static let secondaryControlSize: CGFloat = 44
    static let compactKeyHeight: CGFloat = 44
    static let letterKeyHeight: CGFloat = 44
    static let keyHeight: CGFloat = 44
    static let keyGap: CGFloat = 6
    static let rowGap: CGFloat = 10
    static let cornerRadius: CGFloat = 8
    static let symbolKeyRowsHeight = (compactKeyHeight * 2) + (keyHeight * 2) + (rowGap * 3)
    static let letterKeyRowsHeight = (letterKeyHeight * 3) + keyHeight + (rowGap * 3)
    static let keyRowsHeight = max(symbolKeyRowsHeight, letterKeyRowsHeight)
    static let preferredContentHeight = topInset
        + commandBarHeight
        + sectionGap
        + keyRowsHeight
        + bottomInset

    /// Seven letters align with the ten-key row; shift and delete stay at the edges.
    static func letterControlFrames(in bounds: CGRect) -> [CGRect] {
        let letters = frames(for: Array(repeating: 1, count: 7), in: bounds, referenceUnitCount: 10)
        guard letters.count == 7, let first = letters.first, let last = letters.last else { return [] }
        let controlWidth = min((first.width + keyGap) * 1.3 - keyGap, first.minX - bounds.minX - keyGap)
        guard controlWidth > 0 else { return [] }
        return [CGRect(x: bounds.minX, y: bounds.minY, width: controlWidth, height: bounds.height)]
            + letters
            + [CGRect(x: bounds.maxX - controlWidth, y: last.minY, width: controlWidth, height: bounds.height)]
    }

    /// The five punctuation faces share the same interior span as the seven
    /// bottom-row letters. Both page keys line up with Shift and Delete.
    static func symbolControlFrames(in bounds: CGRect) -> [CGRect] {
        let letter = letterControlFrames(in: bounds)
        guard letter.count == 9 else { return [] }
        let interior = CGRect(x: letter[1].minX, y: bounds.minY,
                              width: letter[7].maxX - letter[1].minX, height: bounds.height)
        return [letter[0]] + frames(for: Array(repeating: 1, count: 5), in: interior) + [letter[8]]
    }

    /// Each weight counts cells including the following gap. The outside edges
    /// and split points of Space/123/Return then line up with the letter grid.
    static func actionRowFrames(cells: [CGFloat], in bounds: CGRect) -> [CGRect] {
        let total = cells.reduce(0, +)
        guard total > 0, bounds.width > 0, bounds.height > 0,
              cells.allSatisfy({ $0 > 0 }) else { return [] }
        let unit = (bounds.width + keyGap) / total
        var x = bounds.minX
        return cells.map { count in
            defer { x += count * unit }
            return CGRect(x: x, y: bounds.minY, width: max(0, count * unit - keyGap), height: bounds.height)
        }
    }

    static func frames(
        for weights: [CGFloat],
        in bounds: CGRect,
        gap: CGFloat = keyGap,
        referenceUnitCount: CGFloat? = nil
    ) -> [CGRect] {
        guard !weights.isEmpty,
              bounds.width > 0,
              bounds.height > 0,
              gap >= 0,
              weights.allSatisfy({ $0 > 0 }) else {
            return []
        }

        let totalWeight = weights.reduce(0, +)
        let gapWidth = gap * CGFloat(weights.count - 1)
        let availableWidth = bounds.width - gapWidth
        guard availableWidth > 0 else { return [] }

        var unitWidth = availableWidth / totalWeight
        var contentWidth = bounds.width

        if let referenceUnitCount, referenceUnitCount >= totalWeight {
            let referenceGapWidth = gap * max(0, referenceUnitCount - 1)
            let referenceAvailableWidth = bounds.width - referenceGapWidth
            if referenceAvailableWidth > 0 {
                let referenceUnitWidth = referenceAvailableWidth / referenceUnitCount
                let proposedContentWidth = (referenceUnitWidth * totalWeight) + gapWidth
                if proposedContentWidth <= bounds.width {
                    unitWidth = referenceUnitWidth
                    contentWidth = proposedContentWidth
                }
            }
        }

        var x = bounds.minX + ((bounds.width - contentWidth) / 2)
        let contentMaxX = x + contentWidth

        return weights.enumerated().map { index, weight in
            let width = index == weights.count - 1
                ? max(0, contentMaxX - x)
                : unitWidth * weight
            defer { x += width + gap }
            return CGRect(x: x, y: bounds.minY, width: width, height: bounds.height)
        }
    }
}
