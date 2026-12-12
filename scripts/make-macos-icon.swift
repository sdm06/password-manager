import AppKit
import Foundation

let output = CommandLine.arguments.dropFirst().first.map { URL(fileURLWithPath: $0) }
guard let output else {
    fputs("usage: make-macos-icon.swift OUTPUT.png\n", stderr)
    exit(2)
}

let size = 1024
let bitmap = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: size,
    pixelsHigh: size,
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bytesPerRow: 0,
    bitsPerPixel: 0
)!

NSGraphicsContext.saveGraphicsState()
let context = NSGraphicsContext(bitmapImageRep: bitmap)!
NSGraphicsContext.current = context
context.imageInterpolation = .high
context.shouldAntialias = true

let canvas = NSRect(x: 0, y: 0, width: size, height: size)
let backgroundRect = canvas.insetBy(dx: 28, dy: 28)
let background = NSBezierPath(roundedRect: backgroundRect, xRadius: 218, yRadius: 218)
let gradient = NSGradient(colors: [
    NSColor(calibratedRed: 0.035, green: 0.047, blue: 0.067, alpha: 1),
    NSColor(calibratedRed: 0.067, green: 0.090, blue: 0.125, alpha: 1),
])!
gradient.draw(in: background, angle: -90)

let border = NSBezierPath(roundedRect: backgroundRect, xRadius: 218, yRadius: 218)
border.lineWidth = 10
NSColor(calibratedRed: 0.145, green: 0.188, blue: 0.255, alpha: 1).setStroke()
border.stroke()

// Terminal window: the shell prompt and the key live inside the same frame.
let windowRect = NSRect(x: 120, y: 150, width: 784, height: 724)
let window = NSBezierPath(roundedRect: windowRect, xRadius: 92, yRadius: 92)
NSColor(calibratedRed: 0.071, green: 0.098, blue: 0.137, alpha: 1).setFill()
window.fill()
window.lineWidth = 10
NSColor(calibratedRed: 0.165, green: 0.216, blue: 0.290, alpha: 1).setStroke()
window.stroke()

let titleRule = NSBezierPath()
titleRule.lineWidth = 6
titleRule.move(to: NSPoint(x: 168, y: 790))
titleRule.line(to: NSPoint(x: 856, y: 790))
NSColor(calibratedRed: 0.106, green: 0.145, blue: 0.200, alpha: 1).setStroke()
titleRule.stroke()

let amber = NSColor(calibratedRed: 0.886, green: 0.690, blue: 0.376, alpha: 1)
let blue = NSColor(calibratedRed: 0.490, green: 0.722, blue: 0.839, alpha: 1)
let muted = NSColor(calibratedRed: 0.290, green: 0.345, blue: 0.420, alpha: 1)

for (index, color) in [amber, blue, muted].enumerated() {
    let dot = NSBezierPath(
        ovalIn: NSRect(x: 172 + CGFloat(index) * 46, y: 820, width: 22, height: 22)
    )
    color.setFill()
    dot.fill()
}

// Shell prompt: a bold `>_` in blue.
let prompt = NSBezierPath()
prompt.lineCapStyle = .round
prompt.lineJoinStyle = .round
prompt.lineWidth = 56
prompt.move(to: NSPoint(x: 278, y: 616))
prompt.line(to: NSPoint(x: 448, y: 512))
prompt.line(to: NSPoint(x: 278, y: 408))
blue.setStroke()
prompt.stroke()

let cursor = NSBezierPath()
cursor.lineCapStyle = .round
cursor.lineWidth = 26
cursor.move(to: NSPoint(x: 488, y: 400))
cursor.line(to: NSPoint(x: 552, y: 400))
blue.setStroke()
cursor.stroke()

// Key glyph: amber ring, shaft, and two teeth. It shares the prompt baseline.
let keyRing = NSBezierPath(ovalIn: NSRect(x: 582, y: 412, width: 200, height: 200))
keyRing.lineWidth = 48
amber.setStroke()
keyRing.stroke()

let keyShaft = NSBezierPath()
keyShaft.lineCapStyle = .round
keyShaft.lineJoinStyle = .round
keyShaft.lineWidth = 48
keyShaft.move(to: NSPoint(x: 760, y: 512))
keyShaft.line(to: NSPoint(x: 858, y: 512))
keyShaft.move(to: NSPoint(x: 778, y: 512))
keyShaft.line(to: NSPoint(x: 778, y: 452))
keyShaft.move(to: NSPoint(x: 838, y: 512))
keyShaft.line(to: NSPoint(x: 838, y: 452))
amber.setStroke()
keyShaft.stroke()

// Subtle inner highlight so the icon still reads at 16 px.
let highlight = NSBezierPath()
highlight.lineWidth = 3
highlight.move(to: NSPoint(x: 190, y: 852))
highlight.line(to: NSPoint(x: 834, y: 852))
NSColor(calibratedWhite: 1.0, alpha: 0.035).setStroke()
highlight.stroke()

NSGraphicsContext.restoreGraphicsState()

let png = bitmap.representation(using: .png, properties: [:])!
try FileManager.default.createDirectory(
    at: output.deletingLastPathComponent(),
    withIntermediateDirectories: true
)
try png.write(to: output, options: .atomic)
