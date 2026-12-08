import UIKit

struct KeyboardPalette {
    let background: UIColor
    let key: UIColor
    let control: UIColor
    let primary: UIColor
    let text: UIColor
    let secondaryText: UIColor
    let primaryText: UIColor

    init(style: UIUserInterfaceStyle) {
        if style == .dark {
            if #available(iOS 26.0, *) {
                // Dominant face and tray colors in the original iOS 26.5
                // dark-mode screenshot, before video compression.
                key = UIColor(white: 61.0 / 255, alpha: 1)
                background = UIColor(white: 23.0 / 255, alpha: 1)
                control = key
            } else {
                background = UIColor(red: 0.11, green: 0.11, blue: 0.12, alpha: 1)
                key = UIColor(red: 0.32, green: 0.32, blue: 0.33, alpha: 1)
                control = UIColor(red: 0.22, green: 0.22, blue: 0.23, alpha: 1)
            }
            primary = .white
            text = .white
            secondaryText = UIColor(white: 0.68, alpha: 1)
            primaryText = .black
        } else {
            key = .white
            if #available(iOS 26.0, *) {
                background = UIColor(red: 226.0/255, green: 228.0/255, blue: 232.0/255, alpha: 1)
                control = key
            } else {
                background = UIColor(red: 0.88, green: 0.89, blue: 0.91, alpha: 1)
                control = UIColor(red: 0.75, green: 0.77, blue: 0.80, alpha: 1)
            }
            primary = .black
            text = .black
            secondaryText = UIColor(white: 0.42, alpha: 1)
            primaryText = .white
        }
    }
}
