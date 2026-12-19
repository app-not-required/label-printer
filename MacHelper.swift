import AppKit

// Treat every URL as untrusted. Only accept known sizes and exact-size bitmaps.
// Printer commands are generated locally after the user reviews the pixels.
struct LabelRequest {
    let stock: Stock
    let name: String
    let bitmap: [UInt8]

    init?(_ url: URL) {
        let parts = url.path.split(separator: "/")
        guard url.scheme == "labelpress-hp6", url.host == "print", parts.count == 2,
              url.absoluteString.utf8.count <= 12000, let stock = Stock(String(parts[0])),
              let binary = Data(base64Encoded: String(parts[1])
                .replacingOccurrences(of: "-", with: "+")
                .replacingOccurrences(of: "_", with: "/")
                .paddingBase64),
              binary.count == stock.length * stock.height / 8,
              binary.contains(where: { $0 != 0 }) else { return nil }
        self.stock = stock
        name = stock.gap ? "\(parts[0]) mm die-cut" : "\(stock.length / 8) mm continuous"
        bitmap = Array(binary)
    }

    func black(_ x: Int, _ y: Int) -> Bool {
        let i = y * stock.length + x
        return bitmap[i / 8] & (128 >> (i % 8)) != 0
    }

    func preview() -> NSImage {
        let image = NSImage(size: NSSize(width: stock.length, height: stock.height))
        image.lockFocus()
        NSColor.white.setFill()
        NSRect(origin: .zero, size: image.size).fill()
        NSColor.black.setFill()
        for y in 0..<stock.height {
            for x in 0..<stock.length where black(x, y) {
                NSRect(x:x, y:stock.height-y-1, width:1, height:1).fill()
            }
        }
        image.unlockFocus()
        return image
    }
}

private extension String {
    var paddingBase64: String { self + String(repeating: "=", count: (4 - utf8.count % 4) % 4) }
}

func choosePrinter(_ choices: [String]) -> Int {
    let alert = NSAlert()
    alert.messageText = "Choose a printer"
    alert.informativeText = "VCKHRRY appears as HP6-C. The last six characters identify the printer on this Mac. If you’re unsure, cancel and turn off the other printers."
    let menu = NSPopUpButton(frame:NSRect(x:0,y:0,width:300,height:30), pullsDown:false)
    menu.addItems(withTitles:choices)
    alert.accessoryView = menu
    alert.addButton(withTitle:"Cancel")
    alert.addButton(withTitle: mode == "print" ? "Print" : "Check printer")
    NSApp.activate(ignoringOtherApps:true)
    guard alert.runModal() == .alertSecondButtonReturn, choices.indices.contains(menu.indexOfSelectedItem) else { exit(0) }
    return menu.indexOfSelectedItem
}

func helperResult(_ message: String, failed: Bool, possiblySent: Bool) {
    let alert = NSAlert()
    alert.messageText = failed ? "HP6-C • Check printer" : "HP6-C"
    alert.informativeText = message + (failed && possiblySent ? " Check the label before retrying." : "")
    NSApp.activate(ignoringOtherApps: true)
    alert.runModal()
}

final class Helper: NSObject, NSApplicationDelegate {
    private var handling = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        if arguments == ["--register"] { exit(0) }
        if !handling {
            handling = true
            helperResult("Ready for Label Printer. Use Check printer or Print with Mac helper in your browser.", failed:false, possiblySent:false)
            exit(0)
        }
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        guard !handling, urls.count == 1, let url = urls.first else { return }
        handling = true
        if url.absoluteString == "labelpress-hp6://status" || url.absoluteString == "labelpress-hp6://status/" {
            mode = "status"
        } else if let job = LabelRequest(url) {
            let alert = NSAlert()
            alert.messageText = "Print one label?"
            alert.informativeText = job.name + ". Confirm only if you requested this label."
            let view = NSImageView(frame:NSRect(x:0,y:0,width:340,height:112))
            view.imageScaling = .scaleProportionallyUpOrDown
            view.image = job.preview()
            alert.accessoryView = view
            alert.addButton(withTitle:"Cancel")
            alert.addButton(withTitle:"Choose printer…")
            application.activate(ignoringOtherApps:true)
            guard alert.runModal() == .alertSecondButtonReturn else { exit(0) }
            mode = "print"
            probe.commands = job.stock.job(job.stock.raster(isBlack: job.black))
        } else {
            helperResult("Invalid label request.", failed:true, possiblySent:false)
            exit(1)
        }
        probe.start()
        DispatchQueue.main.asyncAfter(deadline:.now()+45) { probe.finish("Timed out.") }
    }
}

func startHelper() {
    if arguments.count == 2 && arguments[0] == "--validate" {
        guard let url = URL(string: arguments[1]), let job = LabelRequest(url) else { exit(1) }
        print(job.stock.job(job.stock.raster(isBlack: job.black)).enumerated().flatMap { $0.element.encoded(sequence: $0.offset + 2) }.map { String(format:"%02x",$0) }.joined())
        exit(0)
    }
    let app = NSApplication.shared
    let delegate = Helper()
    app.delegate = delegate
    withExtendedLifetime(delegate) { app.run() }
}
