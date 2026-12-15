import Foundation

// Tiny soft click WAVs for MoonFall UI / tray (16-bit mono 44.1kHz).

func writeWav(_ path: String, samples: [Int16], rate: Int = 44100) {
    var data = Data()
    let n = samples.count
    let dataSize = UInt32(n * 2)
    func u16(_ v: UInt16) { withUnsafeBytes(of: v.littleEndian) { data.append(contentsOf: $0) } }
    func u32(_ v: UInt32) { withUnsafeBytes(of: v.littleEndian) { data.append(contentsOf: $0) } }
    data.append(contentsOf: Array("RIFF".utf8))
    u32(36 + dataSize)
    data.append(contentsOf: Array("WAVEfmt ".utf8))
    u32(16); u16(1); u16(1); u32(UInt32(rate)); u32(UInt32(rate * 2)); u16(2); u16(16)
    data.append(contentsOf: Array("data".utf8))
    u32(dataSize)
    for s in samples { u16(UInt16(bitPattern: s)) }
    try? data.write(to: URL(fileURLWithPath: path))
}

func tone(freq: Double, ms: Double, gain: Double, rate: Int = 44100) -> [Int16] {
    let n = Int(Double(rate) * ms / 1000.0)
    return (0..<n).map { i in
        let t = Double(i) / Double(rate)
        let env = sin(min(1.0, t / 0.004) * .pi / 2) * exp(-t * 28.0)
        return Int16(max(-1, min(1, sin(2 * .pi * freq * t) * env * gain)) * 32000)
    }
}

let dir = "/Users/brian/Projects/moonfall/app/assets/audio"
try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
writeWav("\(dir)/click.wav", samples: tone(freq: 880, ms: 45, gain: 0.28))
writeWav("\(dir)/tray.wav", samples: tone(freq: 520, ms: 70, gain: 0.32) + tone(freq: 780, ms: 55, gain: 0.22))
writeWav("\(dir)/ok.wav", samples: tone(freq: 660, ms: 50, gain: 0.25) + tone(freq: 990, ms: 60, gain: 0.2))
print("wavs ok")
