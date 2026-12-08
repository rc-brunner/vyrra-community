import UIKit

/// Only field traits and the text immediately around the caret are used. Never persisted.
enum KeyboardInputPolicy {
    static func startsWithNumbers(_ type: UIKeyboardType) -> Bool {
        [.numberPad, .decimalPad, .numbersAndPunctuation, .asciiCapableNumberPad, .phonePad].contains(type)
    }

    static func capitalizes(_ type: UITextAutocapitalizationType, before context: String?, hasText: Bool) -> Bool {
        guard type != .none else { return false }
        if type == .allCharacters { return true }
        // Hosts report nil for an empty field, but also mid-text when they can't
        // say (Mail after a paste), so nil is only a start in an empty field.
        guard let context else { return !hasText }
        guard let last = context.last else { return true }
        if last.isNewline { return true }
        if type == .words { return last.isWhitespace }
        guard last.isWhitespace else { return false }
        let preceding = context.trimmingCharacters(in: .whitespaces)
        guard let lastContent = preceding.last else { return true }
        return lastContent.isNewline || ".!?".contains(lastContent)
    }

    static func smartQuotesAllowed(_ trait: UITextSmartQuotesType, type: UIKeyboardType, enabled: Bool) -> Bool {
        guard enabled, trait != .no else { return false }
        if trait == .yes { return true }
        switch type {
        case .default, .twitter, .webSearch: return true
        default: return false
        }
    }

    /// The English keyboard decides the direction of each quote from the
    /// preceding character. Hidden nonempty context is left unchanged.
    static func quotation(_ key: String, previous: Character?, hasContext: Bool) -> String {
        guard hasContext, key == "'" || key == "\"" else { return key }
        let opens = previous.map { c in
            c.isWhitespace || "([{<@“‘—–".contains(c)
        } ?? true
        if key == "'" { return opens ? "‘" : "’" }
        return opens ? "“" : "”"
    }

    static func returnTitle(_ type: UIReturnKeyType) -> String? {
        switch type {
        case .go: "go"
        case .google, .yahoo, .search: "search"
        case .join: "join"
        case .next: "next"
        case .route: "route"
        case .send: "send"
        case .done: "done"
        case .emergencyCall: "emergency call"
        case .continue: "continue"
        default: nil
        }
    }
}

enum KeyboardShiftState {
    case lower, upper, locked
    var isUpper: Bool { self != .lower }

    func tapped(at time: TimeInterval, after previousTap: TimeInterval?) -> Self {
        if self == .locked { return .lower }
        if let previousTap, (0...0.35).contains(time - previousTap) { return .locked }
        return isUpper ? .lower : .upper
    }
}


/// From changes delivered to the same blank iOS editor while holding Delete.
enum KeyboardDeleteCadence {
    static let firstEdit: TimeInterval = 0.10
    static let firstRepeat: TimeInterval = 0.50
    static let characterInterval: TimeInterval = 0.10
    static let characterRepeats = 20
    static let wordInterval: TimeInterval = 0.35

    /// Use only the bounded context before the insertion point. A provider that
    /// hides context or has a selection always receives one ordinary delete.
    static func deletionCount(before context: String?, hasSelection: Bool) -> Int {
        guard !hasSelection, let context, !context.isEmpty else { return 1 }
        let text = String(context.suffix(64))
        var end = text.endIndex
        for _ in 0..<2 {
            let previous = end
            while end > text.startIndex {
                let i = text.index(before: end)
                if !text[i].isWhitespace || text[i].isNewline { break }
                end = i
            }
            if end > text.startIndex {
                let last = text.index(before: end)
                if text[last].isNewline { break }
                var token: Range<String.Index>?
                text.enumerateSubstrings(in: text.startIndex..<end, options: [.byWords, .reverse, .substringNotRequired]) {
                    _, range, _, stop in
                    if range.upperBound == end { token = range }
                    stop = true
                }
                end = token?.lowerBound ?? last
                while end > text.startIndex {
                    let i = text.index(before: end)
                    if !text[i].isWhitespace || text[i].isNewline { break }
                    end = i
                }
            }
            if end == text.startIndex || end == previous { break }
        }
        return max(1, text[end...].count)
    }
}

struct KeyboardCursorMovement {
    // A 45 pt horizontal slide moved nine insertion positions in the on-device
    // English keyboard comparison. Keep fractional movement across reversals.
    private static let pointsPerCharacter: CGFloat = 5
    private var previousStep = 0
    let origin: CGFloat

    init(origin: CGFloat) { self.origin = origin }

    mutating func offset(at position: CGFloat) -> Int {
        let step = Int((position - origin) / Self.pointsPerCharacter)
        defer { previousStep = step }
        return step - previousStep
    }
}
