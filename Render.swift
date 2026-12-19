import AppKit

enum RenderError: String, Error {
    case invalid = "Use one nonempty line of text."
    case tooLong = "The text is too long to fit. Shorten it or choose a longer label."
    case bitmap = "Could not render the label."
    case empty = "The label would be blank."
    case offset = "The requested horizontal adjustment would clip the text."
}

func render(_ text: String, on stock: Stock, preview: URL?, offsetMM: Double = 0) throws -> [UInt8] {
    guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
          text.rangeOfCharacter(from: .newlines) == nil else { throw RenderError.invalid }
    let width = stock.length, height = stock.height
    guard let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: width * 4, bitsPerPixel: 32),
          let pixels = image.bitmapData, let context = NSGraphicsContext(bitmapImageRep: image)
    else { throw RenderError.bitmap }

    let label = text as NSString
    var drawn = false
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = context
    NSColor.white.setFill()
    NSRect(x: 0, y: 0, width: width, height: height).fill()
    for points in stride(from: 66, through: 12, by: -1) {
        let attributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: CGFloat(points), weight: .semibold),
            .foregroundColor: NSColor.black
        ]
        let size = label.size(withAttributes: attributes)
        if size.width + 2 * abs((offsetMM * 8).rounded()) <= CGFloat(width - 12) && size.height <= CGFloat(height - 6) {
            let x = floor((CGFloat(width) - size.width) / 2) + (offsetMM * 8).rounded()
            label.draw(at: NSPoint(x: x,
                                   y: floor((CGFloat(height) - size.height) / 2)), withAttributes: attributes)
            drawn = true
            break
        }
    }
    NSGraphicsContext.restoreGraphicsState()
    guard drawn else { throw offsetMM == 0 ? RenderError.tooLong : RenderError.offset }

    let raster = stock.raster { x, y in
        let offset = y * image.bytesPerRow + x * 4
        let black = pixels[offset] < 150
        for c in 0..<3 { pixels[offset + c] = black ? 0 : 255 }
        return black
    }
    guard raster.contains(where: { $0 != 0 }) else { throw RenderError.empty }
    if let preview {
        guard let png = image.representation(using: .png, properties: [:]) else { throw RenderError.bitmap }
        try png.write(to: preview, options: .atomic)
    }
    return raster
}
