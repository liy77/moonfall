import AppKit
import CoreGraphics

let size: CGFloat = 64
let out = "/Users/brian/Projects/moonfall/app/assets/ui"

func image(_ draw: (CGContext) -> Void) -> NSImage {
    let img = NSImage(size: NSSize(width: size, height: size))
    img.lockFocus()
    let ctx = NSGraphicsContext.current!.cgContext
    ctx.setLineWidth(3.2)
    ctx.setLineCap(.round)
    ctx.setLineJoin(.round)
    draw(ctx)
    img.unlockFocus()
    return img
}

func save(_ name: String, _ img: NSImage) {
    guard let tiff = img.tiffRepresentation,
          let rep = NSBitmapImageRep(data: tiff),
          let png = rep.representation(using: .png, properties: [:]) else { return }
    try? png.write(to: URL(fileURLWithPath: "\(out)/\(name).png"))
}

func stroke(_ ctx: CGContext, _ c: NSColor) { ctx.setStrokeColor(c.cgColor); ctx.setFillColor(c.cgColor) }

let light = NSColor(calibratedRed: 0.95, green: 0.94, blue: 0.92, alpha: 1)
let dark = NSColor(calibratedRed: 0.10, green: 0.10, blue: 0.09, alpha: 1)

func person(_ ctx: CGContext) {
    ctx.strokeEllipse(in: CGRect(x: 22, y: 36, width: 20, height: 20))
    ctx.addArc(center: CGPoint(x: 32, y: 18), radius: 18, startAngle: 0.2, endAngle: .pi - 0.2, clockwise: false)
    ctx.strokePath()
}
func key(_ ctx: CGContext) {
    ctx.strokeEllipse(in: CGRect(x: 8, y: 20, width: 22, height: 22))
    ctx.move(to: CGPoint(x: 28, y: 31)); ctx.addLine(to: CGPoint(x: 54, y: 31))
    ctx.move(to: CGPoint(x: 46, y: 31)); ctx.addLine(to: CGPoint(x: 46, y: 22))
    ctx.move(to: CGPoint(x: 52, y: 31)); ctx.addLine(to: CGPoint(x: 52, y: 24))
    ctx.strokePath()
}
func login(_ ctx: CGContext) {
    let r = CGRect(x: 8, y: 16, width: 26, height: 32)
    ctx.addPath(CGPath(roundedRect: r, cornerWidth: 5, cornerHeight: 5, transform: nil))
    ctx.strokePath()
    ctx.move(to: CGPoint(x: 30, y: 32)); ctx.addLine(to: CGPoint(x: 50, y: 32)); ctx.strokePath()
    ctx.move(to: CGPoint(x: 44, y: 24)); ctx.addLine(to: CGPoint(x: 54, y: 32)); ctx.addLine(to: CGPoint(x: 44, y: 40))
    ctx.strokePath()
}
func spark(_ ctx: CGContext) {
    ctx.move(to: CGPoint(x: 32, y: 8)); ctx.addLine(to: CGPoint(x: 36, y: 26))
    ctx.addLine(to: CGPoint(x: 56, y: 32)); ctx.addLine(to: CGPoint(x: 36, y: 38))
    ctx.addLine(to: CGPoint(x: 32, y: 56)); ctx.addLine(to: CGPoint(x: 28, y: 38))
    ctx.addLine(to: CGPoint(x: 8, y: 32)); ctx.addLine(to: CGPoint(x: 28, y: 26)); ctx.closePath()
    ctx.fillPath()
}
func refresh(_ ctx: CGContext) {
    ctx.addArc(center: CGPoint(x: 32, y: 32), radius: 16, startAngle: 0.4, endAngle: 5.4, clockwise: false)
    ctx.strokePath()
    ctx.move(to: CGPoint(x: 44, y: 46)); ctx.addLine(to: CGPoint(x: 52, y: 40)); ctx.addLine(to: CGPoint(x: 42, y: 36))
    ctx.strokePath()
}
func swap(_ ctx: CGContext) {
    ctx.addArc(center: CGPoint(x: 26, y: 40), radius: 12, startAngle: .pi, endAngle: 0.15, clockwise: true)
    ctx.strokePath()
    ctx.move(to: CGPoint(x: 36, y: 50)); ctx.addLine(to: CGPoint(x: 42, y: 42)); ctx.addLine(to: CGPoint(x: 32, y: 40))
    ctx.strokePath()
    ctx.addArc(center: CGPoint(x: 38, y: 24), radius: 12, startAngle: 0, endAngle: .pi + 0.15, clockwise: true)
    ctx.strokePath()
    ctx.move(to: CGPoint(x: 28, y: 14)); ctx.addLine(to: CGPoint(x: 22, y: 22)); ctx.addLine(to: CGPoint(x: 32, y: 24))
    ctx.strokePath()
}

let glyphs: [(String, (CGContext) -> Void)] = [
    ("set-person", person), ("set-key", key), ("set-login", login),
    ("set-spark", spark), ("set-refresh", refresh), ("set-swap", swap),
]
for (name, fn) in glyphs {
    for (suffix, color) in [("", light), ("-dark", dark)] {
        let img = image { ctx in
            stroke(ctx, color)
            fn(ctx)
        }
        save(name + suffix, img)
    }
}
print("wrote icons")
