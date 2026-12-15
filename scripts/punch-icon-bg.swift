import AppKit

// Make near-black backgrounds transparent and tighten crop so glyphs fill the frame.

let dirs = [
    "/Users/brian/Projects/moonfall/app/assets/ui",
]
let names = [
    "gear", "gear-dark", "refresh", "refresh-dark", "tray", "tray-dark",
    "send", "send-dark", "back", "back-dark",
    "mode-dry", "mode-dry-dark", "mode-guide", "mode-guide-dark",
    "mode-drive", "mode-drive-dark",
    "set-person", "set-person-dark", "set-key", "set-key-dark",
    "set-login", "set-login-dark", "set-spark", "set-spark-dark",
    "set-refresh", "set-refresh-dark", "set-swap", "set-swap-dark",
]

func process(_ path: String) {
    guard let img = NSImage(contentsOfFile: path),
          let tiff = img.tiffRepresentation,
          let rep = NSBitmapImageRep(data: tiff),
          let cg = rep.cgImage else { return }
    let w = cg.width, h = cg.height
    guard let ctx = CGContext(
        data: nil, width: w, height: h,
        bitsPerComponent: 8, bytesPerRow: w * 4,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else { return }
    ctx.draw(cg, in: CGRect(x: 0, y: 0, width: w, height: h))
    guard let data = ctx.data else { return }
    let ptr = data.bindMemory(to: UInt8.self, capacity: w * h * 4)
    var minX = w, minY = h, maxX = 0, maxY = 0
    for y in 0..<h {
        for x in 0..<w {
            let i = (y * w + x) * 4
            let r = Int(ptr[i]), g = Int(ptr[i+1]), b = Int(ptr[i+2])
            // Punch near-black / near-white-inverse plate to transparent.
            if r < 28 && g < 28 && b < 28 {
                ptr[i+3] = 0
            } else if ptr[i+3] > 20 {
                minX = min(minX, x); minY = min(minY, y)
                maxX = max(maxX, x); maxY = max(maxY, y)
            }
        }
    }
    guard minX < maxX, minY < maxY,
          let punched = ctx.makeImage() else { return }
    let pad = 4
    let rx = max(0, minX - pad), ry = max(0, minY - pad)
    let rw = min(w - rx, maxX - minX + 1 + pad * 2)
    let rh = min(h - ry, maxY - minY + 1 + pad * 2)
    guard let cropped = punched.cropping(to: CGRect(x: rx, y: ry, width: rw, height: rh)) else { return }
    // Scale into 64×64 centered.
    let out = 64
    guard let octx = CGContext(
        data: nil, width: out, height: out,
        bitsPerComponent: 8, bytesPerRow: out * 4,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else { return }
    octx.clear(CGRect(x: 0, y: 0, width: out, height: out))
    let scale = min(CGFloat(out - 8) / CGFloat(rw), CGFloat(out - 8) / CGFloat(rh))
    let dw = CGFloat(rw) * scale, dh = CGFloat(rh) * scale
    let dx = (CGFloat(out) - dw) / 2, dy = (CGFloat(out) - dh) / 2
    octx.interpolationQuality = .high
    octx.draw(cropped, in: CGRect(x: dx, y: dy, width: dw, height: dh))
    guard let final = octx.makeImage() else { return }
    let outImg = NSImage(cgImage: final, size: NSSize(width: out, height: out))
    guard let outTiff = outImg.tiffRepresentation,
          let outRep = NSBitmapImageRep(data: outTiff),
          let png = outRep.representation(using: .png, properties: [:]) else { return }
    try? png.write(to: URL(fileURLWithPath: path))
    print("ok \(path)")
}

for dir in dirs {
    for n in names {
        let p = "\(dir)/\(n).png"
        if FileManager.default.fileExists(atPath: p) { process(p) }
    }
}
print("done")
