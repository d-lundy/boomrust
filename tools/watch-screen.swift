// Watches the display and prints when a part of it suddenly gets darker ("shown") or brighter
// ("hidden"), or when a new editor window appears ("editor") and
// changes much after that ("editor again"), with the time macOS says that frame reached the display, in nanoseconds on
// the same clock as boomrust's own timing output. Keeps no pictures.
import AppKit
import ScreenCaptureKit

final class Watcher: NSObject, SCStreamOutput {
    var last: [UInt8] = []
    var isDark = false
    var lookForEditor = false
    var hasEditor = false
    var timebase = mach_timebase_info_data_t()

    override init() {
        mach_timebase_info(&timebase)
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard let pixels = sample.imageBuffer,
            let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]])?.first,
            let shown = info[.displayTime] as? UInt64
        else { return }
        let change = look(pixels)
        let time = shown * UInt64(timebase.numer) / UInt64(timebase.denom)
        // The capture screen dims everything except a window under the pointer.
        let enough = last.count / 8
        if !isDark && change.darker > enough && change.darker > change.brighter * 4 {
            print(time, "shown")
            isDark = true
            hasEditor = false
        } else if isDark && change.brighter > enough && change.brighter > change.darker {
            print(time, "hidden")
            isDark = false
            lookForEditor = true
        } else if lookForEditor && change.darker + change.brighter > last.count / 40 {
            // The next change as big as a window.
            print(time, "editor")
            lookForEditor = false
            hasEditor = true
        } else if hasEditor && change.darker + change.brighter > last.count / 40 {
            // The window would have been empty first.
            print(time, "editor again")
        }
        fflush(stdout)
    }

    /// Counts the pixels that changed since the last frame.
    private func look(_ pixels: CVPixelBuffer) -> (darker: Int, brighter: Int) {
        CVPixelBufferLockBaseAddress(pixels, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixels, .readOnly) }
        let row = CVPixelBufferGetBytesPerRow(pixels)
        let (width, height) = (CVPixelBufferGetWidth(pixels), CVPixelBufferGetHeight(pixels))
        let base = CVPixelBufferGetBaseAddress(pixels)!.assumingMemoryBound(to: UInt8.self)
        var light = [UInt8](repeating: 0, count: width * height)
        var result = (darker: 0, brighter: 0)
        for y in 0..<height {
            for x in 0..<width {
                let at = y * row + x * 4
                let (b, g, r) = (Int(base[at]), Int(base[at + 1]), Int(base[at + 2]))
                let now = (r + g + b) / 3
                light[y * width + x] = UInt8(now)
                if last.count == light.count {
                    let before = Int(last[y * width + x])
                    if now * 5 < before * 4 - 5 { result.darker += 1 }
                    if before * 5 < now * 4 - 5 { result.brighter += 1 }
                }
            }
        }
        last = light
        return result
    }
}

@main struct Main {
    static func main() async throws {
        _ = await MainActor.run { NSApplication.shared }
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        let main = content.displays.first { $0.displayID == CGMainDisplayID() }!
        let config = SCStreamConfiguration()
        config.width = 1280
        config.height = 360
        config.showsCursor = false
        config.queueDepth = 8
        config.minimumFrameInterval = CMTime(value: 1, timescale: 240)
        let watcher = Watcher()
        let stream = SCStream(filter: SCContentFilter(display: main, excludingWindows: []), configuration: config, delegate: nil)
        try stream.addStreamOutput(watcher, type: .screen, sampleHandlerQueue: DispatchQueue(label: "frames"))
        try await stream.startCapture()
        print("0 ready")
        fflush(stdout)
        try await Task.sleep(nanoseconds: .max)
    }
}
