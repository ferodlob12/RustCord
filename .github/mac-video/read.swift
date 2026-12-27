// Temporary: what Apple's reader does with a video on the web, and with one on disk. Never merged.
import AVFoundation
import Foundation

func reader(_ asset: AVAsset, _ kind: AVMediaType, from: Double?) {
    let begun = Date()
    guard let track = asset.tracks(withMediaType: kind).first else { print("   no \(kind.rawValue) track"); return }
    print("   track after \(Int(Date().timeIntervalSince(begun) * 1000)) ms, size \(track.naturalSize), enabled \(track.isEnabled), playable \(asset.isPlayable), readable \(asset.isReadable), length \(asset.duration.seconds)")
    do {
        let reader = try AVAssetReader(asset: asset)
        let settings: [String: Any] = kind == .video
            ? [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange]
            : [AVFormatIDKey: kAudioFormatLinearPCM, AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false]
        let output = AVAssetReaderTrackOutput(track: track, outputSettings: settings)
        output.alwaysCopiesSampleData = false
        reader.add(output)
        if let from { reader.timeRange = CMTimeRange(start: CMTime(seconds: from, preferredTimescale: 600), duration: .positiveInfinity) }
        if !reader.startReading() { print("   can't start: \(String(describing: reader.error))"); return }
        var count = 0, bytes = 0, first: Double?, last = 0.0
        while let sample = output.copyNextSampleBuffer() {
            let at = CMSampleBufferGetPresentationTimeStamp(sample).seconds
            if first == nil {
                first = at
                let format = CMSampleBufferGetFormatDescription(sample)
                if let format, kind == .audio, let basic = CMAudioFormatDescriptionGetStreamBasicDescription(format)?.pointee {
                    print("   sound: \(basic.mSampleRate) Hz, \(basic.mChannelsPerFrame) channels, \(basic.mBitsPerChannel) bits, flags \(basic.mFormatFlags)")
                }
                if kind == .video, let image = CMSampleBufferGetImageBuffer(sample) {
                    let kindName = CVPixelBufferGetPixelFormatType(image)
                    print("   picture: \(CVPixelBufferGetWidth(image))x\(CVPixelBufferGetHeight(image)) format \(String(format: "%08x", kindName)) matrix \(String(describing: CVBufferCopyAttachment(image, kCVImageBufferYCbCrMatrixKey, nil)))")
                }
                print("   first at \(at) s after \(Int(Date().timeIntervalSince(begun) * 1000)) ms")
            }
            count += 1
            last = at
            if kind == .audio { bytes += CMSampleBufferGetTotalSampleSize(sample) }
        }
        print("   \(count) samples, \(bytes) bytes, last at \(last), status \(reader.status.rawValue), error \(String(describing: reader.error)), \(Int(Date().timeIntervalSince(begun) * 1000)) ms")
    } catch { print("   no reader: \(error)") }
}

/// Hands a file's bytes out by range, as RustCord would from Discord's servers.
final class Loader: NSObject, AVAssetResourceLoaderDelegate {
    let data: Data
    var asked = 0
    init(_ data: Data) { self.data = data }
    func resourceLoader(_ loader: AVAssetResourceLoader, shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest) -> Bool {
        if let info = request.contentInformationRequest {
            info.contentType = "public.mpeg-4"
            info.contentLength = Int64(data.count)
            info.isByteRangeAccessSupported = true
        }
        if let want = request.dataRequest {
            asked += 1
            let from = Int(want.requestedOffset)
            let to = want.requestsAllDataToEndOfResource ? data.count : min(data.count, from + want.requestedLength)
            if from < to { want.respond(with: data.subdata(in: from..<to)) }
        }
        request.finishLoading()
        return true
    }
}

let here = CommandLine.arguments[1], web = CommandLine.arguments[2]
for name in ["fast.mp4", "slow.mp4", "mono24.mp4", "hevc.mp4"] {
    for address in [URL(fileURLWithPath: here + "/" + name), URL(string: web + "/" + name)!] {
        for kind in [AVMediaType.video, .audio] where !(name == "hevc.mp4" && kind == .audio) {
            print("\(name) from \(address.scheme!), \(kind.rawValue):")
            reader(AVURLAsset(url: address), kind, from: nil)
            if name.hasSuffix("w.mp4") || name == "fast.mp4" { reader(AVURLAsset(url: address), kind, from: 5.0) }
        }
    }
    print("\(name) through a loader:")
    let loader = Loader(try! Data(contentsOf: URL(fileURLWithPath: here + "/" + name)))
    let asset = AVURLAsset(url: URL(string: "rustcord://video/" + name)!)
    asset.resourceLoader.setDelegate(loader, queue: DispatchQueue(label: "loader"))
    reader(asset, .video, from: nil)
    print("   asked \(loader.asked) times")
}

// The player: does it hand out its pictures?
print("the player, from the web:")
let item = AVPlayerItem(url: URL(string: web + "/slow.mp4")!)
let output = AVPlayerItemVideoOutput(pixelBufferAttributes: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange])
item.add(output)
let player = AVPlayer(playerItem: item)
player.isMuted = true
player.play()
let start = Date()
var shown = 0, lastAt = -1.0
while Date().timeIntervalSince(start) < 4 {
    RunLoop.main.run(until: Date().addingTimeInterval(0.005))
    let now = output.itemTime(forHostTime: CACurrentMediaTime())
    var at = CMTime.zero
    if output.hasNewPixelBuffer(forItemTime: now), output.copyPixelBuffer(forItemTime: now, itemTimeForDisplay: &at) != nil {
        if shown == 0 { print("   first at \(at.seconds) after \(Int(Date().timeIntervalSince(start) * 1000)) ms") }
        shown += 1
        lastAt = at.seconds
    }
}
print("   \(shown) pictures in 4 s, last at \(lastAt), status \(item.status.rawValue), error \(String(describing: item.error))")
